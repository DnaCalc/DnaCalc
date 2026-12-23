//! Inline completion from the worksheet's adjacent authored text.

use calc_skin::{Coverage, RawValue, grid::Key, query};
use dna_formula_ui::formula_field::FormulaAssist;
use dna_kit::{InputMode, Session};
use leptos::prelude::*;

#[derive(Clone, PartialEq, Eq)]
struct Proposal {
    at: Key,
    revision: u64,
    suffix: String,
    text: String,
}

#[derive(Clone, Copy, Default)]
struct Completion(RwSignal<Option<Proposal>>);

pub(super) fn attach(session: Session, assist: FormulaAssist) {
    let entries = session.following::<query::ColumnEntries>();
    let proposal = Memo::new(move |_| {
        let draft = session.edit();
        let eligible = draft.as_ref().filter(|draft| {
            matches!(draft.mode, InputMode::Enter | InputMode::Edit)
                && !draft.text.is_empty()
                && !draft.text.starts_with(['=', '+', '-', '\''])
        });
        let choices = entries.at(eligible.map(|draft| query::ColumnEntries {
            at: draft.at,
            use_validation: false,
        }));
        let draft = eligible?;
        let revision = session.draft_revision();
        let length = draft.text.encode_utf16().count();
        let caret = assist.caret.get();
        let (start, end) = assist.selection();
        if caret != length
            || start != end
            || assist.composing.get()
            || (draft.mode == InputMode::Edit
                && session
                    .active_entry()
                    .is_some_and(|entry| entry.input == draft.text))
        {
            return None;
        }
        let dna_kit::Live::Ready(answer) = choices else {
            return None;
        };
        let stamp = session.stamp()?;
        if answer.coverage != Coverage::Complete
            || stamp.workbook != answer.stamp.workbook
            || stamp.model != answer.stamp.model
            || stamp.calc != answer.stamp.calc
        {
            return None;
        }
        let prefix = draft.text.to_lowercase();
        let mut candidates = answer.body.entries.into_iter().filter_map(|value| {
            let RawValue::Text(units) = value else {
                return None;
            };
            String::from_utf16(&units)
                .ok()
                .filter(|entry| entry.to_lowercase().starts_with(&prefix))
        });
        let text = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        let (boundary, _) = text.char_indices().nth(draft.text.chars().count())?;
        let suffix = text[boundary..].to_owned();
        Some(Proposal {
            at: draft.at,
            revision,
            suffix,
            text,
        })
    });
    let completion = session.mounted::<Completion>().0;
    Effect::new(move |_| completion.set(proposal.get()));
    assist.set_inline_literal_suggestion(Signal::derive(move || {
        proposal.with(|proposal| proposal.as_ref().map(|proposal| proposal.suffix.clone()))
    }));
    on_cleanup(move || {
        completion.try_set(None);
    });
}

pub(super) fn accept(session: Session) {
    let completion = session.mounted::<Completion>().0;
    let Some(proposal) = completion.try_update(Option::take).flatten() else {
        return;
    };
    if session.draft_revision() == proposal.revision
        && session.edit().is_some_and(|draft| {
            draft.at == proposal.at && matches!(draft.mode, InputMode::Enter | InputMode::Edit)
        })
    {
        // These proposals come from authored text, including text that looks like a number.
        let value = RawValue::Text(proposal.text.encode_utf16().collect());
        session.copy_into_edit(proposal.at, proposal.text, Some(value));
    }
}
