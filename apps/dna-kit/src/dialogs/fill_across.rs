//! Fill Across Worksheets: what the selected cells give the same cells of the other selected worksheets.

use crate::Live;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, Tab, Target};
use calc_skin::{FillAcross, ModelChange};

const WHAT: FieldId = "fill-across.what";

pub(super) static FAMILY: Family = Family {
    id: "fill-across",
    command: "classic.fill-across",
    label: "Fill Across Worksheets",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        let target = Target::selection(session)?;
        if session.selection().is_none_or(|selection| selection.grouped.len() < 2) {
            return Err("Select the worksheets to fill first: hold Ctrl and click their tabs.".into());
        }
        Ok(target)
    },
    spec: |_| Spec {
        id: "fill-across",
        title: "Fill Across Worksheets",
        accept: "OK",
        tabs: vec![Tab {
            id: "fill-across",
            label: "Fill",
            fields: vec![Field::new(WHAT, "Fill", Kind::Options(vec![
                Choice::new("all", "&All"), Choice::new("contents", "&Contents"), Choice::new("formats", "&Formats"),
            ]))],
        }],
    },
    begin: Family::no_read,
    poll: |_, _, state| {
        state.set_choice(WHAT, "all");
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: Family::no_custom,
    commit: |state, target| {
        let what = match state.choice(WHAT) {
            Some("contents") => FillAcross::Contents,
            Some("formats") => FillAcross::Formats,
            _ => FillAcross::All,
        };
        // The session names the selected worksheets.
        Ok(Commit::Edit(target.batch("Fill Across Worksheets", ModelChange::FillAcross { areas: target.areas.clone(), sheets: Vec::new(), what })))
    },
    done: Family::no_done,
    modal: true,
};
