//! The choices about what DNA Calc does where it cannot be as Excel (docs/design/COMPATIBILITY.md), and the way to get a
//! hidden sign back.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, fonts, notice};

pub const OPEN: &str = "classic.compatibility";
const APTOS: FieldId = "compatibility.aptos";
const NOW: FieldId = "compatibility.now";
const SIGN: FieldId = "compatibility.font-sign";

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
                Field::new(SIGN, "&Show an amber (i) at the font box when a font is missing", Kind::Check),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |_, _, state| {
        let own = fonts::prefers_own();
        state.set_choice(APTOS, if own { "morrow" } else { "aptos" });
        state.set_text(NOW, now(fonts::source(), own));
        state.set_flag(SIGN, notice::shown(fonts::NOTICE));
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state: &State, _| Ok(Commit::Compatibility {
        own: state.changed(APTOS).then(|| state.choice(APTOS) == Some("morrow")),
        sign: state.changed(SIGN).then(|| state.flag(SIGN).unwrap_or(true)),
    }),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};
