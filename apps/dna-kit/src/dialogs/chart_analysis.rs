//! Format Trendline and Format Error Bars: the settings of those a chart has.

use super::chart_design::{BACKWARD, FORWARD, INTERCEPT, NAME, ORDER, PERIOD, TREND_KIND, TRENDLINES, edit, facts, family, one_tab, trend, trend_enabled};
use crate::dialog::{Choice, Family, Field, FieldId, Kind, Picks, State, Target};
use crate::{Live, Session};
use calc_skin::{ChartEdit, ChartErrorBarsFormat, ChartFacts, ChartPart, ChartTrendlineFormat, ErrorBarAmount, ErrorBarSides, TrendlineKind};
use leptos::prelude::{GetUntracked, untrack};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;

const LINE: FieldId = "format-trendline.line";
const CALLED: FieldId = "format-trendline.name";
const EQUATION: FieldId = "format-trendline.equation";
const SQUARED: FieldId = "format-trendline.r-squared";
const BARS: FieldId = "format-error-bars.of";
const SIDES: FieldId = "format-error-bars.direction";
const CAPS: FieldId = "format-error-bars.caps";
const AMOUNT: FieldId = "format-error-bars.amount";
const VALUE: FieldId = "format-error-bars.value";
const PLUS: FieldId = "format-error-bars.plus";
const MINUS: FieldId = "format-error-bars.minus";
/// Never shown: what the chart has.
const HELD: FieldId = "format-analysis.held";

const LINED: [FieldId; 9] = [TREND_KIND, ORDER, PERIOD, CALLED, FORWARD, BACKWARD, INTERCEPT, EQUATION, SQUARED];
const BARRED: [FieldId; 6] = [SIDES, CAPS, AMOUNT, VALUE, PLUS, MINUS];
const HOW_LONG: &str = "Error amount";

#[derive(Clone, Serialize, Deserialize)]
struct Line {
    series: u32,
    place: u32,
    of: String,
    format: ChartTrendlineFormat,
}

#[derive(Clone, Serialize, Deserialize)]
struct Bars {
    series: u32,
    horizontal: bool,
    of: String,
    format: ChartErrorBarsFormat,
}

fn lines(facts: &ChartFacts) -> Vec<Line> {
    facts.series.iter().enumerate().flat_map(|(series, one)| one.trendline_formats.iter().enumerate().map(move |(place, format)| {
        Line { series: series as u32, place: place as u32, of: one.name.clone(), format: format.clone() }
    })).collect()
}

fn bars(facts: &ChartFacts) -> Vec<Bars> {
    facts.series.iter().enumerate().flat_map(|(series, one)| [(true, &one.horizontal_error_bars), (false, &one.error_bars)].into_iter()
        .filter_map(move |(horizontal, format)| Some(Bars { series: series as u32, horizontal, of: one.name.clone(), format: *format.clone()? }))).collect()
}

/// Which of the held rows is chosen.
fn chosen<Row: DeserializeOwned>(state: &State, field: FieldId) -> Option<Row> {
    let at: usize = state.choice(field)?.parse().ok()?;
    let rows: Vec<Row> = serde_json::from_str(state.text(HELD)).ok()?;
    rows.into_iter().nth(at)
}

/// Lists the rows, with `first` chosen.
fn list<Row: Serialize>(state: &mut State, field: FieldId, rows: &[Row], label: impl Fn(&Row) -> String, first: Option<usize>) {
    state.set_text(HELD, serde_json::to_string(rows).unwrap_or_default());
    state.set_choices(field, rows.iter().enumerate().map(|(at, row)| Choice::new(at.to_string(), label(row).replace('&', "&&"))).collect());
    state.set_choice(field, first.unwrap_or(0).to_string());
}

fn kind_of(kind: TrendlineKind) -> (&'static str, &'static str) {
    let same = |own: &TrendlineKind| std::mem::discriminant(own) == std::mem::discriminant(&kind);
    TRENDLINES.iter().find(|(.., own)| same(own)).map_or(("linear", "Linear"), |(value, label, _)| (*value, *label))
}

fn show_line(state: &mut State) {
    let Some(Line { format, .. }) = chosen::<Line>(state, LINE) else { return };
    state.set_choice(TREND_KIND, kind_of(format.kind).0);
    let (order, period) = match format.kind {
        TrendlineKind::Polynomial(order) => (order, 2),
        TrendlineKind::MovingAverage(period) => (2, period),
        _ => (2, 2),
    };
    state.set_text(ORDER, order.to_string());
    state.set_text(PERIOD, period.to_string());
    state.set_text(CALLED, format.name.unwrap_or_default());
    state.set_text(FORWARD, format.forward.unwrap_or_else(|| "0".into()));
    state.set_text(BACKWARD, format.backward.unwrap_or_else(|| "0".into()));
    state.set_text(INTERCEPT, format.intercept.unwrap_or_default());
    state.set_flag(EQUATION, format.equation);
    state.set_flag(SQUARED, format.r_squared);
    state.settle();
}

pub(super) const TRENDLINE_FAMILY: Family = Family {
    target: |session| {
        if lines(&facts(session)?).is_empty() {
            return Err("This chart has no trendline.".into());
        }
        Target::sheet(session)
    },
    poll: |session, _, state| {
        let Some(chart) = session.local::<crate::charts::ActiveChart>().0.get_untracked() else { return Live::Loading };
        state.set_text(NAME, chart.name.clone());
        let rows = lines(&chart.facts);
        let own = match untrack(|| crate::charts::chosen_part(session)) {
            Some(ChartPart::Trendline { series, line }) => rows.iter().position(|row| (row.series, row.place) == (series, line)),
            _ => None,
        };
        list(state, LINE, &rows, |row| row.format.name.clone().unwrap_or_else(|| format!("{} ({})", kind_of(row.format.kind).1, row.of)), own);
        show_line(state);
        Live::Ready(())
    },
    enabled: |state, field| match field {
        LINE => !LINED.iter().any(|field| state.changed(field)),
        EQUATION | SQUARED => state.choice(TREND_KIND) != Some("moving-average"),
        _ => trend_enabled(state, field),
    },
    shown: |_, field| !matches!(field, NAME | HELD),
    changed: |state, field| if field == LINE {
        show_line(state);
    },
    commit: |state, target| {
        let Line { series, place, .. } = chosen(state, LINE).ok_or("Choose a trendline.")?;
        let (kind, [forward, backward, intercept]) = trend(state)?;
        let on = |field| state.flag(field) == Some(true) && !matches!(kind, TrendlineKind::MovingAverage(_));
        let name = Some(state.text(CALLED).trim().to_owned()).filter(|name| !name.is_empty());
        let format = ChartTrendlineFormat { kind, forward, backward, intercept, equation: on(EQUATION), r_squared: on(SQUARED), name };
        Ok(edit(state, target, "Format Trendline", ChartEdit::TrendlineFormat { series, line: place, format: Box::new(format) }))
    },
    ..family("format-trendline", "classic.format-trendline", "Format Trendline", |_| one_tab("format-trendline", "Format Trendline", vec![
        Field::new(LINE, "Trend&line:", Kind::DropDown(Vec::new())),
        Field::new(TREND_KIND, "&Type:", Kind::DropDown(TRENDLINES.iter().map(|(value, label, _)| Choice::new(*value, *label)).collect())),
        Field::new(ORDER, "&Order:", Kind::Edit { max_length: 1 }),
        Field::new(PERIOD, "&Period:", Kind::Edit { max_length: 3 }),
        Field::new(CALLED, "&Name (empty for the automatic one):", Kind::Edit { max_length: 255 }),
        Field::new(FORWARD, "Forecast &forward:", Kind::Edit { max_length: 15 }),
        Field::new(BACKWARD, "Forecast &backward:", Kind::Edit { max_length: 15 }),
        Field::new(INTERCEPT, "Set &intercept:", Kind::Edit { max_length: 24 }),
        Field::new(EQUATION, "Display &equation on chart", Kind::Check),
        Field::new(SQUARED, "Display &R-squared value on chart", Kind::Check),
        Field::new(HELD, "", Kind::Edit { max_length: 0 }),
    ]))
};

const DIRECTIONS: [(ErrorBarSides, &str, &str); 3] =
    [(ErrorBarSides::Both, "both", "Both"), (ErrorBarSides::Minus, "minus", "Minus"), (ErrorBarSides::Plus, "plus", "Plus")];

const AMOUNTS: [(&str, &str); 5] = [
    ("fixed", "Fixed value"), ("percentage", "Percentage"), ("standard-deviation", "Standard deviation(s)"), ("standard-error", "Standard error"), ("custom", "Custom"),
];

fn show_bars(state: &mut State) {
    let Some(Bars { format, .. }) = chosen::<Bars>(state, BARS) else { return };
    state.set_choice(SIDES, DIRECTIONS.iter().find(|(own, ..)| *own == format.sides).map_or("both", |(_, value, _)| *value));
    state.set_flag(CAPS, format.caps);
    let (kind, value, amounts) = match format.amount {
        ErrorBarAmount::Fixed(value) => ("fixed", value, None),
        ErrorBarAmount::Percentage(value) => ("percentage", value, None),
        ErrorBarAmount::StandardDeviation(value) => ("standard-deviation", value, None),
        ErrorBarAmount::StandardError => ("standard-error", String::new(), None),
        ErrorBarAmount::Custom { plus, minus } => ("custom", String::new(), Some([plus, minus])),
    };
    state.set_choice(AMOUNT, kind);
    state.set_text(VALUE, value);
    let reference = |text: String| if text.is_empty() { text } else { format!("={text}") };
    let [plus, minus] = amounts.unwrap_or_default().map(reference);
    state.set_text(PLUS, plus);
    state.set_text(MINUS, minus);
    state.settle();
}

fn read_bars(state: &State) -> Result<ChartErrorBarsFormat, String> {
    let value = || match state.text(VALUE).trim().trim_end_matches('%').trim().parse::<f64>() {
        Ok(value) if value.is_finite() && value >= 0. => Ok(value.to_string()),
        _ => Err("The amount must be a number that is not negative.".to_owned()),
    };
    let amounts = |field| state.text(field).trim().trim_start_matches('=').trim().to_owned();
    let sides = DIRECTIONS.iter().find(|(_, value, _)| state.choice(SIDES) == Some(*value)).map(|(own, ..)| *own).ok_or("Choose a direction.")?;
    let amount = match state.choice(AMOUNT) {
        Some("fixed") => ErrorBarAmount::Fixed(value()?),
        Some("percentage") => ErrorBarAmount::Percentage(value()?),
        Some("standard-deviation") => ErrorBarAmount::StandardDeviation(value()?),
        Some("standard-error") => ErrorBarAmount::StandardError,
        Some("custom") => {
            let [plus, minus] = [(PLUS, ErrorBarSides::Minus), (MINUS, ErrorBarSides::Plus)].map(|(field, without)| {
                let text = amounts(field);
                if text.is_empty() && sides != without { Err("Give the amounts of the error bars.".to_owned()) } else { Ok(text) }
            });
            ErrorBarAmount::Custom { plus: plus?, minus: minus? }
        }
        _ => return Err("Choose how the amount is found.".into()),
    };
    Ok(ChartErrorBarsFormat { sides, caps: state.flag(CAPS) == Some(true), amount })
}

/// What an amount begins with when its kind is chosen.
fn usual(kind: &str) -> &'static str {
    match kind {
        "percentage" => "5",
        "standard-deviation" => "1",
        _ => "",
    }
}

pub(super) const ERROR_BARS_FAMILY: Family = Family {
    target: |session| {
        if bars(&facts(session)?).is_empty() {
            return Err("This chart has no error bars yet. Choose one of the kinds first.".into());
        }
        Target::sheet(session)
    },
    poll: |session, _, state| {
        let Some(chart) = session.local::<crate::charts::ActiveChart>().0.get_untracked() else { return Live::Loading };
        state.set_text(NAME, chart.name.clone());
        let rows = bars(&chart.facts);
        let own = match untrack(|| crate::charts::chosen_part(session)) {
            Some(ChartPart::ErrorBars(series)) => rows.iter().rposition(|row| row.series == series),
            _ => None,
        };
        let both = |row: &Bars| rows.iter().filter(|other| other.series == row.series).count() > 1 || row.horizontal;
        list(state, BARS, &rows, |row| match (both(row), row.horizontal) {
            (false, _) => row.of.clone(),
            (true, true) => format!("{}, horizontal", row.of),
            (true, false) => format!("{}, vertical", row.of),
        }, own);
        show_bars(state);
        Live::Ready(())
    },
    enabled: |state, field| match field {
        BARS => !BARRED.iter().any(|field| state.changed(field)),
        VALUE => !matches!(state.choice(AMOUNT), Some("standard-error" | "custom")),
        PLUS => state.choice(AMOUNT) == Some("custom") && state.choice(SIDES) != Some("minus"),
        MINUS => state.choice(AMOUNT) == Some("custom") && state.choice(SIDES) != Some("plus"),
        _ => true,
    },
    shown: |_, field| !matches!(field, NAME | HELD),
    changed: |state, field| match field {
        BARS => show_bars(state),
        AMOUNT => {
            let usual = usual(state.choice(AMOUNT).unwrap_or_default());
            if state.text(VALUE).is_empty() && !usual.is_empty() {
                state.set_text(VALUE, usual);
            }
        }
        _ => {}
    },
    commit: |state, target| {
        let Bars { series, horizontal, .. } = chosen(state, BARS).ok_or("Choose the error bars.")?;
        Ok(edit(state, target, "Format Error Bars", ChartEdit::ErrorBarsFormat { series, horizontal, format: Box::new(read_bars(state)?) }))
    },
    ..family("format-error-bars", "classic.format-error-bars", "Format Error Bars", |_| one_tab("format-error-bars", "Format Error Bars", vec![
        Field::new(BARS, "Error bars &of:", Kind::DropDown(Vec::new())),
        Field::new(SIDES, "&Direction:", Kind::DropDown(DIRECTIONS.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())),
        Field::new(CAPS, "With &caps at the ends", Kind::Check),
        Field::new(AMOUNT, "&Amount:", Kind::DropDown(AMOUNTS.iter().map(|(value, label)| Choice::new(*value, *label)).collect())).in_group(HOW_LONG),
        Field::new(VALUE, "&Value:", Kind::Edit { max_length: 24 }).in_group(HOW_LONG),
        Field::new(PLUS, "&Positive amounts:", Kind::Edit { max_length: 1024 }).picks(Picks::Reference).in_group(HOW_LONG),
        Field::new(MINUS, "&Negative amounts:", Kind::Edit { max_length: 1024 }).picks(Picks::Reference).in_group(HOW_LONG),
        Field::new(HELD, "", Kind::Edit { max_length: 0 }),
    ]))
};
