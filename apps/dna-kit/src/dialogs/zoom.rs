use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::Operation;
use calc_skin::grid::Sheet;
use leptos::prelude::*;

pub const COMMAND: &str = "classic.zoom";
const PERCENT: FieldId = "zoom.percent";

/// The zoom, in percent, that two fingers on a touchpad have the sheet at while they move, before it is drawn there.
#[derive(Clone, Copy)]
pub struct Fingers(RwSignal<Option<u16>>);

impl Default for Fingers {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

impl Fingers {
    pub fn percent(self) -> Option<u16> {
        self.0.get()
    }

    pub fn show(self, percent: Option<u16>) {
        if self.0.try_get_untracked().is_some_and(|before| before != percent) {
            self.0.set(percent);
        }
    }
}

pub static FAMILY: Family = Family {
    id: "zoom",
    command: COMMAND,
    label: "Zoom",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "zoom",
        title: "Zoom",
        accept: "OK",
        tabs: vec![Tab {
            id: "zoom",
            label: "Zoom",
            fields: vec![Field::new(
                PERCENT,
                "&Magnification (%)",
                Kind::Edit { max_length: 8 },
            )],
        }],
    },
    begin: Family::no_read,
    poll,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let active_sheet = session.active().map(|at| Sheet(at.0, at.1));
    // The host keeps the geometry answer when an authored edit leaves it unchanged.
    match session.worksheet_geometry() {
        Live::Ready(answer)
            if answer.stamp.workbook == target.workbook && active_sheet == Some(target.sheet) =>
        {
            state.set_text(PERCENT, answer.body.zoom.to_string());
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    if !state.changed(PERCENT) {
        return Ok(Commit::Nothing);
    }
    let text = state.text(PERCENT).trim();
    let percent = text
        .strip_suffix('%')
        .unwrap_or(text)
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|percent| (10..=400).contains(percent))
        .ok_or("Zoom must be between 10% and 400%.")?;
    Ok(Commit::Run(
        Operation::SetWorksheetZoom {
            workbook: target.workbook,
            sheet: target.sheet,
            percent,
        },
        None,
    ))
}
