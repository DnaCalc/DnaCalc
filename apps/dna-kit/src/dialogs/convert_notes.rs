//! Review > Notes > Convert to Comments: every note of the worksheet becomes a comment, after a warning.
//!
//! Microsoft's page "The difference between threaded comments and notes" says what is lost: comments have no pictures,
//! shapes or formatted text.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, Tab, Target};
use calc_skin::ModelChange;

const MESSAGE: FieldId = "convert-notes.message";

pub(super) static FAMILY: Family = Family {
    id: "convert-notes",
    command: "classic.convert-notes",
    label: "Convert to Comments",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "convert-notes",
        title: "Convert to Comments",
        accept: "Convert All Notes",
        tabs: vec![Tab {
            id: "convert-notes",
            label: "Convert to Comments",
            fields: vec![Field::new(
                MESSAGE,
                "All notes on this worksheet become comments. Pictures and text formatting in them are removed.",
                Kind::Note,
            )],
        }],
    },
    begin: Family::no_read,
    poll: Family::ready,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |_, target| Ok(Commit::Edit(target.batch("Convert to Comments", ModelChange::ConvertNotes { sheet: target.sheet }))),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};
