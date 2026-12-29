//! The row of the five questions. It stands above the table and the picture, says where a person is, and leads to each
//! answer, so that nobody has to scroll to find out what can be asked.

use crate::answers::{self, Question};
use crate::reading::Reading;
use crate::state::State;
use leptos::prelude::*;
use leptos::web_sys::Element;

pub(crate) fn row(state: State, reading: Reading) -> impl IntoView {
    view! {
        <nav class="dna-whatif-questions" aria-label="Questions">
            {Question::ALL.into_iter().enumerate().map(|(at, question)| {
                let later = question == Question::Best;
                let answer = Memo::new(move |_| reading.drawn.with(|drawn| drawn.as_ref().map(|drawn| answers::answer(question, drawn, reading.ranged.get()))).unwrap_or_default());
                view! {
                    <button type="button" data-what-if-go=question.id() disabled=later title=answer
                        aria-current=move || (state.seen.get() == Some(question)).then_some("true")
                        on:click=move |_| state.ask(question)>
                        <i aria-hidden="true">{at + 1}</i>{question.asked()}{later.then(|| view! { <small>"comes with Solver"</small> })}
                    </button>
                }
            }).collect_view()}
        </nav>
    }
}

/// Brings the part of `root` that answers the question into sight.
pub(crate) fn show(root: Option<Element>, part: &str) {
    if let Some(part) = root.and_then(|root| root.query_selector(part).ok().flatten()) {
        part.scroll_into_view();
    }
}

/// Notes which question a person has scrolled to. `parts` are in their order down the page, and one counts as reached
/// when it is within `reach` pixels of the top. A question that was asked stops being the one in front once the person
/// has scrolled away from it.
pub(crate) fn look(state: State, root: &Element, reach: f64, parts: &[(Question, &str)]) {
    let frame = root.get_bounding_client_rect();
    let tops: Vec<(Question, f64)> = parts.iter()
        .filter_map(|(question, part)| Some((*question, root.query_selector(part).ok()??.get_bounding_client_rect().top() - frame.top())))
        .collect();
    let left = root.scroll_height() - root.client_height() - root.scroll_top();
    let asked = state.question.get_untracked();
    let seen = reached(&tops, frame.height(), reach, left <= 2, asked);
    if state.seen.get_untracked() != seen {
        state.seen.set(seen);
    }
    if asked.is_some() && asked != seen {
        state.question.set(None);
    }
}

/// `end`: the page can't scroll further, so its last parts never come to the top.
fn reached(tops: &[(Question, f64)], height: f64, reach: f64, end: bool, asked: Option<Question>) -> Option<Question> {
    let in_sight = |top: f64| (0.0..height).contains(&top.max(0.0)) && top > -reach;
    if let Some((asked, _)) = tops.iter().find(|(question, top)| end && Some(*question) == asked && in_sight(*top)) {
        return Some(*asked);
    }
    let above = tops.iter().rev().find(|(_, top)| *top <= reach);
    above.or(tops.first()).map(|(question, _)| *question)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Question::*;

    #[test]
    fn the_question_in_front_is_the_last_one_that_reached_the_top() {
        let at = |scrolled: f64| [(Act, 0.0 - scrolled), (Matters, 500.0 - scrolled), (Takes, 900.0 - scrolled), (Sure, 1200.0 - scrolled)];
        assert_eq!(reached(&at(0.0), 600.0, 40.0, false, None), Some(Act));
        assert_eq!(reached(&at(470.0), 600.0, 40.0, false, None), Some(Matters));
        assert_eq!(reached(&at(700.0), 600.0, 40.0, false, Some(Takes)), Some(Matters));
        // At the end of the page the last question stands below the top, and is in front when it was asked for.
        assert_eq!(reached(&at(900.0), 600.0, 40.0, true, Some(Sure)), Some(Sure));
        assert_eq!(reached(&at(900.0), 600.0, 40.0, true, None), Some(Takes));
        assert_eq!(reached(&[], 600.0, 40.0, true, Some(Sure)), None);
    }
}
