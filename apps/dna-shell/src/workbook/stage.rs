//! The window's view areas: the stage, and the one view that may stand beside it.

use calc_skin::ViewId;
use calc_skin::query::{self, Census};
use dna_kit::session::CLOSE_COMPANION;
use dna_kit::{Fit, Live, Session, Slot, Watch};
use dna_skin_runtime::definition::Look;
use leptos::prelude::*;

use super::studio::Studio;
use super::{arrangement, command_button, landing, strip};

/// The view in one slot, drawn again when another view takes the slot or its document changes.
fn mounted(session: Session, slot: Slot, census: Watch<query::CensusOf>) -> impl Fn() -> AnyView {
    let shown = Memo::new(move |_| {
        let id = session.staged(slot)?;
        let revision = session.view_revision(&id);
        Some((id, revision))
    });
    let on_stage = move || shown.get().and_then(|(id, _)| untrack(|| session.find_view(&id)));
    // The view decides from counts whether it can show this workbook. The stage mounts again
    // only when that decision changes, never because a count moved.
    let fit = Memo::new(move |_| {
        let view = on_stage()?;
        match session.read(census) {
            Live::Ready(answer) => Some(view.fit(&answer.body)),
            Live::Refused(_) => Some(view.fit(&Census::default())),
            _ => None,
        }
    });
    let locator = session.local::<strip::Locator>();
    move || {
        let (locate, body) = match (on_stage(), fit.get()) {
            (None, _) => (None, arrangement::nothing_opens(session)),
            (Some(_), None) => (None, view! { <p class="dna-sheet-loading">"Loading workbook…"</p> }.into_any()),
            (Some(_), Some(Fit::Declined { reason, alternatives })) => {
                let ways = alternatives.into_iter().map(|way| {
                    let command = way.command;
                    view! { <button type="button" on:click=move |_| { let _ = session.run(&command); }>{way.label}</button> }
                }).collect_view();
                (None, view! { <div class="dna-book-declined" role="alert"><p>{reason}</p>{ways}</div> }.into_any())
            }
            (Some(view), Some(fit)) => {
                let view = view.mount(session.in_slot(slot));
                let simplified = match fit {
                    Fit::Simplified { shown, total, explanation } => Some(view! {
                        <p class="dna-book-simplified" role="note">{format!("Showing {shown} of {total}. {explanation}")}</p>
                    }),
                    _ => None,
                };
                (Some(view.locate), view! { {simplified}{view.body} }.into_any())
            }
        };
        locator.set(slot, locate);
        body
    }
}

/// Puts the colors of a view's own look on an element, else those of the skin, and has what is drawn with them drawn
/// again. The declarations are validated and go through CSSOM under the workbook's CSP.
pub(super) fn wear(node: NodeRef<leptos::html::Div>, look: Memo<Option<Look>>, studio: Studio) {
    Effect::new(move |before: Option<String>| {
        let Some(node) = node.get() else { return String::new() };
        let style = look.get().map(|look| look.style).or_else(|| studio.style()).unwrap_or_default();
        if before.unwrap_or_default() != style {
            leptos::web_sys::HtmlElement::style(&node).set_css_text(&style);
            dna_forms::look_changed();
        }
        style
    });
}

/// Holds one view with its own look, and gives it the input when a person presses in it or moves into it.
fn frame(session: Session, studio: Studio, slot: Slot, body: impl IntoView) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    let look = Memo::new(move |_| session.staged(slot).and_then(|view| session.view_look(&view)));
    wear(node, look, studio);
    let take = move || session.take_focus(slot);
    view! {
        <div class="dna-book-mount" node_ref=node
            data-slot=match slot { Slot::Stage => "stage", Slot::Companion => "companion" }
            data-focused=move || (session.focused_slot() == slot).to_string()
            data-dna-theme=move || look.get().map(|look| look.base).or_else(|| studio.theme())
            data-dna-density=move || look.get().map(|look| look.density).or_else(|| studio.density())
            on:pointerdown:capture=move |_| take()
            on:focusin=move |event| {
                take();
                landing::note(session, slot, &event);
            }>
            {body}
        </div>
    }
}

pub(super) fn areas(session: Session, studio: Studio, census: Watch<query::CensusOf>) -> impl IntoView {
    let beside = Memo::new(move |_| session.staged(Slot::Companion).is_some());
    view! {
        {frame(session, studio, Slot::Stage, mounted(session, Slot::Stage, census))}
        <Show when=move || beside.get()>
            {frame(session, studio, Slot::Companion, view! {
                <header class="dna-book-companion">
                    <strong>{move || session.staged(Slot::Companion).map(|view: ViewId| session.view_name(&view))}</strong>
                    {command_button(session, CLOSE_COMPANION, "Close")}
                </header>
                <div class="dna-book-companion-body">{mounted(session, Slot::Companion, census)}</div>
            })}
        </Show>
    }
}
