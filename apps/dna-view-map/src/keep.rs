//! Writes what the scope recorded on a worksheet.

use super::*;
use crate::edits::{after, back_to, enter, literal, on_new_sheet, submit};
use crate::studio::Studio;
use crate::time;
use calc_skin::{Change, ModelChange};

/// Writes what the scope recorded on a new worksheet, with a chart.
pub(super) fn keep(session: Session, state: Studio) -> Result<(), String> {
    state.picture().ok_or("Open the Model map first.")?;
    let recording = state.held.get_untracked().unwrap_or_else(|| state.recording.get_untracked());
    let probes = state.probes.get_untracked();
    if recording.workbook != session.stamp().map(|stamp| stamp.workbook) {
        return Err("This recording is from another workbook.".into());
    }
    let run = recording.now;
    if run.ticks.len() < 2 || probes.is_empty() {
        return Err("There is nothing on the scope to keep yet.".into());
    }
    // A chart of more points than this says no more, and a worksheet of fewer cells is there at once.
    const ROWS: usize = 1_000;
    let from = run.ticks.len().saturating_sub(ROWS);
    let names = untrack(|| state.called(session, &probes));
    let back = back_to(session);
    let made = RwSignal::new(None::<Sheet>);
    let (rows, columns) = (run.ticks.len() - from, probes.len());
    on_new_sheet(session, "Recording", "Keep the recording", move |sheet, _| {
        made.set(Some(sheet));
        let at = |row: usize, column: usize| time::cell(sheet, row as u32 + 1, column as u32 + 1);
        let mut changes = vec![enter(at(0, 0), "'Tick")];
        changes.extend(names.iter().enumerate().map(|(column, name)| enter(at(0, column + 1), format!("'{name}"))));
        for (row, index) in (from..run.ticks.len()).enumerate() {
            changes.push(literal(at(row + 1, 0), run.ticks[index]));
            for (column, probe) in probes.iter().enumerate() {
                if let Some(value) = run.series.get(probe).and_then(|series| series.get(index)).filter(|value| value.is_finite()) {
                    changes.push(literal(at(row + 1, column + 1), *value));
                }
            }
        }
        changes
    }, move || {
        back();
        // The host takes a chart as a change of its own.
        let there = move || session.summary().is_some_and(|summary| summary.sheets.iter().any(|entry| Some(entry.sheet) == made.get_untracked()));
        after(session, there, move || {
            let Some(sheet) = made.get_untracked() else { return Ok(()) };
            let at = |row: usize, column: usize| time::cell(sheet, row as u32 + 1, column as u32 + 1);
            let chart = Change::Model(ModelChange::InsertChart {
                selected: Area(at(0, 0), at(rows, columns)),
                chart: calc_skin::ChartChoice::Scatter,
                shown: Area(at(1, columns + 2), at(20, columns + 12)),
                // A short recording has more channels than ticks.
                by_rows: Some(false),
            });
            submit(session, "Chart the recording", vec![chart], move || session.say("The recording is on a worksheet of its own, with a chart."))
        });
    })
}
