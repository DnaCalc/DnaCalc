//! The one place for every choice about what DNA Calc does where it cannot be as Excel, or where Excel itself differs from
//! one computer to the next (docs/design/COMPATIBILITY.md), and the way to get a hidden card back. A new lever gets its
//! field here.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, ViewCommand, dialog, fonts, notice};
use super::processor;

pub const OPEN: &str = "classic.compatibility";
const APTOS: FieldId = "compatibility.aptos";
const NOW: FieldId = "compatibility.now";
const CARD: FieldId = "compatibility.font-card";

fn now(source: fonts::Source, prefers_own: bool) -> &'static str {
    match source {
        fonts::Source::Installed => "Aptos is installed on this computer, and DNA Calc uses it.",
        fonts::Source::Office => "Office has Aptos on this computer, and DNA Calc uses that.",
        fonts::Source::Own if prefers_own => "DNA Calc shows Aptos in Morrow Sans, an open font that is as wide.",
        fonts::Source::Own => "This computer has no Aptos that DNA Calc can use, so you see it in Morrow Sans, an open font that is as wide.",
    }
}

pub static FAMILY: Family = Family {
    id: "compatibility",
    command: OPEN,
    label: "Compatibility",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "compatibility",
        title: "Compatibility",
        accept: "OK",
        tabs: vec![Tab {
            id: "fonts",
            label: "Fonts",
            fields: vec![
                Field::new(APTOS, "Aptos, the font of new workbooks", Kind::Options(vec![
                    Choice::new("aptos", "Use &Aptos when this computer has it"),
                    Choice::new("morrow", "Always use &Morrow Sans in its place"),
                ])),
                Field::new(NOW, "", Kind::Note),
                Field::new(CARD, "&Show the card at the font box when a font is missing", Kind::Check),
            ],
        }, processor::tab()],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        if !processor::poll(session, state) {
            return Live::Loading;
        }
        let own = fonts::prefers_own();
        state.set_choice(APTOS, if own { "morrow" } else { "aptos" });
        state.set_text(NOW, now(fonts::source(), own));
        state.set_flag(CARD, notice::shown(fonts::NOTICE));
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: processor::enabled,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state: &State, _| {
        let (processor, excel) = processor::chosen(state)?;
        Ok(Commit::Compatibility {
            own: state.changed(APTOS).then(|| state.choice(APTOS) == Some("morrow")),
            card: state.changed(CARD).then(|| state.flag(CARD).unwrap_or(true)),
            processor,
            excel,
        })
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// The dialog on its tab for the calculation.
pub fn command(view: &crate::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, processor::OPEN, "Compatibility: Calculation", &[], move |_| {
        session.command(OPEN).map_err(|error| format!("{error:?}"))?;
        dialog::show(session, processor::TAB);
        Ok(())
    })
    .when(FAMILY.when)
}
