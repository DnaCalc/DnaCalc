//! The commands of the PivotTable tabs that change how the PivotTable at the active cell looks: its name, Report Layout,
//! Subtotals, Grand Totals, Blank Rows, PivotTable Style Options and PivotTable Styles.

use calc_skin::{ModelChange, PivotEdit, PivotForm, PivotOption, PivotSettings, PivotSubtotals};
use dna_kit::commands::{Args, PivotState, StateBinding};
use dna_kit::pivots::ActivePivot;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;

use super::model_batch;

/// Each entry with the name of its change in the Undo list.
const LAYOUTS: [(&str, &str, &str, PivotEdit); 14] = [
    ("grid.pivot-subtotals-hidden", "Do Not Show Subtotals", "Subtotals", PivotEdit::Subtotals(PivotSubtotals::Hidden)),
    ("grid.pivot-subtotals-bottom", "Show all Subtotals at Bottom of Group", "Subtotals", PivotEdit::Subtotals(PivotSubtotals::Bottom)),
    ("grid.pivot-subtotals-top", "Show all Subtotals at Top of Group", "Subtotals", PivotEdit::Subtotals(PivotSubtotals::Top)),
    ("grid.pivot-grand-totals-off", "Off for Rows and Columns", "Grand Totals", PivotEdit::GrandTotals { rows: false, columns: false }),
    ("grid.pivot-grand-totals-on", "On for Rows and Columns", "Grand Totals", PivotEdit::GrandTotals { rows: true, columns: true }),
    ("grid.pivot-grand-totals-rows", "On for Rows Only", "Grand Totals", PivotEdit::GrandTotals { rows: true, columns: false }),
    ("grid.pivot-grand-totals-columns", "On for Columns Only", "Grand Totals", PivotEdit::GrandTotals { rows: false, columns: true }),
    ("grid.pivot-form-compact", "Show in Compact Form", "Report Layout", PivotEdit::Form(PivotForm::Compact)),
    ("grid.pivot-form-outline", "Show in Outline Form", "Report Layout", PivotEdit::Form(PivotForm::Outline)),
    ("grid.pivot-form-tabular", "Show in Tabular Form", "Report Layout", PivotEdit::Form(PivotForm::Tabular)),
    ("grid.pivot-repeat-labels", "Repeat All Item Labels", "Report Layout", PivotEdit::RepeatLabels(true)),
    ("grid.pivot-no-repeat-labels", "Do Not Repeat Item Labels", "Report Layout", PivotEdit::RepeatLabels(false)),
    ("grid.pivot-blank-rows", "Insert Blank Line after Each Item", "Blank Rows", PivotEdit::BlankRows(true)),
    ("grid.pivot-no-blank-rows", "Remove Blank Line after Each Item", "Blank Rows", PivotEdit::BlankRows(false)),
];

const OPTIONS: [(&str, &str, PivotOption); 4] = [
    ("grid.pivot-row-headers", "Row Headers", PivotOption::RowHeaders),
    ("grid.pivot-column-headers", "Column Headers", PivotOption::ColumnHeaders),
    ("grid.pivot-banded-rows", "Banded Rows", PivotOption::BandedRows),
    ("grid.pivot-banded-columns", "Banded Columns", PivotOption::BandedColumns),
];

/// The commands of the group Show that PivotTable Options holds too: what each shows, and its setting.
type Shown = (&'static str, &'static str, PivotState, fn(&mut PivotSettings) -> &mut bool);
const SHOWN: [Shown; 2] = [
    ("grid.pivot-buttons", "+/- Buttons", PivotState::Buttons, |settings| &mut settings.buttons),
    ("grid.pivot-field-headers", "Field Headers", PivotState::FieldHeaders, |settings| &mut settings.field_headers),
];

fn change(session: Session, label: &str, change: PivotEdit) -> Result<(), String> {
    let facts = session.local::<ActivePivot>().0.get_untracked().ok_or("Select a cell of a PivotTable.")?;
    let stamp = session.stamp().ok_or("Open the workbook first.")?;
    session.submit(model_batch(stamp, label, ModelChange::ChangePivot { at: facts.area.0, change }));
    Ok(())
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let mut commands: Vec<_> = LAYOUTS.into_iter().map(|(id, label, entry, edit)| {
        ViewCommand::new(view, id, label, &[], move |_| change(session, entry, edit.clone()))
            .when("mode:ready && writable")
            .state(StateBinding::Pivot(PivotState::Any))
    }).collect();
    commands.extend(OPTIONS.into_iter().map(|(id, label, option)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let on = session.local::<ActivePivot>().0.with_untracked(|facts| facts.as_ref().is_some_and(|facts| facts.options.contains(&option)));
            change(session, label, PivotEdit::Option { option, on: !on })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Option(option)))
    }));
    commands.extend(SHOWN.into_iter().map(|(id, label, state, setting)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let held = session.local::<ActivePivot>().0.with_untracked(|facts| facts.as_ref().map(|facts| (facts.name.clone(), facts.settings.clone())));
            let (name, mut settings) = held.ok_or("Select a cell of a PivotTable.")?;
            let on = setting(&mut settings);
            *on = !*on;
            change(session, label, PivotEdit::Settings { name, settings })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(state))
    }));
    commands.push(
        ViewCommand::new(view, "grid.pivot-style", "PivotTable Styles", &[], move |invocation| {
            let style = invocation.args.as_str().ok_or("Choose a PivotTable style.")?;
            change(session, "PivotTable Styles", PivotEdit::Style(Some(style.to_owned())))
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Pivot(PivotState::Any)),
    );
    commands.push(
        ViewCommand::new(view, "grid.pivot-style-clear", "Clear PivotTable Style", &[], move |_| change(session, "PivotTable Styles", PivotEdit::Style(None)))
            .when("mode:ready && writable")
            .state(StateBinding::Pivot(PivotState::Any)),
    );
    commands.push(
        ViewCommand::new(view, "grid.pivot-name", "PivotTable Name", &[], move |invocation| {
            let name = invocation.args.as_str().ok_or("Enter a name for the PivotTable.")?.trim().to_owned();
            if session.local::<ActivePivot>().0.with_untracked(|facts| facts.as_ref().is_some_and(|facts| facts.name == name)) {
                return Ok(());
            }
            change(session, "PivotTable Name", PivotEdit::Name(name))
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Pivot(PivotState::Name)),
    );
    commands
}
