//! Go To (Alt+Q): the commands and the ribbon's places that match what is typed.

use crate::commands::CommandId;
use calc_skin::names::defined_names_equal;
use crate::{Invocation, Session, ribbon::Leaf};

/// How many lines the list has at most.
const LINES: usize = 10;

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub label: String,
    /// Where on the ribbon it is, for a place of the ribbon.
    pub location: Option<String>,
    pub keys: String,
    pub run: Invocation,
}

/// What can run now and matches `text`. A place of the ribbon matches by its own caption or, with what is typed after
/// it, by the captions of what holds it. A command that has a place on the ribbon is listed there, not once more.
pub fn found(session: Session, leaves: &[Leaf], text: &str) -> Vec<Found> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text.trim_end_matches("...").split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let ready = session.search("");
    let keys = |command: &CommandId| session.chords_for(command).iter().map(crate::mac::shown).collect::<Vec<_>>().join(" / ");
    let mut found: Vec<Found> = Vec::new();
    for leaf in leaves {
        let label = leaf.label.trim_end_matches("...").to_lowercase();
        let location = leaf.location.to_lowercase();
        if !words.iter().any(|word| label.contains(word)) || !words.iter().all(|word| label.contains(word) || location.contains(word)) {
            continue;
        }
        let Some(spec) = ready.iter().find(|spec| spec.id.as_str() == leaf.command) else { continue };
        let run = Invocation { command: spec.id.clone(), args: leaf.args.clone() };
        // Two tabs may hold the same place.
        if !found.iter().any(|other| other.run == run) {
            let keys = if leaf.args.is_null() { keys(&spec.id) } else { String::new() };
            found.push(Found { label: leaf.label.clone(), location: Some(leaf.location.clone()), keys, run });
        }
    }
    let placed: Vec<_> = found.iter().map(|found| found.run.command.clone()).collect();
    found.extend(session.search(&text).into_iter().filter(|spec| !placed.contains(&spec.id)).map(|spec| Found {
        label: spec.label.to_string(), location: None, keys: keys(&spec.id), run: Invocation::of(spec.id),
    }));
    // What begins with the words comes first, then what has them all in its own caption.
    found.sort_by_cached_key(|found| {
        let label = found.label.to_lowercase();
        (!label.starts_with(&text), !words.iter().all(|word| label.contains(word)), label)
    });
    found
}

/// The one that Enter runs: its caption or its command is exactly what is typed.
pub fn exact(found: &[Found], text: &str) -> Option<Invocation> {
    let text = text.trim();
    let named = |label: &str| label.trim_end_matches("...").eq_ignore_ascii_case(text.trim_end_matches("..."));
    found.iter().find(|found| named(&found.label) || found.run.command.as_str().eq_ignore_ascii_case(text)).map(|found| found.run.clone())
}

/// The line that Enter runs before the person moves to another: the one that is typed out, or the first. What reads as a
/// place in the workbook, an address or one of `names`, goes there and marks no line.
pub fn marked(lines: &[Found], names: &[String], text: &str) -> Option<usize> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(run) = exact(lines, text) {
        return lines.iter().position(|line| line.run == run);
    }
    let place = is_address(text) || names.iter().any(|name| defined_names_equal(name, text));
    (!place && !lines.is_empty()).then_some(0)
}

/// `B7`, `$B$7`, `A1:C9`, `Sheet2!A1`, `R3C2`.
fn is_address(text: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let plain = text.replace('$', "").to_ascii_uppercase();
    let letters = plain.bytes().take_while(u8::is_ascii_uppercase).count();
    text.contains(['!', ':'])
        || (1..=3).contains(&letters) && digits(&plain[letters..])
        || plain.strip_prefix('R').and_then(|rest| rest.split_once('C')).is_some_and(|(row, column)| digits(row) && digits(column))
}

/// The lines that are shown.
pub fn first(found: Vec<Found>) -> Vec<Found> {
    found.into_iter().take(LINES).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(label: &str, command: &'static str) -> Found {
        Found { label: label.into(), location: None, keys: String::new(), run: Invocation::of(CommandId::new(command)) }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn enter_runs_the_marked_line_and_leaves_a_place_to_go_to() {
        let lines = [line("Sort Ascending", "data.sort-up"), line("Sort...", "data.sort"), line("Subtotal", "data.subtotal")];
        let names = ["Total".to_owned()];
        let marked = |text: &str| marked(&lines, &names, text);
        assert_eq!(marked("sor"), Some(0));
        assert_eq!(marked("sort"), Some(1), "typed out");
        assert_eq!(marked("data.subtotal"), Some(2));
        for place in ["total", "b7", "$XFD$1048576", "A1:C9", "Sheet2!A1", "'My sheet'!B2", "r3c2"] {
            assert_eq!(marked(place), None, "{place}");
        }
        assert_eq!(marked("  "), None);
        assert_eq!(super::marked(&[], &names, "sort"), None);
    }
}
