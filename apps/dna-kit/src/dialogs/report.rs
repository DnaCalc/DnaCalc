//! The report box: all the text that would go to us, a note and an address if the person wants, and one click to send
//! it or not.
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target, Value};
use crate::dialog::piece::Piece;
use crate::report::{self, About};
use crate::{Live, Session};
use dna_forms::Kind as Control;
use leptos::prelude::*;

/// Opens the box on nothing in particular.
pub const OPEN: &str = "report.open";
const NOTE: FieldId = "report.note";
const EMAIL: FieldId = "report.email";
const REMEMBER: FieldId = "report.remember";
const WHOLE: FieldId = "report.whole";
const WIDTH: f64 = 330.;
const HEIGHT: f64 = 104.;

pub static FAMILY: Family = Family {
    id: "report",
    command: OPEN,
    label: "Tell us what's missing",
    chords: &[],
    when: "mode:ready",
    target: Target::sheet,
    spec: |_| Spec {
        id: "report",
        title: "Tell us what's missing",
        accept: "Submit",
        tabs: vec![Tab {
            id: "report",
            label: "Report",
            fields: vec![
                Field::new(NOTE, "&Anything to add? (optional)", Kind::Multiline { max_length: 2_000 }),
                Field::new(EMAIL, "Your &email, only if you want a reply (optional)", Kind::Edit { max_length: 254 }),
                Field::new(REMEMBER, "&Remember this address on this computer", Kind::Check),
                Field::new(WHOLE, "", Kind::Own(&PREVIEW)),
            ],
        }],
    },
    begin: |session, _| {
        let local = session.local::<Local>();
        local.about.set(local.next.try_update(Option::take).flatten().unwrap_or_default());
    },
    poll: |session, _, state| {
        let kept = report::remembered();
        state.set_flag(REMEMBER, kept.is_some());
        let local = session.local::<Local>();
        let again = local.again.try_update(Option::take).flatten();
        state.set_text(NOTE, again.as_ref().map_or_else(String::new, |again| again.note.clone()));
        state.set_text(EMAIL, again.as_ref().map(|again| again.email.clone()).or(kept).unwrap_or_default());
        state.message = again.map(|again| again.why);
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |state, field| field != REMEMBER || state.flag(REMEMBER) == Some(true) || !state.text(EMAIL).trim().is_empty(),
    shown: Family::always,
    changed: |state, field| {
        // Taking the tick away forgets at once, sent or not.
        if field == REMEMBER && state.flag(REMEMBER) == Some(false) {
            report::remember(None);
        }
    },
    press: Family::unlinked,
    commit: |state, _| {
        let email = state.text(EMAIL).trim();
        if !email.is_empty() && !plausible(email) {
            return Err("Check the email address, or leave it empty.".into());
        }
        Ok(Commit::Report {
            note: state.text(NOTE).to_owned(),
            email: email.to_owned(),
            remember: state.flag(REMEMBER) == Some(true),
        })
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// The person's words of a report that did not arrive.
#[derive(Clone)]
struct Again {
    note: String,
    email: String,
    why: String,
}

#[derive(Clone, Copy, Default)]
struct Local {
    about: RwSignal<About>,
    /// What the box that opens next is about.
    next: RwSignal<Option<About>>,
    again: RwSignal<Option<Again>>,
}

static PREVIEW: Own = Own::drawn(|session| {
    let text = dialog::read(session, |state| whole(session, state)).unwrap_or_default();
    let mut piece = Piece::default();
    let top = piece.text("heading", &format!("This is everything that will be sent to {}:", report::receiver()), 0., 0., true, WIDTH).place.h + 3.;
    let sent = piece.put("text", Control::Text { lines: true, secret: false, locked: true, most: 0 }, 0., top, WIDTH, HEIGHT);
    sent.value = dna_forms::Value::Text(text);
    sent.marks = vec![("data-dnacalc".into(), "report-text".into()), ("aria-label".into(), "Everything that will be sent".into())];
    piece
});

fn whole(session: Session, state: &State) -> String {
    session.local::<Local>().about.with(|about| report::text(about, &report::runs_in(), state.text(NOTE), state.text(EMAIL)))
}

/// Something at something. What the address really is, only a mail can tell.
fn plausible(email: &str) -> bool {
    email.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.'))
        && !email.contains(char::is_whitespace)
}

/// Opens the box on what was met.
pub fn open(session: Session, about: About) -> Result<(), String> {
    report::ADDRESS.ok_or(report::NOWHERE)?;
    session.local::<Local>().next.set(Some(about));
    dialog::open_with_target(session, &FAMILY, || Target::sheet(session))
}

/// Submit was pressed: the text that stood in the box goes, and comes back to it if it does not arrive.
pub(crate) fn submit(session: Session, note: String, email: String, remember: bool) {
    if remember {
        report::remember(Some(&email));
    }
    let local = session.local::<Local>();
    let about = local.about.get_untracked();
    let text = report::text(&about, &report::runs_in(), &note, &email);
    report::submit(session, text, move |why| {
        session.say(why.clone());
        // Another dialog keeps its place: the person's words wait for the next time the box opens.
        local.again.set(Some(Again { note, email, why }));
        local.next.set(Some(about));
        if dialog::open(session).is_none() {
            let _ = dialog::open_with_target(session, &FAMILY, || Target::sheet(session));
        }
    });
}
