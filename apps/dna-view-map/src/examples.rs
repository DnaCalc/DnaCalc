//! Models to start from, as cells, names and memories of this workbook.

use super::*;
use crate::edits::{back_to, enter, later, on_new_sheet, settings, submit};
use crate::memories::next_formula;
use crate::time::{self, Writing};
use dna_kit::named_line::definition;

/// A model to start from.
pub(super) struct Example {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// The size of a tick and the ticks per second, for a model with time.
    time: Option<(&'static str, &'static str)>,
    cells: &'static [(&'static str, &'static str)],
    /// Name, start, what it becomes next, and whether that is added to it.
    memories: &'static [(&'static str, &'static str, &'static str, bool)],
}

pub(super) const EXAMPLES: &[Example] = &[
    Example {
        id: "thermostat",
        title: "A thermostat that is late",
        about: "A room, a heater and a sensor that is one tick behind. Turn Gain up and the room starts to swing.",
        time: Some(("=1/2", "10")),
        cells: &[
            ("Goal", "20"), ("Outside", "5"), ("Gain", "1"), ("Heating", "=MAX(0,Gain*(Goal-Sensor))"), ("Loss", "=(Room-Outside)/5"),
        ],
        memories: &[("Room", "5", "Heating-Loss", true), ("Sensor", "5", "Room", false)],
    },
    Example {
        id: "foxes",
        title: "Foxes and rabbits",
        about: "Two stocks that feed each other. Put them on the scope against each other to see the orbit.",
        time: Some(("=1/20", "20")),
        cells: &[
            ("Births", "=Rabbits*11/10"), ("Eaten", "=Rabbits*Foxes*4/10"), ("Litters", "=Rabbits*Foxes/10"), ("Deaths", "=Foxes*4/10"),
        ],
        memories: &[("Rabbits", "10", "Births-Eaten", true), ("Foxes", "5", "Litters-Deaths", true)],
    },
    Example {
        id: "interest",
        title: "Interest on the average balance",
        about: "A circle within one calculation, without time: the interest needs the closing balance, and that needs the interest.",
        time: None,
        cells: &[
            ("Opening", "1000"), ("Rate", "10%"), ("Payment", "200"), ("Average", "=(Opening+Closing)/2"), ("Interest", "=Average*Rate"),
            ("Closing", "=Opening+Interest-Payment"),
        ],
        memories: &[],
    },
];

pub(super) fn example(session: Session, state: MapState, id: &str) -> Result<(), String> {
    let example = EXAMPLES.iter().find(|example| example.id == id).ok_or("Choose one of the models.")?;
    let sheet = add::backing(session, state).ok_or("The workbook has no visible worksheet for the model.")?;
    let own_name = sheet_name(session, sheet);
    let boxes = move |clock: Option<(Sheet, &str)>| {
        let mut changes = Vec::new();
        let names = example.cells.iter().map(|(name, _)| *name).chain(example.memories.iter().map(|(name, ..)| *name));
        for (row, name) in (2..).zip(names) {
            changes.push(enter(time::cell(sheet, row, 1), format!("'{name}")));
            changes.push(definition(name, &own_name, time::cell(sheet, row, 2)));
        }
        changes.extend((2..).zip(example.cells).map(|(row, (_, held))| enter(time::cell(sheet, row, 2), *held)));
        if let Some((shelf, shelf_name)) = clock {
            for (index, (name, start, next, stock)) in example.memories.iter().enumerate() {
                let now = time::cell(sheet, (2 + example.cells.len() + index) as u32, 2);
                let next = next_formula(name, next, *stock, Some("Time.Step"));
                changes.extend(time::memory_changes(shelf, shelf_name, time::FIRST_MEMORY + index as u32, "Time.Tick", &Writing { now, name, start, next: &next }));
            }
        }
        changes
    };
    let Some((step, rate)) = example.time else {
        return submit(session, "Start from a model", boxes(None), || {});
    };
    let (now, studio, back) = (settings(session), state.studio, back_to(session));
    // The model fills another worksheet than the clock's, so it is a change of its own.
    on_new_sheet(session, time::SHEET, "Add time", move |sheet, name| {
        let mut changes = time::clock_changes(sheet, name, now);
        changes.extend([enter(time::cell(sheet, 3, 2), step), enter(time::cell(sheet, 4, 2), rate)]);
        changes
    }, move || {
        back();
        later(session, studio, move || {
            let clock = studio.drawn()?.clock.ok_or("The clock is gone.")?;
            let shelf = Sheet(clock.tick.0, clock.tick.1);
            submit(session, "Start from a model", boxes(Some((shelf, &sheet_name(session, shelf)))), || {})
        });
    })
}
