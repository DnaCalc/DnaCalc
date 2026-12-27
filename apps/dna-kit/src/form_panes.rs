//! The task panes in which C API add-ins show forms, beside the view.
//!
//! The add-in says what the form is and the host passes it on as JSON text (`dna_forms::wire`). What the person
//! does goes back the same way, numbered from 1. A form names the last number that the add-in knew of when it
//! made it. One that is behind waits here, or it would take back what the person has typed since.
//!
//! In place of a form the add-in can give a web page, and then messages for its script (xlcall.h), or web pages for
//! controls of the form ([`WebPage`]). It can say where the pane is ([`PanePlace`]). The Windows program can fill the pane
//! with a window of an add-in, and is told where that goes.
//!
//! A modal pane is a dialog box over the window. Its form gives it its size, and Enter, Escape and the button that
//! closes it are the add-in's to answer.

use crate::Session;
use crate::form_picks::FormPicks;
use crate::office_panes::{POINTS, edge_of};
use crate::pane_form::{KeyInput, ready, watched};
use crate::pane_place::{Dock, Edges, PanePlace, edges, follow_native};
use crate::pane_web::{Content, WebPage};
use calc_skin::{Pane, PaneOutcome, SurfaceBody, SurfaceId, SurfaceInput};
use dna_forms::{Form, FormView, Handle, Kind, Place, wire};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The open panes, side by side.
pub fn mount(session: Session) -> impl IntoView {
    let panes = Memo::new(move |_| {
        let panes = session.surfaces().into_iter().filter_map(|surface| match surface.body {
            SurfaceBody::Pane(pane) if pane.content.0.starts_with("form:") => Some((surface.id, pane, surface.modal)),
            _ => None,
        });
        panes.collect::<Vec<_>>()
    });
    let edges = edges();
    view! {
        <For each=move || panes.with(|panes| panes.iter().map(|(id, ..)| *id).collect::<Vec<_>>()) key=|id| *id
            children=move |id| {
                let title = Memo::new(move |before: Option<&String>| {
                    let now = panes.with(|panes| panes.iter().find(|(open, ..)| *open == id).map(|(_, pane, _)| pane.title.clone()));
                    now.or_else(|| before.cloned()).unwrap_or_default()
                });
                let open = |(_, Pane { size, .. }, modal): &(_, _, _)| (*size, *modal);
                let (size, modal) = untrack(|| panes.with(|panes| panes.iter().find(|(open, ..)| *open == id).map(open))).unwrap_or_default();
                pane(session, id, edges, title, f64::from(size) / POINTS, modal)
            }/>
    }
}

fn pane(session: Session, id: SurfaceId, edges: Edges, title: Memo<String>, width: f64, modal: bool) -> AnyView {
    let ready = ready();
    let (width, sizing) = (RwSignal::new(width), RwSignal::new(None));
    let (form, failed) = (RwSignal::new(None::<Form>), RwSignal::new(None::<String>));
    // The web page that fills the pane is "" here, and the others have the ids of their controls. A page that is given
    // again is another page.
    let webs = RwSignal::new_local(BTreeMap::<String, (u64, WebPage)>::new());
    let web_places = RwSignal::new(Vec::new());
    let whole = Memo::new(move |_| webs.with(|webs| webs.contains_key("")));
    let native = RwSignal::new(false);
    let sent = StoredValue::new(0u64);
    let element = NodeRef::<leptos::html::Div>::new();
    let room = watched(element);

    let post = move |text: Value| {
        session.surface_input(id, SurfaceInput::Posted(text.to_string()), move |taken| {
            if let Err(why) = taken {
                failed.try_set(Some(crate::refusal_text(why)));
            }
        });
    };
    let tell = move |event: Value| {
        sent.update_value(|sent| *sent += 1);
        post(json!({ "number": sent.get_value(), "event": event }));
    };
    let place = PanePlace::new(id, edges, width, sizing, Callback::new(tell));
    let show_web = move |id: &str, content: Result<Content, String>| {
        let control = id.to_owned();
        let said = move |text: Option<String>| match text {
            Some(text) if control.is_empty() => tell(json!({ "event": "message", "text": text })),
            Some(text) => tell(json!({ "event": "message", "id": control, "text": text })),
            None => to_sheet(),
        };
        match content.and_then(|content| WebPage::new(content, said)) {
            Ok(page) => {
                failed.set(None);
                webs.update(|webs| {
                    let number = webs.values().map(|(number, _)| number + 1).max().unwrap_or(0);
                    webs.insert(id.to_owned(), (number, page));
                });
            }
            Err(why) => failed.set(Some(format!("The add-in's web page can't be shown: {why}"))),
        }
    };
    post(json!({ "ready": true }));
    Effect::new(move |_| {
        for text in session.take_pane_posts(id) {
            let posted: Value = serde_json::from_str(&text).unwrap_or_default();
            if let Some(why) = posted["error"].as_str() {
                failed.set(Some(why.to_owned()));
            }
            if posted["place"].is_object() {
                place.asked(&posted["place"]);
                continue;
            }
            match posted["form"].as_str().and_then(|text| text.split_once(':')) {
                Some(("html", text)) => {
                    show_web("", Ok(Content::page(text)));
                    continue;
                }
                Some(("native", _)) => {
                    native.set(true);
                    continue;
                }
                Some((head, text)) if head == "message" || head.starts_with("message#") => {
                    let id = head.strip_prefix("message#").unwrap_or_default();
                    webs.with_untracked(|webs| webs.get(id).map(|(_, page)| page.post(text)));
                    continue;
                }
                Some((head, text)) if head.starts_with("web#") => {
                    show_web(&head[4..], Content::files(text));
                    continue;
                }
                _ => {}
            }
            let Some(text) = posted["form"].as_str().filter(|_| posted["seen"].as_u64() >= Some(sent.get_value())) else { continue };
            match wire::form(text).and_then(|next| Ok((next, wire::webs(text)?))) {
                Ok((next, places)) => {
                    web_places.set(places);
                    failed.set(None);
                    form.set(Some(next));
                }
                Err(why) => failed.set(Some(format!("The add-in's form can't be shown: {why}"))),
            }
        }
    });
    // Once there is a form, the add-in hears how much room the pane gives it, and of each change of that.
    let shown = Memo::new(move |_| form.with(Option::is_some));
    let given = Memo::new(move |_| room.get());
    Effect::new(move |_| {
        let (width, height) = given.get();
        if !modal && shown.get() && width > 0. && height > 0. && sizing.get().is_none() {
            tell(wire::resized(width, height));
        }
    });
    let said = move |event| if let Some(event) = wire::event(&event) {
        tell(event);
    };
    let closed = move || session.surface_input(id, SurfaceInput::Closed, |_| {});
    if modal {
        return dialog(session, title, form, failed, Signal::stored(None), ready, tell, closed);
    }
    let handle = Handle::default();
    let picks = FormPicks::new(session, form, handle, true, move || element.try_get_untracked().flatten().map(Into::into), said);
    let on_event = Callback::new(move |event| if !picks.hear(&event) {
        said(event);
    });
    // Escape gives the keys back to the sheet. An open list takes it first.
    let on_key = Callback::new(move |(input, _): (KeyInput, Option<String>)| {
        if picks.key(&input) {
            return true;
        }
        let leaves = input.key == "Escape";
        if leaves {
            to_sheet();
        }
        leaves
    });
    let close = move |_| if !place.hide() {
        closed();
    };
    let filled = NodeRef::<leptos::html::Div>::new();
    follow_native(filled, native, tell);
    view! {
        <aside class="dna-office-pane" class:is-sizing=move || sizing.get().is_some() aria-label=title
            data-dnacalc="add-in-pane" hidden=move || place.hidden() data-floating=move || place.floating().then_some("") data-dock=move || place.dock().name()
            style:width=move || place.width() style:height=move || place.height() style:left=move || place.inset(Dock::Left)
            style:top=move || place.inset(Dock::Top) style:bottom=move || place.inset(Dock::Bottom)>
            {edge_of("office-pane-edge", Signal::derive(move || place.dock()), width, sizing, move || {
                if !place.dock().flat() {
                    session.surface_input(id, SurfaceInput::Pane(PaneOutcome::Resized { size: (width.get_untracked() * POINTS) as f32 }), |_| {});
                }
            })}
            <header on:pointerdown=move |event| place.take(&event) on:pointermove=move |event| place.drag(&event)
                on:pointerup=move |event| place.drop(&event) on:pointercancel=move |_| place.leave() on:dblclick=move |_| place.turn()>
                <h2>{title}</h2>
                <button type="button" aria-label="Close the pane" data-dnacalc="add-in-pane-close" on:click=close>"×"</button>
            </header>
            {move || failed.get().map(|why| view! { <p role="alert">{why}</p> })}
            <Show when=move || whole.get()>{web(webs, "", title)}</Show>
            <Show when=move || native.get()><div class="dna-office-pane-native" node_ref=filled></div></Show>
            <div class="dna-office-pane-form" node_ref=element hidden=move || whole.get() || native.get()>
                <Show when=move || ready.get() && shown.get()>
                    <FormView form=Signal::derive(move || form.get().unwrap_or_else(empty)) handle=handle
                        on_event=on_event on_key=on_key beside=true/>
                </Show>
                <For each=move || webs.with(|webs| webs.keys().filter(|id| !id.is_empty()).cloned().collect::<Vec<_>>()) key=Clone::clone
                    children=move |id| {
                        let at = Memo::new({
                            let id = id.clone();
                            move |_| web_places.with(|places: &Vec<(String, Place)>| places.iter().find(|(web, _)| *web == id).map(|(_, place)| *place))
                        });
                        let side = move |of: fn(Place) -> f64| move || format!("{}px", at.get().map_or(0., of) / POINTS);
                        view! {
                            <div class="dna-office-pane-web" hidden=move || at.get().is_none() style:left=side(|at| at.x)
                                style:top=side(|at| at.y) style:width=side(|at| at.w) style:height=side(|at| at.h)>
                                {web(webs, &id, title)}
                            </div>
                        }
                    }/>
            </div>
            <Show when=move || place.floating()>
                <div class="dna-office-pane-corner" data-dnacalc="add-in-pane-corner" on:pointerdown=move |event| place.take_corner(&event)
                    on:pointermove=move |event| place.drag_corner(&event) on:pointerup=move |_| place.drop_corner()
                    on:pointercancel=move |_| place.drop_corner()></div>
            </Show>
        </aside>
    }
    .into_any()
}

/// A form as a dialog box. The add-in answers "accept" (Enter), "cancel" (Escape) and "closing" (the close button),
/// or it does not: a second click on the close button closes the box of an add-in that says nothing.
pub(crate) fn dialog(
    session: Session,
    title: Memo<String>,
    form: RwSignal<Option<Form>>,
    failed: RwSignal<Option<String>>,
    first: Signal<Option<String>>,
    ready: Memo<bool>,
    tell: impl Fn(Value) + Copy + Send + Sync + 'static,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> AnyView {
    let element = NodeRef::<leptos::html::Dialog>::new();
    // A box that takes cells leaves the sheet in reach.
    let takes = Memo::new(move |_| form.with(|form| {
        form.as_ref().is_some_and(|form| form.controls.iter().any(|control| matches!(control.kind, Kind::Reference { .. })))
    }));
    Effect::new(move |was: Option<Option<bool>>| {
        let takes = takes.get();
        let dialog = element.get()?;
        if was.flatten() == Some(takes) {
            return Some(takes);
        }
        if dialog.open() {
            dialog.close();
        }
        // Over another dialog box, such as the Add-ins window, the sheet is out of reach anyway, and a box that is not modal
        // would be too.
        if takes && document().query_selector("dialog:modal").ok().flatten().is_none() {
            dialog.show();
        } else {
            let _ = dialog.show_modal();
        }
        Some(takes)
    });
    crate::dialog::close_with_owner(element);
    let asked = StoredValue::new(false);
    // The box is still there, so the add-in has answered.
    Effect::new(move |_| {
        form.track();
        asked.set_value(false);
    });
    // The keys go to `first`, or to the first control, and not to the close button, which the browser would choose.
    let handle = Handle::default();
    let shows = Memo::new(move |_| ready.get() && form.with(Option::is_some));
    Effect::new(move |_| {
        if shows.get() {
            match first.get() {
                Some(first) => handle.focus(&first),
                None => handle.focus_beside(None, true),
            }
        }
    });
    let leave = move |_| {
        if failed.get_untracked().is_some() || asked.get_value() {
            close();
        } else {
            asked.set_value(true);
            tell(json!({ "event": "closing" }));
        }
    };
    let said = move |event| if let Some(event) = wire::event(&event) {
        tell(event);
    };
    let picks = FormPicks::new(session, form, handle, false, move || {
        element.try_get_untracked().flatten().filter(|dialog| dialog.open()).map(Into::into)
    }, said);
    let folded = Memo::new(move |was| {
        let folded = picks.folds();
        if folded && was != Some(&true) {
            crate::dialog::pin(element);
        }
        folded
    });
    let on_key = Callback::new(move |(input, focused): (KeyInput, Option<String>)| {
        if picks.key(&input) {
            return true;
        }
        let taken = match input.key.as_str() {
            "Escape" => "cancel",
            // In a text of several lines Enter begins a line, and it presses the button that has the focus.
            "Enter" if !input.ctrl && !input.alt => {
                let own = form.with_untracked(|form| {
                    let focused = form.as_ref()?.controls.iter().find(|control| Some(&control.id) == focused.as_ref())?;
                    Some(matches!(focused.kind, Kind::Button { .. } | Kind::Text { lines: true, .. }))
                });
                if own == Some(true) {
                    return false;
                }
                "accept"
            }
            _ => return false,
        };
        tell(json!({ "event": taken, "id": focused }));
        true
    });
    let on_event = Callback::new(move |event| if !picks.hear(&event) {
        said(event);
    });
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-dialog-drawn dna-addin-dialog" node_ref=element aria-label=title data-dnacalc="add-in-dialog"
            class:dna-dialog-picks=move || takes.get() class:dna-dialog-folded=move || folded.get()
            on:cancel=move |event: leptos::ev::Event| event.prevent_default()
            // A click beside the controls leaves the focus where it is, or the next keys would reach nobody.
            on:mousedown=move |event: leptos::ev::MouseEvent| if event.target() == event.current_target() { event.prevent_default() }
            on:keydown=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            <header on:mousedown=move |event: leptos::ev::MouseEvent| event.prevent_default()>
                {crate::dialog::heading("dna-addin-dialog-title", element, move || title.get())}
                <button type="button" tabindex="-1" aria-label="Close" data-dnacalc="add-in-dialog-close" on:click=leave>"×"</button>
            </header>
            {move || failed.get().map(|why| view! { <p role="alert">{why}</p> })}
            <Show when=move || shows.get()>
                <FormView form=Signal::derive(move || picks.drawn().unwrap_or_else(empty)) handle=handle
                    on_event=on_event on_key=on_key/>
            </Show>
        </dialog>
    }
    .into_any()
}

/// Give the keys to the sheet.
fn to_sheet() {
    if let Some(stage) = document().query_selector(".dna-book-stage").ok().flatten()
        && let Ok(stage) = stage.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = stage.focus();
    }
}

/// The page called `id`, and each that is given in its place.
fn web(webs: RwSignal<BTreeMap<String, (u64, WebPage)>, LocalStorage>, id: &str, title: Memo<String>) -> impl IntoView + use<> {
    let id = id.to_owned();
    let number = {
        let id = id.clone();
        Memo::new(move |_| webs.with(|webs| webs.get(&id).map(|(number, _)| *number)))
    };
    move || {
        number.get()?;
        webs.with_untracked(|webs| webs.get(&id).map(|(_, page)| page.view(title)))
    }
}

fn empty() -> Form {
    Form { title: String::new(), width: 1., height: 1., controls: Vec::new() }
}
