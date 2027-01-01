//! Where the keyboard goes: F6 takes it from one part of the window to the next, and the worksheet gets it back when what
//! had it is gone.
use super::{sheet_tabs, to_worksheet};
use dna_kit::{Session, commands::{CommandId, Layer, When}};
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys::{Element, HtmlElement}};
use std::time::Duration;

const NEXT: &str = "shell.next-part";
const PREVIOUS: &str = "shell.previous-part";

/// The parts after the worksheet, in the order of Excel's F6. One that is not shown, or has nothing to press, is passed by.
const PARTS: [&str; 7] = [
    ".dna-book-sheets", ".dna-book-strip", ".dna-book-deck", ".dna-book-notices", ".dna-macro-card",
    ".dna-book-dock-right", ".dna-book-dock-bottom",
];
const CONTROLS: &str = "button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], [tabindex='0']";

pub(super) fn install(session: Session) {
    for (id, label, chord, forward) in [(NEXT, "Next part of the window", "F6", true), (PREVIOUS, "Previous part of the window", "Shift+F6", false)] {
        session.register(super::spec(id, label, "!editing"), move |_| {
            step(session, forward);
            Ok(())
        });
        session.bind(Layer::Shell, When::parse("!editing").expect("a built-in condition parses"), chord, CommandId::new(id));
    }
}

/// F6 also leaves a field, whose other keys are its own.
pub(super) fn leaves_field(session: Session, input: &dna_kit::KeyInput) -> bool {
    let steps = input.key == "F6" && !input.ctrl && !input.alt && !input.meta && !session.mode().editing();
    steps && session.command(if input.shift { PREVIOUS } else { NEXT }).is_ok()
}

/// The control of a part that gets the keys: its chosen tab, else the first one that is shown.
fn control(part: &Element) -> Option<HtmlElement> {
    let all = |selector| {
        let found = part.query_selector_all(selector).ok();
        (0..found.as_ref().map_or(0, |found| found.length())).filter_map(move |index| found.as_ref()?.item(index)?.dyn_into::<HtmlElement>().ok())
    };
    all("[role=tab][aria-selected=true], [aria-current=true]").chain(all(CONTROLS))
        .find(|control| control.tab_index() >= 0 && control.offset_width() > 0)
}

fn step(session: Session, forward: bool) {
    let stage = session.local::<sheet_tabs::StageNode>().0;
    let Some(frame) = stage.get_untracked().and_then(|stage| stage.closest(".dna-workbook").ok().flatten()) else { return };
    let parts: Vec<_> = PARTS.iter()
        .filter_map(|selector| frame.query_selector(selector).ok().flatten())
        .filter_map(|part| control(&part).map(|control| (part, control)))
        .collect();
    let now = document().active_element();
    // The worksheet is 0.
    let here = parts.iter().position(|(part, _)| part.contains(now.as_ref().map(AsRef::as_ref))).map_or(0, |at| at + 1);
    let count = parts.len() + 1;
    match (if forward { here + 1 } else { here + count - 1 }) % count {
        0 => if let Some(stage) = stage.get_untracked() { let _ = stage.focus(); },
        next => { let _ = parts[next - 1].1.focus(); }
    }
}

/// After a press in the window. A control that goes with its press, or a part that can't have the keys, leaves them to the
/// page's body, where the worksheet hears single keys only and no text of an input method. A control that waits for its
/// answer, disabled, keeps them until it goes.
pub(super) fn give_back(stage: NodeRef<leptos::html::Main>, rounds: u32) {
    set_timeout(move || {
        let page = document();
        let now = page.active_element();
        let free = now.as_ref().is_none_or(|now| now.tag_name() == "BODY");
        if free {
            // A text that the person chose to copy stays chosen.
            let chosen = window().get_selection().ok().flatten().is_some_and(|chosen| !chosen.is_collapsed());
            if page.has_focus().unwrap_or(false) && !chosen {
                to_worksheet(stage);
            }
        } else if rounds > 0 && now.is_some_and(|now| now.matches(":disabled").unwrap_or(false)) {
            give_back(stage, rounds - 1);
        }
    }, Duration::from_millis(100));
}
