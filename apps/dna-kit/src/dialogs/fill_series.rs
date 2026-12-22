//! Classic's Fill Series dialog submits one authored change for the selected cells.

use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value};
use crate::{Live, Session};
use calc_skin::grid::Area;
use calc_skin::{FillSeriesKind, FillSeriesOptions, ModelChange, SeriesDateUnit};

pub const OPEN: &str = "classic.fill-series";
const AXIS: FieldId = "series.axis";
const TYPE: FieldId = "series.type";
const DATE_UNIT: FieldId = "series.date-unit";
const TREND: FieldId = "series.trend";
const STEP: FieldId = "series.step";
const STOP: FieldId = "series.stop";
/// The user's own lists as JSON, for AutoFill. The dialog does not show them.
const LISTS: FieldId = "series.lists";

pub static FAMILY: Family = Family {
    id: "fill-series",
    command: OPEN,
    label: "Series",
    chords: &[],
    when: "mode:ready && writable",
    target,
    spec,
    begin: Family::no_read,
    poll: defaults,
    end: Family::no_end,
    enabled,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: Family::no_custom,
    commit,
    done: Family::no_done,
    modal: true,
};

fn target(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("Select one rectangular range for the series.".into());
    }
    Ok(target)
}

/// Open the same dialog over the seed and destination of a Fill Handle drag.
pub fn open_for_fill_handle(session: Session, expanded: Area, down: bool) -> Result<(), String> {
    dialog::open_with_target(session, &FAMILY, || {
        let mut target = target(session)?;
        let selection = target.areas[0].area().ok_or("Select a valid worksheet range.")?;
        let area = expanded.area().ok_or("Choose a valid area to fill.")?;
        if area.intersection(selection) != Some(selection) {
            return Err("The fill area must include the selected seed cells.".into());
        }
        target.areas[0] = expanded;
        Ok(target)
    })?;
    let axis = if down { "columns" } else { "rows" };
    dialog::change(session, AXIS, Value::Choice(Some(axis.into())));
    Ok(())
}

fn spec(_: &Target) -> Spec {
    Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "OK",
        tabs: vec![Tab {
            id: "series",
            label: "Series",
            fields: vec![
                Field::new(
                    AXIS,
                    "Series in",
                    Kind::Options(vec![
                        Choice::new("rows", "&Rows"),
                        Choice::new("columns", "&Columns"),
                    ]),
                ),
                Field::new(
                    TYPE,
                    "Type",
                    Kind::Options(vec![
                        Choice::new("linear", "&Linear"),
                        Choice::new("growth", "&Growth"),
                        Choice::new("date", "&Date"),
                        Choice::new("auto", "&AutoFill"),
                    ]),
                ),
                Field::new(
                    DATE_UNIT,
                    "Date unit",
                    Kind::Options(vec![
                        Choice::new("day", "Da&y"),
                        Choice::new("weekday", "&Weekday"),
                        Choice::new("month", "&Month"),
                        Choice::new("year", "Y&ear"),
                    ]),
                ),
                Field::new(TREND, "&Trend", Kind::Check),
                Field::new(STEP, "&Step value", Kind::Edit { max_length: 64 }),
                Field::new(STOP, "Sto&p value", Kind::Edit { max_length: 64 }),
            ],
        }],
    }
}

fn defaults(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Area(first, last) = target.areas[0];
    let axis = if last.2 - first.2 > last.3 - first.3 {
        "columns"
    } else {
        "rows"
    };
    state.set_choice(AXIS, axis);
    state.set_choice(TYPE, "linear");
    state.set_choice(DATE_UNIT, "day");
    state.set_text(STEP, "1");
    state.set_text(LISTS, serde_json::to_string(&crate::fill_lists::own(session)).unwrap_or_default());
    Live::Ready(())
}

fn enabled(state: &State, field: FieldId) -> bool {
    let kind = state.choice(TYPE);
    let supports_trend = matches!(kind, Some("linear" | "growth"));
    match field {
        DATE_UNIT => kind == Some("date"),
        TREND => supports_trend,
        STEP => kind != Some("auto") && !(supports_trend && state.flag(TREND) == Some(true)),
        STOP => kind != Some("auto"),
        _ => true,
    }
}

fn finite(text: &str, message: &'static str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| message.into())
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let date_unit = match state.choice(DATE_UNIT) {
        Some("weekday") => SeriesDateUnit::Weekday,
        Some("month") => SeriesDateUnit::Month,
        Some("year") => SeriesDateUnit::Year,
        _ => SeriesDateUnit::Day,
    };
    let kind = match state.choice(TYPE) {
        Some("linear") => FillSeriesKind::Linear,
        Some("growth") => FillSeriesKind::Growth,
        Some("date") => FillSeriesKind::Date(date_unit),
        Some("auto") => FillSeriesKind::AutoFill,
        _ => return Err("Choose a series type.".into()),
    };
    let step = if enabled(state, STEP) {
        finite(state.text(STEP).trim(), "Enter a numeric step value.")?
    } else {
        1.0
    };
    let stop = state.text(STOP).trim();
    let stop = if enabled(state, STOP) && !stop.is_empty() {
        Some(finite(stop, "Enter a numeric stop value.")?)
    } else {
        None
    };
    let options = FillSeriesOptions {
        in_columns: state.choice(AXIS) == Some("columns"),
        kind,
        step,
        stop,
        trend: enabled(state, TREND) && state.flag(TREND) == Some(true),
    };
    Ok(Commit::Edit(target.batch(
        "Fill Series",
        ModelChange::FillSeries {
            selected: target.areas[0],
            options,
            lists: if kind == FillSeriesKind::AutoFill { serde_json::from_str(state.text(LISTS)).unwrap_or_default() } else { Vec::new() },
        },
    )))
}
