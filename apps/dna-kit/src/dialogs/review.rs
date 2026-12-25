//! Worksheet annotations use the active cell and the revision on which the dialog opened.
use super::cell_read;
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{ModelChange, Refusal, ReviewChange};
use leptos::prelude::GetUntracked;

const AUTHOR: FieldId = "review.author";
const TEXT: FieldId = "review.text";
const THREAD: FieldId = "review.thread";
const EXISTING: FieldId = "review.existing";
/// Show All Notes is on, so a new note stays open too.
const STAYS: FieldId = "review.stays";

pub static NOTE: Family = Family {
    id: "cell-note",
    command: "classic.cell-note",
    label: "New or Edit Note",
    chords: &["Shift+F2"],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| spec(false),
    begin: cell_read::begin,
    poll,
    end: cell_read::end,
    enabled: |state, id| id != THREAD && !(id == AUTHOR && editing_note(state)),
    shown: |state, id| id != THREAD || !state.text(THREAD).is_empty(),
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

pub static COMMENT: Family = Family {
    id: "cell-comment",
    command: "classic.cell-comment",
    label: "New Comment or Reply",
    chords: &["Ctrl+Shift+F2"],
    spec: |_| spec(true),
    ..NOTE
};

fn spec(threaded: bool) -> Spec {
    let (id, title) = if threaded { ("cell-comment", "Comment") } else { ("cell-note", "Note") };
    let mut fields = Vec::new();
    if threaded {
        fields.push(Field::new(THREAD, "Conversation", Kind::Multiline { max_length: u16::MAX }));
    }
    fields.push(Field::new(AUTHOR, "&Author", Kind::Edit { max_length: 255 }));
    fields.push(Field::new(TEXT, "&Text", Kind::Multiline { max_length: 32_767 }));
    Spec {
        id,
        title,
        accept: if threaded { "Post" } else { "OK" },
        tabs: vec![Tab { id, label: title, fields }],
    }
}

fn editing_note(state: &State) -> bool {
    state.spec.id == NOTE.id && state.flag(EXISTING) == Some(true)
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let cell = match cell_read::read(session, target) {
        Live::Ready(cell) => cell,
        Live::Refused(reason) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    state.set_flag(STAYS, session.local::<crate::note_display::NoteDisplay>().all.get_untracked());
    let Some(review) = cell.and_then(|cell| cell.review) else { return Live::Ready(()) };
    if review.threaded != (state.spec.id == COMMENT.id) {
        return Live::Refused(Refusal::Invalid {
            reason: if review.threaded { "This cell already has a comment." } else { "This cell already has a note." }.into(),
        });
    }
    state.set_flag(EXISTING, true);
    if review.messages.is_empty() || (!review.threaded && review.messages.len() != 1) {
        return Live::Refused(Refusal::NotModelled {
            owner: "dc-971p.74".into(),
            what: "An oversized conversation or multiple notes on one cell".into(),
        });
    }
    if review.threaded {
        state.set_text(THREAD, review.transcript());
    } else {
        state.set_text(AUTHOR, &review.messages[0].author);
        state.set_text(TEXT, &review.messages[0].text);
    }
    Live::Ready(())
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let author = state.text(AUTHOR).trim().to_owned();
    let text = state.text(TEXT).to_owned();
    if editing_note(state) && !state.changed(TEXT) {
        return Ok(Commit::Nothing);
    }
    if !editing_note(state) && author.is_empty() {
        return Err("Enter the author's name.".into());
    }
    if text.trim().is_empty() {
        return Err("Enter some text.".into());
    }
    let (label, change) = if state.spec.id == COMMENT.id {
        let reply = state.flag(EXISTING) == Some(true);
        #[cfg(target_arch = "wasm32")]
        let now = crate::format_utc_millis(leptos::web_sys::js_sys::Date::now() as u64);
        #[cfg(not(target_arch = "wasm32"))]
        let now: Option<String> = None;
        let timestamp = now.ok_or("A comment requires the current date and time.")?;
        (if reply { "Reply" } else { "New Comment" }, ReviewChange::Comment { author, text, timestamp, reply })
    } else if editing_note(state) {
        ("Edit Note", ReviewChange::EditNote { text })
    } else {
        ("New Note", ReviewChange::NewNote { author, text, shown: state.flag(STAYS) == Some(true) })
    };
    Ok(Commit::Edit(target.batch(label, ModelChange::ReviewCell { at: target.active, change })))
}
