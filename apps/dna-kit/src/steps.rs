//! What the person did last, for a report (dc-z3zg5). Nothing is kept until they ask for it in the report box, and then
//! only in memory, until DNA Calc closes or they end it. It is never sent by itself: the report box offers it, and the
//! person sees every line and can take any out.
//!
//! A step is made of words from this program only (`&'static str`), so a cell, a formula, or the name of a file, a sheet
//! or a macro cannot get into one.
use crate::notice::{self, Gap};
use crate::Session;
use dna_skin_runtime::commands::{CommandSpec, Scope};
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys};
use std::borrow::Cow;
use std::collections::VecDeque;

/// How many steps are kept. One that is done several times in a row is one step.
pub const MOST: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    what: &'static str,
    /// What follows it without a space: the dialog a button belongs to, or the kind of file.
    of: &'static str,
    times: u32,
    refused: bool,
}

impl Step {
    fn words(self) -> String {
        let times = if self.times > 1 { format!(", {} times", self.times) } else { String::new() };
        let refused = if self.refused { " (DNA Calc said no)" } else { "" };
        format!("{}{}{times}{refused}", self.what, self.of)
    }
}

/// The steps, oldest first, or `None` while none are kept.
#[derive(Clone, Copy, Default)]
struct Kept(RwSignal<Option<VecDeque<Step>>>);

/// Whether steps are being kept.
pub fn on(session: Session) -> bool {
    session.local::<Kept>().0.with(Option::is_some)
}

/// Begins to keep steps, or ends it and forgets those there are.
pub fn keep(session: Session, on: bool) {
    let kept = session.local::<Kept>().0;
    if kept.with_untracked(Option::is_some) != on {
        kept.set(on.then(VecDeque::new));
    }
}

/// Forgets the steps so far and goes on keeping.
pub fn clear(session: Session) {
    session.local::<Kept>().0.update(|kept| {
        if let Some(steps) = kept {
            steps.clear();
        }
    });
}

/// The steps as the person reads them, oldest first.
pub fn lines(session: Session) -> Vec<String> {
    session.local::<Kept>().0.with(|kept| kept.iter().flatten().map(|step| step.words()).collect())
}

/// The sign that stands at the end of the status bar for as long as steps are kept. Its panel shows them, and forgets
/// them or ends it at once.
pub fn sign(session: Session) -> impl IntoView {
    let gap = Memo::new(move |_| on(session).then(|| Gap {
        title: "DNA Calc keeps your last steps".to_owned(),
        text: format!("You asked for this in the report box. The last {MOST} stay in memory until DNA Calc closes, and go nowhere \
            unless you add them to a report. Cells, formulas and the names of files, sheets and macros are not in them."),
        ..Gap::default()
    }));
    let panel = notice::Panel::new();
    // Where the keys were before they came to the sign.
    let came_from = StoredValue::new_local(None::<web_sys::HtmlElement>);
    let back = Callback::new(move |()| {
        if let Some(before) = came_from.try_get_value().flatten() {
            let _ = before.focus();
        }
    });
    let root = NodeRef::<leptos::html::Div>::new();
    let steps = Memo::new(move |_| lines(session));
    let more = move || view! {
        <ol class="dna-steps" tabindex="0" aria-label="Steps kept">
            {move || steps.get().into_iter().map(|step| view! { <li>{step}</li> }).collect_view()}
        </ol>
        <Show when=move || steps.with(Vec::is_empty)><p>"No steps yet."</p></Show>
        <div class="dna-notice-foot">
            <button type="button" on:click=move |_| clear(session)>"Forget these"</button>
            <button type="button" on:click=move |_| { keep(session, false); back.run(()); }>"Stop keeping steps"</button>
        </div>
    }.into_any();
    view! {
        <Show when=move || on(session)>
            <div class="dna-steps-sign" node_ref=root on:focusin=move |event| {
                let before = event.related_target().and_then(|before| before.dyn_into::<web_sys::HtmlElement>().ok());
                if let Some(before) = before.filter(|before| !root.get_untracked().is_some_and(|root| root.contains(Some(before)))) {
                    came_from.set_value(Some(before));
                }
            }>{notice::sign(panel, gap, || Some([0., 7., 7., 0.]), back, more)}</div>
        </Show>
    }
}

fn add(steps: &mut VecDeque<Step>, what: &'static str, of: &'static str) {
    if let Some(last) = steps.back_mut().filter(|last| last.what == what && last.of == of && !last.refused) {
        last.times += 1;
        return;
    }
    if steps.len() == MOST {
        steps.pop_front();
    }
    steps.push_back(Step { what, of, times: 1, refused: false });
}

/// Keeps a step, if the person asked for that.
pub(crate) fn note(session: Session, what: &'static str, of: &'static str) {
    let kept = session.local::<Kept>().0;
    if kept.with_untracked(Option::is_some) {
        kept.update(|kept| {
            if let Some(steps) = kept {
                add(steps, what, of);
            }
        });
    }
}

/// The last step did not happen.
pub(crate) fn refused(session: Session) {
    let kept = session.local::<Kept>().0;
    if kept.with_untracked(|kept| kept.as_ref().is_some_and(|steps| !steps.is_empty())) {
        kept.update(|kept| {
            let Some(steps) = kept else { return };
            let Some(last) = steps.back_mut() else { return };
            if last.times == 1 {
                last.refused = true;
            } else {
                last.times -= 1;
                let last = Step { times: 1, refused: true, ..*last };
                if steps.len() == MOST {
                    steps.pop_front();
                }
                steps.push_back(last);
            }
        });
    }
}

/// Commands that are no steps: keys that only move about or end an entry (which is a step itself), and the report box.
const NO_STEPS: [&str; 22] = [
    "edit.commit", "edit.cancel", "dialog.", "report.", "grid.commit-", "grid.walk-", "grid.extend-", "grid.page-", "grid.data-edge-",
    "grid.focus-", "grid.next-", "grid.previous-", "grid.move-down", "grid.move-left", "grid.move-right", "grid.move-up",
    "grid.cycle-corner", "grid.navigation", "grid.reveal-active",
    // The way to the report box.
    "classic.key-tips", "file.page", "file.options",
];

/// Commands whose own words say too little, such as "None", with what they are about.
const ABOUT: [(&str, &str); 4] =
    [("grid.chart-", "Chart: "), ("grid.pivot-", "PivotTable: "), ("grid.sparkline-", "Sparklines: "), ("grid.shape-", "Shape: ")];

/// A command as a step: what it is about, and its name. A command that a skin, an add-in or the workbook brought is not
/// named, because its name is somebody's own text.
pub(crate) fn of_command(spec: &CommandSpec) -> Option<(&'static str, &'static str)> {
    let id = spec.id.as_str();
    if NO_STEPS.iter().any(|known| id.starts_with(known)) {
        return None;
    }
    let about = ABOUT.iter().find(|(known, _)| id.starts_with(known)).map_or("", |(_, about)| about);
    Some(match (&spec.about.scope, &spec.label) {
        (Scope::BuiltIn, Cow::Borrowed(label)) => (about, label.trim_end_matches(['…', '.'])),
        (Scope::BuiltIn, Cow::Owned(_)) => ("", "Another command"),
        (Scope::Skin, _) => ("", "A command of a customized view"),
        (Scope::Contribution(_), _) => ("", "A command that an add-in or extension brought"),
    })
}

/// The kind of file, for the step that opened it.
pub(crate) fn kind_of_file(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).unwrap_or_default();
    match ending.as_str() {
        "xlsx" => " (.xlsx)",
        "xlsm" => " (.xlsm)",
        "xlsb" => " (.xlsb)",
        "xls" => " (.xls)",
        "xlam" => " (.xlam)",
        "csv" => " (.csv)",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(steps: &VecDeque<Step>) -> Vec<String> {
        steps.iter().map(|step| step.words()).collect()
    }

    #[test]
    fn a_repeated_step_is_one_line_and_only_the_last_twenty_stay() {
        let mut steps = VecDeque::new();
        add(&mut steps, "Undo", "");
        add(&mut steps, "Undo", "");
        add(&mut steps, "Pressed OK in ", "Sort");
        assert_eq!(words(&steps), ["Undo, 2 times", "Pressed OK in Sort"]);
        for _ in 0..MOST {
            add(&mut steps, "Bold", "");
            add(&mut steps, "Italic", "");
        }
        assert_eq!(steps.len(), MOST);
        assert!(!words(&steps).iter().any(|step| step.contains("Undo")));
    }

    #[test]
    fn a_file_is_known_by_its_kind_and_not_by_its_name() {
        assert_eq!(kind_of_file("Salaries 2026.XLSM"), " (.xlsm)");
        assert_eq!(kind_of_file("Salaries.secret"), "");
        assert_eq!(kind_of_file("Salaries"), "");
    }

    #[test]
    fn a_command_somebody_else_named_is_not_named_in_a_step() {
        let spec = |id: &str, label: Cow<'static, str>, scope: Scope| CommandSpec {
            id: id.into(),
            label,
            enabled: dna_skin_runtime::commands::When::parse("mode:ready").unwrap(),
            state: None,
            about: dna_skin_runtime::commands::About { scope, ..Default::default() },
        };
        assert_eq!(of_command(&spec("edit.undo", "Undo".into(), Scope::BuiltIn)), Some(("", "Undo")));
        assert_eq!(of_command(&spec("data.sort", "Sort…".into(), Scope::BuiltIn)), Some(("", "Sort")));
        assert_eq!(of_command(&spec("grid.chart-legend-none", "None".into(), Scope::BuiltIn)), Some(("Chart: ", "None")));
        for scope in [Scope::BuiltIn, Scope::Skin, Scope::Contribution("acme".into())] {
            let step = of_command(&spec("x.y", Cow::Owned("Pay Anna".into()), scope)).unwrap().1;
            assert!(!step.contains("Anna"), "{step}");
        }
        assert_eq!(of_command(&spec("grid.move-down", "Move down".into(), Scope::BuiltIn)), None);
    }
}
