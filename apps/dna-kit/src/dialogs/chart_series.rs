//! Format Data Series and Format Data Labels: how a series of the selected chart is drawn, and what its labels say.

use super::chart_design::{NAME, edit, facts, family, one_tab};
use crate::dialog::{Choice, Family, Field, FieldId, Kind, State, Target};
use crate::{Live, Session};
use calc_skin::{ChartEdit, ChartFacts, ChartLabelsFormat, ChartMarkerFormat, ChartPart, ChartSeriesFormat, LabelPlace};
use leptos::prelude::{GetUntracked, untrack};
use serde::{Deserialize, Serialize};

const SERIES: FieldId = "format-series.series";
const GAP: FieldId = "format-series.gap";
const OVERLAP: FieldId = "format-series.overlap";
const HOLE: FieldId = "format-series.hole";
const ANGLE: FieldId = "format-series.angle";
const APART: FieldId = "format-series.apart";
const SMOOTH: FieldId = "format-series.smooth";
const SHAPE: FieldId = "format-series.shape";
const SIZE: FieldId = "format-series.size";
const LABELED: FieldId = "format-labels.series";
const VALUE: FieldId = "format-labels.value";
const CATEGORY: FieldId = "format-labels.category";
const NAMES: FieldId = "format-labels.name";
const PERCENT: FieldId = "format-labels.percent";
const SEPARATOR: FieldId = "format-labels.separator";
const PLACE: FieldId = "format-labels.place";
const FORMAT: FieldId = "format-labels.format";
/// Never shown: the series of the chart as it is.
const HELD: FieldId = "format-series.held";

const DRAWN: [FieldId; 8] = [GAP, OVERLAP, HOLE, ANGLE, APART, SMOOTH, SHAPE, SIZE];
const SAID: [FieldId; 7] = [VALUE, CATEGORY, NAMES, PERCENT, SEPARATOR, PLACE, FORMAT];
const ALL: &str = "all";

const SHAPES: [(&str, &str); 11] = [
    ("automatic", "Automatic"),
    ("none", "None"),
    ("square", "Square"),
    ("diamond", "Diamond"),
    ("triangle", "Triangle"),
    ("x", "X"),
    ("star", "Star"),
    ("dot", "Short Bar"),
    ("dash", "Long Bar"),
    ("circle", "Circle"),
    ("plus", "Plus"),
];

const SEPARATORS: [(&str, &str); 5] = [(", ", ", (comma)"), ("; ", "; (semicolon)"), (". ", ". (period)"), ("\n", "(New Line)"), (" ", "(space)")];

const PLACES: [(LabelPlace, &str, &str); 10] = [
    (LabelPlace::Automatic, "automatic", "Automatic"),
    (LabelPlace::Center, "center", "Center"),
    (LabelPlace::InsideEnd, "inside-end", "Inside End"),
    (LabelPlace::InsideBase, "inside-base", "Inside Base"),
    (LabelPlace::OutsideEnd, "outside-end", "Outside End"),
    (LabelPlace::BestFit, "best-fit", "Best Fit"),
    (LabelPlace::Left, "left", "Left"),
    (LabelPlace::Right, "right", "Right"),
    (LabelPlace::Above, "above", "Above"),
    (LabelPlace::Below, "below", "Below"),
];

const FORMATS: [&str; 7] = ["General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%"];

#[derive(Clone, Default, Serialize, Deserialize)]
struct Row {
    name: String,
    format: Option<Box<ChartSeriesFormat>>,
    labels: Option<Box<ChartLabelsFormat>>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Held {
    rows: Vec<Row>,
    /// Where labels can stand, and whether they can say a share of the whole.
    places: Vec<LabelPlace>,
    shares: bool,
}

impl Held {
    fn of(facts: &ChartFacts) -> Self {
        let rows = facts.series.iter().map(|series| Row { name: series.name.clone(), format: series.format.clone(), labels: series.labels.clone() }).collect();
        let shares = facts.series.iter().any(|series| series.format.as_ref().is_some_and(|format| format.apart.is_some()));
        Self { rows, places: facts.label_places.clone(), shares }
    }

    fn read(state: &State) -> Self {
        serde_json::from_str(state.text(HELD)).unwrap_or_default()
    }

    fn choices(&self, wanted: impl Fn(&Row) -> bool) -> Vec<Choice> {
        self.rows.iter().enumerate().filter(|(_, row)| wanted(row))
            .map(|(at, row)| Choice::new(at.to_string(), if row.name.is_empty() { format!("Series{}", at + 1) } else { row.name.replace('&', "&&") })).collect()
    }
}

fn format_of(state: &State) -> Option<ChartSeriesFormat> {
    let at: usize = state.choice(SERIES)?.parse().ok()?;
    Some(*Held::read(state).rows.get(at)?.format.clone()?)
}

fn show_series(state: &mut State) {
    let Some(format) = format_of(state) else { return };
    let text = |value: Option<i64>| value.map(|value| value.to_string()).unwrap_or_default();
    for (field, value) in [
        (GAP, format.gap.map(i64::from)), (OVERLAP, format.overlap.map(i64::from)), (HOLE, format.hole.map(i64::from)),
        (ANGLE, format.first_slice.map(i64::from)), (APART, format.apart.map(i64::from)),
        (SIZE, format.marker.as_ref().and_then(|marker| marker.size).map(i64::from)),
    ] {
        state.set_text(field, text(value));
    }
    state.set_flag(SMOOTH, format.smooth == Some(true));
    if let Some(marker) = format.marker {
        state.set_choice(SHAPE, marker.shape);
    }
    state.settle();
}

fn read_series(state: &State) -> Result<ChartSeriesFormat, String> {
    let held = format_of(state).ok_or("Choose a series.")?;
    let number = |field, held: bool, what: &str, least: i64, most: i64| -> Result<Option<i64>, String> {
        if !held {
            return Ok(None);
        }
        state.text(field).trim().trim_end_matches('%').trim().parse::<i64>().ok().filter(|value| (least..=most).contains(value)).map(Some)
            .ok_or_else(|| format!("{what} must be a whole number between {least} and {most}."))
    };
    let marker = match &held.marker {
        None => None,
        Some(_) => Some(ChartMarkerFormat {
            shape: state.choice(SHAPE).unwrap_or("automatic").to_owned(),
            size: number(SIZE, !state.text(SIZE).trim().is_empty(), "The size of the markers", 2, 72)?.map(|size| size as u32),
        }),
    };
    Ok(ChartSeriesFormat {
        gap: number(GAP, held.gap.is_some(), "The gap", 0, 500)?.map(|value| value as u32),
        overlap: number(OVERLAP, held.overlap.is_some(), "The overlap", -100, 100)?.map(|value| value as i32),
        hole: number(HOLE, held.hole.is_some(), "The size of the hole", 10, 90)?.map(|value| value as u32),
        first_slice: number(ANGLE, held.first_slice.is_some(), "The angle of the first slice", 0, 360)?.map(|value| value as u32),
        apart: number(APART, held.apart.is_some(), "The distance of the slices", 0, 400)?.map(|value| value as u32),
        smooth: held.smooth.map(|_| state.flag(SMOOTH) == Some(true)),
        marker,
    })
}

fn show_labels(state: &mut State) {
    let held = Held::read(state);
    let own = state.choice(LABELED).and_then(|at| at.parse::<usize>().ok());
    let labels = match own {
        Some(at) => held.rows.get(at).and_then(|row| row.labels.clone()),
        None => held.rows.iter().find_map(|row| row.labels.clone()),
    };
    let Some(labels) = labels else { return };
    for (field, on) in [(VALUE, labels.value), (CATEGORY, labels.category), (NAMES, labels.series), (PERCENT, labels.percent)] {
        state.set_flag(field, on);
    }
    let separator = labels.separator.unwrap_or_else(|| ", ".into());
    let mut separators: Vec<Choice> = SEPARATORS.iter().map(|(value, label)| Choice::new(*value, *label)).collect();
    if !SEPARATORS.iter().any(|(value, _)| *value == separator) {
        separators.push(Choice::new(separator.clone(), separator.clone()));
    }
    state.set_choices(SEPARATOR, separators);
    state.set_choice(SEPARATOR, separator);
    let own = labels.place;
    state.set_choices(PLACE, PLACES.iter().filter(|(place, ..)| *place == LabelPlace::Automatic || *place == own || held.places.contains(place))
        .map(|(_, value, label)| Choice::new(*value, *label)).collect());
    let (_, value, _) = PLACES.iter().find(|(place, ..)| *place == own).unwrap_or(&PLACES[0]);
    state.set_choice(PLACE, *value);
    state.set_text(FORMAT, labels.number_format.unwrap_or_default());
    state.settle();
}

fn read_labels(state: &State) -> Result<ChartLabelsFormat, String> {
    let on = |field| state.flag(field) == Some(true);
    let labels = ChartLabelsFormat {
        value: on(VALUE),
        category: on(CATEGORY),
        series: on(NAMES),
        percent: on(PERCENT) && Held::read(state).shares,
        separator: state.choice(SEPARATOR).map(str::to_owned).filter(|separator| separator != ", "),
        place: PLACES.iter().find(|(_, value, _)| state.choice(PLACE) == Some(*value)).map(|(place, ..)| *place).unwrap_or(LabelPlace::Automatic),
        number_format: Some(state.text(FORMAT).trim().to_owned()).filter(|format| !format.is_empty()),
    };
    if !(labels.value || labels.category || labels.series || labels.percent) {
        return Err("Choose what the labels say.".into());
    }
    Ok(labels)
}

fn begin(session: Session, state: &mut State) -> Option<Held> {
    let chart = session.local::<crate::charts::ActiveChart>().0.get_untracked()?;
    state.set_text(NAME, chart.name.clone());
    let held = Held::of(&chart.facts);
    state.set_text(HELD, serde_json::to_string(&held).unwrap_or_default());
    Some(held)
}

/// The series that is chosen in the chart, with its point, its labels or itself.
fn chosen(session: Session) -> Option<usize> {
    match untrack(|| crate::charts::chosen_part(session))? {
        ChartPart::Series(series) | ChartPart::Point { series, .. } | ChartPart::Labels(series) | ChartPart::Label { series, .. } | ChartPart::ErrorBars(series)
        | ChartPart::Trendline { series, .. } => Some(series as usize),
        _ => None,
    }
}

pub(super) const SERIES_FAMILY: Family = Family {
    target: |session| {
        if !facts(session)?.series.iter().any(|series| series.format.is_some()) {
            return Err("The series of this chart have no settings here.".into());
        }
        Target::sheet(session)
    },
    poll: |session, _, state| {
        let Some(held) = begin(session, state) else { return Live::Loading };
        let choices = held.choices(|row| row.format.is_some());
        let own = chosen(session).map(|at| at.to_string()).filter(|at| choices.iter().any(|choice| choice.value == *at));
        let first = own.or_else(|| choices.first().map(|choice| choice.value.to_string()));
        state.set_choices(SERIES, choices);
        if let Some(first) = first {
            state.set_choice(SERIES, first);
        }
        show_series(state);
        Live::Ready(())
    },
    enabled: |state, field| match field {
        SERIES => !DRAWN.iter().any(|field| state.changed(field)),
        SIZE => state.choice(SHAPE) != Some("none"),
        _ => true,
    },
    shown: |state, field| {
        let format = format_of(state).unwrap_or_default();
        match field {
            NAME | HELD => false,
            GAP => format.gap.is_some(),
            OVERLAP => format.overlap.is_some(),
            HOLE => format.hole.is_some(),
            ANGLE => format.first_slice.is_some(),
            APART => format.apart.is_some(),
            SMOOTH => format.smooth.is_some(),
            SHAPE | SIZE => format.marker.is_some(),
            _ => true,
        }
    },
    changed: |state, field| if field == SERIES {
        show_series(state);
    },
    commit: |state, target| {
        let series = state.choice(SERIES).and_then(|at| at.parse().ok()).ok_or("Choose a series.")?;
        Ok(edit(state, target, "Format Data Series", ChartEdit::SeriesFormat { series, format: Box::new(read_series(state)?) }))
    },
    ..family("format-series", "classic.format-series", "Format Data Series", |_| one_tab("format-series", "Format Data Series", vec![
        Field::new(SERIES, "&Series:", Kind::DropDown(Vec::new())),
        Field::new(GAP, "&Gap between the groups, in percent:", Kind::Edit { max_length: 5 }),
        Field::new(OVERLAP, "&Overlap within a group, in percent:", Kind::Edit { max_length: 5 }),
        Field::new(ANGLE, "&Angle of the first slice, in degrees:", Kind::Edit { max_length: 4 }),
        Field::new(HOLE, "Size of the &hole, in percent:", Kind::Edit { max_length: 4 }),
        Field::new(APART, "&Distance of the slices, in percent:", Kind::Edit { max_length: 5 }),
        Field::new(SMOOTH, "S&moothed line", Kind::Check),
        Field::new(SHAPE, "Ma&rkers:", Kind::DropDown(SHAPES.iter().map(|(value, label)| Choice::new(*value, *label)).collect())),
        Field::new(SIZE, "Si&ze of the markers, in points:", Kind::Edit { max_length: 3 }),
        Field::new(HELD, "", Kind::Edit { max_length: 0 }),
    ]))
};

pub(super) const LABELS_FAMILY: Family = Family {
    target: |session| {
        if !facts(session)?.series.iter().any(|series| series.labels.is_some()) {
            return Err("This chart shows no data labels.".into());
        }
        Target::sheet(session)
    },
    poll: |session, _, state| {
        let Some(held) = begin(session, state) else { return Live::Loading };
        let mut choices = held.choices(|row| row.labels.is_some());
        let own = match untrack(|| crate::charts::chosen_part(session)) {
            Some(ChartPart::Labels(series) | ChartPart::Label { series, .. }) => Some(series.to_string()).filter(|at| choices.iter().any(|choice| choice.value == *at)),
            _ => None,
        };
        choices.insert(0, Choice::new(ALL, "All series"));
        state.set_choices(LABELED, choices);
        state.set_choice(LABELED, own.unwrap_or_else(|| ALL.into()));
        show_labels(state);
        Live::Ready(())
    },
    enabled: |state, field| field != LABELED || !SAID.iter().any(|field| state.changed(field)),
    shown: |state, field| match field {
        NAME | HELD => false,
        PERCENT => Held::read(state).shares,
        PLACE => !Held::read(state).places.is_empty(),
        _ => true,
    },
    changed: |state, field| if field == LABELED {
        show_labels(state);
    },
    commit: |state, target| {
        let series = state.choice(LABELED).and_then(|at| at.parse().ok());
        Ok(edit(state, target, "Format Data Labels", ChartEdit::LabelsFormat { series, format: Box::new(read_labels(state)?) }))
    },
    ..family("format-labels", "classic.format-labels", "Format Data Labels", |_| one_tab("format-labels", "Format Data Labels", vec![
        Field::new(LABELED, "&Labels of:", Kind::DropDown(Vec::new())),
        Field::new(NAMES, "&Series name", Kind::Check).in_group("The labels say"),
        Field::new(CATEGORY, "&Category name", Kind::Check).in_group("The labels say"),
        Field::new(VALUE, "&Value", Kind::Check).in_group("The labels say"),
        Field::new(PERCENT, "&Percentage", Kind::Check).in_group("The labels say"),
        Field::new(SEPARATOR, "S&eparator:", Kind::DropDown(SEPARATORS.iter().map(|(value, label)| Choice::new(*value, *label)).collect())),
        Field::new(PLACE, "P&osition:", Kind::DropDown(PLACES.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())),
        Field::new(FORMAT, "&Number format (empty as in the cells):", Kind::Combo(FORMATS.iter().map(|format| Choice::new(*format, *format)).collect())),
        Field::new(HELD, "", Kind::Edit { max_length: 0 }),
    ]))
};
