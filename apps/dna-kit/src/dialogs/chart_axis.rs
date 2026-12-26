//! Format Axis: how an axis of the selected chart counts, and what stands beside it.

use super::chart_design::{NAME, edit, facts, family, one_tab};
use crate::dialog::{Choice, Family, Field, FieldId, Kind, State};
use crate::{Live, Session};
use calc_skin::{AxisLabels, AxisMarks, ChartAxisFormat, ChartAxisName, ChartEdit, ChartPart};
use leptos::prelude::untrack;

const AXIS: FieldId = "format-axis.axis";
const NOW: FieldId = "format-axis.now";
const MINIMUM: FieldId = "format-axis.minimum";
const MAXIMUM: FieldId = "format-axis.maximum";
const MAJOR: FieldId = "format-axis.major";
const MINOR: FieldId = "format-axis.minor";
const UNIT: FieldId = "format-axis.unit";
const LOGARITHMIC: FieldId = "format-axis.logarithmic";
const BASE: FieldId = "format-axis.base";
const REVERSED: FieldId = "format-axis.reversed";
const MAJOR_MARKS: FieldId = "format-axis.major-marks";
const MINOR_MARKS: FieldId = "format-axis.minor-marks";
const LABELS: FieldId = "format-axis.labels";
const EVERY: FieldId = "format-axis.every";
const FORMAT: FieldId = "format-axis.format";
/// Never shown: the axes of the chart as it is.
const HELD: FieldId = "format-axis.held";

/// What the dialog changes of an axis.
const SETTINGS: [FieldId; 13] = [MINIMUM, MAXIMUM, MAJOR, MINOR, UNIT, LOGARITHMIC, BASE, REVERSED, MAJOR_MARKS, MINOR_MARKS, LABELS, EVERY, FORMAT];

const MARKS: [(AxisMarks, &str, &str); 4] = [
    (AxisMarks::None, "none", "None"),
    (AxisMarks::Inside, "inside", "Inside"),
    (AxisMarks::Outside, "outside", "Outside"),
    (AxisMarks::Cross, "cross", "Cross"),
];

const PLACES: [(AxisLabels, &str, &str); 4] = [
    (AxisLabels::Beside, "beside", "Next to Axis"),
    (AxisLabels::High, "high", "High"),
    (AxisLabels::Low, "low", "Low"),
    (AxisLabels::None, "none", "None"),
];

/// Display units, by the names a file has for them.
const UNITS: [(&str, &str); 10] = [
    ("", "None"),
    ("hundreds", "Hundreds"),
    ("thousands", "Thousands"),
    ("tenThousands", "10000"),
    ("hundredThousands", "100000"),
    ("millions", "Millions"),
    ("tenMillions", "10000000"),
    ("hundredMillions", "100000000"),
    ("billions", "Billions"),
    ("trillions", "Trillions"),
];

const FORMATS: [&str; 9] = ["General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00", "yyyy-mm-dd"];

fn axes(state: &State) -> Vec<ChartAxisName> {
    serde_json::from_str(state.text(HELD)).unwrap_or_default()
}

fn chosen(state: &State) -> Option<ChartAxisName> {
    let id: u32 = state.choice(AXIS)?.parse().ok()?;
    axes(state).into_iter().find(|axis| axis.id == id)
}

fn counts(state: &State) -> bool {
    chosen(state).and_then(|axis| axis.format).is_some_and(|format| format.values)
}

/// Shows the settings of the chosen axis.
fn show(state: &mut State) {
    let Some(format) = chosen(state).and_then(|axis| axis.format) else { return };
    let ChartAxisFormat { minimum, maximum, major, minor, log_base, reversed, unit, major_marks, minor_marks, labels, number_format, label_every, drawn, .. } = *format;
    let now = drawn.map(|[from, to, step]| format!("An empty box is automatic. The axis goes from {from} to {to} in steps of {step} now."));
    state.set_text(NOW, now.unwrap_or_else(|| "An empty box is automatic.".into()));
    for (field, value) in [(MINIMUM, minimum), (MAXIMUM, maximum), (MAJOR, major), (MINOR, minor), (FORMAT, number_format)] {
        state.set_text(field, value.unwrap_or_default());
    }
    state.set_flag(LOGARITHMIC, log_base.is_some());
    state.set_text(BASE, log_base.unwrap_or_else(|| "10".into()));
    state.set_flag(REVERSED, reversed);
    let unit = unit.unwrap_or_default();
    let mut units: Vec<Choice> = UNITS.iter().map(|(value, label)| Choice::new(*value, *label)).collect();
    if !UNITS.iter().any(|(value, _)| *value == unit) {
        units.push(Choice::new(unit.clone(), unit.clone()));
    }
    state.set_choices(UNIT, units);
    state.set_choice(UNIT, unit);
    for (field, own) in [(MAJOR_MARKS, major_marks), (MINOR_MARKS, minor_marks)] {
        let (_, value, _) = MARKS.iter().find(|(mark, ..)| *mark == own).unwrap_or(&MARKS[0]);
        state.set_choice(field, *value);
    }
    let (_, value, _) = PLACES.iter().find(|(place, ..)| *place == labels).unwrap_or(&PLACES[0]);
    state.set_choice(LABELS, *value);
    state.set_text(EVERY, label_every.map(|every| every.to_string()).unwrap_or_default());
    state.settle();
}

/// What the boxes say.
fn read(state: &State) -> Result<ChartAxisFormat, String> {
    let words = |field| Some(state.text(field).trim().to_owned()).filter(|text: &String| !text.is_empty());
    let values = counts(state);
    let number = |field, what: &str, least: Option<f64>| -> Result<Option<String>, String> {
        let Some(text) = words(field).filter(|_| values) else { return Ok(None) };
        match text.parse::<f64>() {
            Ok(value) if value.is_finite() && least.is_none_or(|least| value > least) => Ok(Some(value.to_string())),
            _ => Err(format!("{what} must be a number{}.", if least.is_some() { " above zero" } else { "" })),
        }
    };
    let mark = |field| MARKS.iter().find(|(_, value, _)| state.choice(field) == Some(*value)).map(|(mark, ..)| *mark).unwrap_or_default();
    let log_base = if values && state.flag(LOGARITHMIC) == Some(true) {
        let base = number(BASE, "The base", Some(0.))?.filter(|base| base.parse::<f64>().is_ok_and(|base| (2.0..=1000.0).contains(&base)));
        Some(base.ok_or("The base must be a number between 2 and 1000.")?)
    } else {
        None
    };
    let label_every = match words(EVERY).filter(|_| !values) {
        None => None,
        Some(text) => Some(text.parse::<u32>().ok().filter(|every| (1..=31_999).contains(every)).ok_or("The interval between labels must be a whole number of 1 or more.")?),
    };
    Ok(ChartAxisFormat {
        values,
        minimum: number(MINIMUM, "The minimum", None)?,
        maximum: number(MAXIMUM, "The maximum", None)?,
        major: number(MAJOR, "The major unit", Some(0.))?,
        minor: number(MINOR, "The minor unit", Some(0.))?,
        log_base,
        reversed: state.flag(REVERSED) == Some(true),
        unit: state.choice(UNIT).filter(|unit| values && !unit.is_empty()).map(str::to_owned),
        major_marks: mark(MAJOR_MARKS),
        minor_marks: mark(MINOR_MARKS),
        labels: PLACES.iter().find(|(_, value, _)| state.choice(LABELS) == Some(*value)).map(|(place, ..)| *place).unwrap_or_default(),
        number_format: words(FORMAT),
        label_every,
        drawn: None,
    })
}

/// The axis whose part, title or gridlines are chosen in the chart, or its first that counts.
fn first(session: Session, axes: &[ChartAxisName]) -> Option<u32> {
    let own = match untrack(|| crate::charts::chosen_part(session)) {
        Some(ChartPart::Axis(id) | ChartPart::AxisTitle(id) | ChartPart::Gridlines { axis: id, .. }) => Some(id),
        _ => None,
    };
    own.filter(|id| axes.iter().any(|axis| axis.id == *id))
        .or_else(|| axes.iter().find(|axis| axis.format.as_ref().is_some_and(|format| format.values)).or(axes.first()).map(|axis| axis.id))
}

pub(super) const FAMILY: Family = Family {
    target: |session| {
        if !facts(session)?.axes.iter().any(|axis| axis.format.is_some()) {
            return Err("This chart shows no axes.".into());
        }
        crate::dialog::Target::sheet(session)
    },
    poll: |session, _, state| {
        let Some(chart) = leptos::prelude::GetUntracked::get_untracked(&session.local::<crate::charts::ActiveChart>().0) else { return Live::Loading };
        state.set_text(NAME, chart.name.clone());
        let axes: Vec<ChartAxisName> = chart.facts.axes.iter().filter(|axis| axis.format.is_some()).cloned().collect();
        state.set_choices(AXIS, axes.iter().map(|axis| Choice::new(axis.id.to_string(), axis.name.clone())).collect());
        state.set_text(HELD, serde_json::to_string(&axes).unwrap_or_default());
        if let Some(id) = first(session, &axes) {
            state.set_choice(AXIS, id.to_string());
        }
        show(state);
        Live::Ready(())
    },
    // Another axis can be chosen until something is changed of this one.
    enabled: |state, field| match field {
        AXIS => !SETTINGS.iter().any(|field| state.changed(field)),
        BASE => state.flag(LOGARITHMIC) == Some(true),
        _ => true,
    },
    shown: |state, field| match field {
        NAME | HELD => false,
        NOW | MINIMUM | MAXIMUM | MAJOR | MINOR | UNIT | LOGARITHMIC | BASE => counts(state),
        EVERY => !counts(state),
        _ => true,
    },
    changed: |state, field| if field == AXIS {
        show(state);
    },
    commit: |state, target| {
        let axis = chosen(state).ok_or("Choose an axis.")?;
        Ok(edit(state, target, "Format Axis", ChartEdit::AxisFormat { axis: axis.id, format: Box::new(read(state)?) }))
    },
    ..family("format-axis", "classic.format-axis", "Format Axis", |_| one_tab("format-axis", "Format Axis", vec![
        Field::new(AXIS, "&Axis:", Kind::DropDown(Vec::new())),
        Field::new(NOW, "", Kind::Note),
        Field::new(MINIMUM, "Mi&nimum:", Kind::Edit { max_length: 24 }),
        Field::new(MAXIMUM, "Ma&ximum:", Kind::Edit { max_length: 24 }),
        Field::new(MAJOR, "Ma&jor unit:", Kind::Edit { max_length: 24 }),
        Field::new(MINOR, "M&inor unit:", Kind::Edit { max_length: 24 }),
        Field::new(UNIT, "Display &units:", Kind::DropDown(UNITS.iter().map(|(value, label)| Choice::new(*value, *label)).collect())),
        Field::new(LOGARITHMIC, "&Logarithmic scale", Kind::Check),
        Field::new(BASE, "&Base:", Kind::Edit { max_length: 8 }),
        Field::new(REVERSED, "In &reverse order", Kind::Check),
        Field::new(MAJOR_MARKS, "Major &tick marks:", Kind::DropDown(MARKS.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())),
        Field::new(MINOR_MARKS, "Minor tic&k marks:", Kind::DropDown(MARKS.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())),
        Field::new(LABELS, "Label &position:", Kind::DropDown(PLACES.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())),
        Field::new(EVERY, "Interval between &labels:", Kind::Edit { max_length: 5 }),
        Field::new(FORMAT, "Number &format (empty as in the cells):", Kind::Combo(FORMATS.iter().map(|format| Choice::new(*format, *format)).collect())),
        Field::new(HELD, "", Kind::Edit { max_length: 0 }),
    ]))
};
