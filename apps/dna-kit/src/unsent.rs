//! What a person typed that the workbook on show does not have yet: it is not saved with the workbook and goes when the
//! workbook closes, so File and the question before closing name it.

use crate::Session;

/// What is typed and waiting, each in a few words; empty when the workbook has everything.
pub fn waiting(session: Session) -> Vec<&'static str> {
    [
        (crate::page::input::any_pending(session), "a page's inputs that aren't applied"),
        (crate::page::form_pending(session), "a form's row that isn't submitted"),
        (session.held_edits() > 0, "a Notebook's formulas that haven't run"),
    ]
    .into_iter()
    .filter_map(|(held, words)| held.then_some(words))
    .collect()
}

/// `waiting` as one sentence, for the File page and the question before closing.
pub fn sentence(waiting: &[&str]) -> Option<String> {
    let list = match waiting {
        [] => return None,
        [only] => (*only).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    };
    Some(format!("The workbook doesn't have everything you typed yet: {list}."))
}

#[cfg(test)]
mod tests {
    use super::sentence;

    #[test]
    fn what_was_typed_and_not_sent_is_named_in_one_sentence() {
        assert_eq!(sentence(&[]), None);
        assert_eq!(sentence(&["a", "b", "c"]).unwrap(), "The workbook doesn't have everything you typed yet: a, b and c.");
    }
}
