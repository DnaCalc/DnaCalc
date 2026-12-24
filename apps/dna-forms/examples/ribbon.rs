//! A ribbon tab of 60 buttons, to measure how long it takes to draw. See `sample.html?ribbon`.

use dna_forms::{Arrow, Control, Event, Face, Form, FormView, Kind, Place, Value};
use leptos::prelude::*;
use std::sync::Arc;

fn tab(which: usize, groups: usize) -> Form {
    let picture: Arc<str> = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 16 16"><path d="M2 2h12v12H2z" fill="none" stroke="#17282E"/></svg>"##.into();
    let mut controls = Vec::new();
    let mut x = 0.0;
    for group in 0..groups {
        let (width, id) = (100.0, format!("t{which}g{group}"));
        controls.push(Control { caption: format!("Group {group}"), ..Control::new(id.clone(), Kind::RibbonGroup, Place { x, y: 0.0, w: width, h: 69.0 }) });
        let mut button = |at: usize, large, arrow, caption: &str, place| controls.push(Control {
            caption: caption.into(),
            picture: Some(picture.clone()),
            value: Value::Face(Face { on: (at % 2 == 1).then_some(false), open: false, mark: (at == 2).then_some(0xFF0000) }),
            tip: caption.into(),
            ..Control::new(format!("{id}b{at}"), Kind::RibbonButton { large, arrow }, place)
        });
        button(0, true, Arrow::Split, "Format as Table", Place { x: x + 3.0, y: 0.0, w: 40.0, h: 54.0 });
        for row in 0..3 {
            for column in 0..2 {
                let at = 1 + row * 2 + column;
                let arrow = if column == 1 { Arrow::Whole } else { Arrow::None };
                button(at, false, arrow, "", Place { x: x + 45.0 + 26.0 * column as f64, y: 18.0 * row as f64, w: 25.0, h: 17.0 });
            }
        }
        x += width;
    }
    Form { title: "Ribbon".into(), width: x, height: 69.0, controls }
}

fn main() {
    leptos::mount::mount_to_body(|| {
        let (form, log) = (RwSignal::new(tab(0, 9)), RwSignal::new(Vec::<String>::new()));
        let on_event = Callback::new(move |event: Event| log.update(|log| log.push(format!("{event:?}"))));
        let timed = move |what: &'static str, next: Box<dyn FnOnce() -> Form>| {
            let next = next();
            let start = js_sys::Date::now();
            let clock = move || js_sys::Date::now() - start;
            form.set(next);
            request_animation_frame(move || request_animation_frame(move || log.update(|log| log.push(format!("{what} {}", clock())))));
        };
        view! {
            <FormView form=form on_event=on_event quiet=true />
            <button id="tab" on:click=move |_| timed("another tab", Box::new(move || tab(1 + log.with_untracked(Vec::len), 9)))>"Another tab"</button>
            <button id="state" on:click=move |_| timed("states", Box::new(move || {
                let mut form = form.get_untracked();
                for control in form.controls.iter_mut().step_by(5) {
                    if let Value::Face(face) = &mut control.value { face.on = face.on.map(|on| !on); }
                }
                form
            }))>"States"</button>
            <pre id="log">{move || log.get().join("\n")}</pre>
        }
    });
}
