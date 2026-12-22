//! Home > Merge & Center: Merge & Center, Merge Across, Merge Cells and Unmerge Cells (dc-971p.73).
//!
//! Each command reads the selection's merge state from the workbook first. A merge that would
//! clear a value outside the cell each merged area keeps asks first, as Excel's does, and OK
//! merges at the revision the command read. Merge & Center over a selection of merged cells
//! splits them, as Excel's toggle button does.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, open_with_target};
use crate::{InputMode, Session, ViewCommand};
use calc_skin::grid::Area;
use calc_skin::query::CellFormatFor;
use calc_skin::{CellFormatFacts, CellFormatting, HorizontalAlignment, ModelChange};

pub const CENTER: &str = "classic.merge-center";
pub const ACROSS: &str = "classic.merge-across";
pub const CELLS: &str = "classic.merge-cells";
pub const UNMERGE: &str = "classic.unmerge-cells";

const MESSAGE: FieldId = "merge.message";

/// What Excel says before a merge discards values.
pub const WARNING: &str = "Merging cells only keeps the upper-left value and discards other values.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    Center,
    Across,
    Cells,
    Unmerge,
}

impl Merge {
    pub fn label(self) -> &'static str {
        match self {
            Self::Center => "Merge & Center",
            Self::Across => "Merge Across",
            Self::Cells => "Merge Cells",
            Self::Unmerge => "Unmerge Cells",
        }
    }

    /// The one workbook change that does it.
    pub fn change(self, areas: Vec<Area>) -> ModelChange {
        let format = |format: CellFormatting| ModelChange::FormatCells { areas: areas.clone(), format: Box::new(format) };
        match self {
            Self::Center => format(CellFormatting {
                merge: Some(true),
                horizontal: Some(HorizontalAlignment::Center),
                ..Default::default()
            }),
            Self::Cells => format(CellFormatting { merge: Some(true), ..Default::default() }),
            Self::Unmerge => format(CellFormatting { merge: Some(false), ..Default::default() }),
            Self::Across => ModelChange::MergeAcross { areas },
        }
    }

    fn warning(self) -> &'static Family {
        match self {
            Self::Across => &ACROSS_WARNING,
            Self::Cells => &CELLS_WARNING,
            Self::Center | Self::Unmerge => &CENTER_WARNING,
        }
    }
}

/// What a merge command does over a selection the workbook described.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Nothing,
    Apply(Merge),
    Ask(Merge),
}

pub fn plan(merge: Merge, facts: &CellFormatFacts) -> Plan {
    match merge {
        Merge::Unmerge if facts.common.merge == Some(false) => Plan::Nothing,
        Merge::Center if facts.common.merge == Some(true) => Plan::Apply(Merge::Unmerge),
        Merge::Across if facts.merge_across_discards => Plan::Ask(merge),
        Merge::Center | Merge::Cells if facts.merge_discards => Plan::Ask(merge),
        _ => Plan::Apply(merge),
    }
}

const fn warning(command: &'static str, commit: fn(&State, &Target) -> Result<Commit, String>) -> Family {
    Family {
        id: "merge-warning",
        command,
        label: "Merge Cells",
        chords: &[],
        when: "mode:ready && writable",
        target: Target::selection,
        spec: |_| Spec {
            id: "merge-warning",
            title: "DNA Calc",
            accept: "OK",
            tabs: vec![Tab {
                id: "merge-warning",
                label: "Merge Cells",
                fields: vec![Field::new(MESSAGE, WARNING, Kind::Note)],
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
        commit,
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn commit(merge: Merge, target: &Target) -> Result<Commit, String> {
    Ok(Commit::Edit(target.batch(merge.label(), merge.change(target.areas.clone()))))
}

pub static CENTER_WARNING: Family = warning("classic.merge-center.confirm", |_, target| commit(Merge::Center, target));
pub static ACROSS_WARNING: Family = warning("classic.merge-across.confirm", |_, target| commit(Merge::Across, target));
pub static CELLS_WARNING: Family = warning("classic.merge-cells.confirm", |_, target| commit(Merge::Cells, target));

fn run(session: Session, merge: Merge) -> Result<(), String> {
    let target = Target::selection(session)?;
    let view = session.view();
    let request = CellFormatFor { areas: target.areas.clone(), active: target.active };
    session.ask_once(request, move |result| {
        let current = Target::selection(session).ok();
        if current.as_ref() != Some(&target) || session.view() != view || session.mode() != InputMode::Ready {
            return;
        }
        let facts = match result {
            Ok(answer) if answer.stamp.workbook == target.workbook && answer.stamp.model == target.revision => answer.body,
            Ok(_) => return,
            Err(reason) => return session.refuse(reason),
        };
        match plan(merge, &facts) {
            Plan::Nothing => {}
            Plan::Apply(applied) => session.submit(target.batch(merge.label(), applied.change(target.areas.clone()))),
            Plan::Ask(asked) => {
                let family = asked.warning();
                let opened = target.clone();
                if let Err(reason) = open_with_target(session, family, move || Ok(opened)) {
                    session.refuse(calc_skin::Refusal::Invalid { reason });
                }
            }
        }
    });
    Ok(())
}

pub fn commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    [(CENTER, Merge::Center), (ACROSS, Merge::Across), (CELLS, Merge::Cells), (UNMERGE, Merge::Unmerge)]
        .into_iter()
        .map(|(id, merge)| {
            ViewCommand::new(view, id, merge.label(), &[], move |_| run(session, merge)).when("mode:ready && writable")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(merge: Option<bool>, merge_discards: bool, merge_across_discards: bool) -> CellFormatFacts {
        CellFormatFacts {
            common: CellFormatting { merge, ..Default::default() },
            active: calc_skin::grid::Key(0, 1, 1, 1),
            sample: calc_skin::RawValue::Blank,
            sample_text: String::new(),
            custom_formats: Vec::new(),
            normal_font: ("Calibri".into(), "11".into()),
            date1904: false,
            merge_discards,
            merge_across_discards,
            active_format: None,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn merge_commands_ask_only_when_values_would_be_lost_and_merge_and_center_toggles() {
        let plain = facts(Some(false), false, false);
        assert_eq!(plan(Merge::Center, &plain), Plan::Apply(Merge::Center));
        assert_eq!(plan(Merge::Cells, &plain), Plan::Apply(Merge::Cells));
        assert_eq!(plan(Merge::Across, &plain), Plan::Apply(Merge::Across));
        assert_eq!(plan(Merge::Unmerge, &plain), Plan::Nothing);

        // Values in other rows are lost to a merge but not to Merge Across.
        let rows = facts(Some(false), true, false);
        assert_eq!(plan(Merge::Center, &rows), Plan::Ask(Merge::Center));
        assert_eq!(plan(Merge::Cells, &rows), Plan::Ask(Merge::Cells));
        assert_eq!(plan(Merge::Across, &rows), Plan::Apply(Merge::Across));
        assert_eq!(plan(Merge::Across, &facts(None, true, true)), Plan::Ask(Merge::Across));

        let merged = facts(Some(true), false, false);
        assert_eq!(plan(Merge::Center, &merged), Plan::Apply(Merge::Unmerge));
        assert_eq!(plan(Merge::Unmerge, &merged), Plan::Apply(Merge::Unmerge));
        assert_eq!(plan(Merge::Unmerge, &facts(None, false, false)), Plan::Apply(Merge::Unmerge));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn merge_and_center_is_one_format_cells_change_and_merge_across_its_own() {
        let area = Area(calc_skin::grid::Key(0, 1, 2, 2), calc_skin::grid::Key(0, 1, 3, 4));
        let ModelChange::FormatCells { format, .. } = Merge::Center.change(vec![area]) else {
            panic!("Merge & Center formats the cells");
        };
        assert_eq!((format.merge, format.horizontal), (Some(true), Some(HorizontalAlignment::Center)));
        assert_eq!(Merge::Across.change(vec![area]), ModelChange::MergeAcross { areas: vec![area] });
    }
}
