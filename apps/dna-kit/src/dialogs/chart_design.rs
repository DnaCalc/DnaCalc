//! The dialogs of the Chart Design tab: Change Chart Type, the titles, Move Chart and Add Trendline. Select Data Source is in [`super::chart_data`].

use crate::charts::{ActiveChart, AskedTrendline};
use crate::commands::{ChartState, StateBinding};
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, ViewCommand};
use calc_skin::{ChartChoice, ChartDestination, ChartEdit, ChartFacts, ModelChange, SeriesKind, SeriesLook, Trendline, TrendlineKind};
use leptos::prelude::{GetUntracked, Set};

/// The chart the dialog opened on. The dialog does not show it.
pub(super) const NAME: FieldId = "chart.name";
const KIND: FieldId = "chart.kind";
const SERIES: FieldId = "chart.series";
const SERIES_KIND: FieldId = "chart.series-kind";
const SECONDARY: FieldId = "chart.secondary";
/// Never shown: the series and how each is drawn.
const LOOKS: FieldId = "chart.looks";
const RANGE: FieldId = "chart.range";
const TITLE: FieldId = "chart.title";
const HORIZONTAL: FieldId = "chart.horizontal-title";
const VERTICAL: FieldId = "chart.vertical-title";
const PLACE: FieldId = "move-chart.place";
const NEW_SHEET: FieldId = "move-chart.new-sheet";
const WORKSHEET: FieldId = "move-chart.worksheet";
const TREND_SERIES: FieldId = "chart-trendline.series";
pub(super) const TREND_KIND: FieldId = "chart-trendline.kind";
pub(super) const ORDER: FieldId = "chart-trendline.order";
pub(super) const PERIOD: FieldId = "chart-trendline.period";
pub(super) const FORWARD: FieldId = "chart-trendline.forward";
pub(super) const BACKWARD: FieldId = "chart-trendline.backward";
pub(super) const INTERCEPT: FieldId = "chart-trendline.intercept";

/// The kinds a chart can change to, by the names that Insert > Charts gives them.
pub const KINDS: [(ChartChoice, &str); 28] = [
    (ChartChoice::Column, "Clustered Column"),
    (ChartChoice::ColumnStacked, "Stacked Column"),
    (ChartChoice::ColumnPercent, "100% Stacked Column"),
    (ChartChoice::Line, "Line"),
    (ChartChoice::LineStacked, "Stacked Line"),
    (ChartChoice::LinePercent, "100% Stacked Line"),
    (ChartChoice::Pie, "Pie"),
    (ChartChoice::Doughnut, "Doughnut"),
    (ChartChoice::Bar, "Clustered Bar"),
    (ChartChoice::BarStacked, "Stacked Bar"),
    (ChartChoice::BarPercent, "100% Stacked Bar"),
    (ChartChoice::Area, "Area"),
    (ChartChoice::AreaStacked, "Stacked Area"),
    (ChartChoice::AreaPercent, "100% Stacked Area"),
    (ChartChoice::Scatter, "Scatter"),
    (ChartChoice::Bubble, "Bubble"),
    (ChartChoice::Stock, "Stock"),
    (ChartChoice::Radar, "Radar"),
    (ChartChoice::RadarMarkers, "Radar with Markers"),
    (ChartChoice::RadarFilled, "Filled Radar"),
    (ChartChoice::Treemap, "Treemap"),
    (ChartChoice::Sunburst, "Sunburst"),
    (ChartChoice::Histogram, "Histogram"),
    (ChartChoice::Pareto, "Pareto"),
    (ChartChoice::BoxWhisker, "Box & Whisker"),
    (ChartChoice::Waterfall, "Waterfall"),
    (ChartChoice::Funnel, "Funnel"),
    (ChartChoice::Combo, "Clustered Column - Line on Secondary Axis"),
];

pub fn kind_choices() -> Vec<Choice> {
    KINDS.iter().map(|(_, label)| Choice::new(*label, *label)).collect()
}

pub(super) fn facts(session: Session) -> Result<ChartFacts, String> {
    Ok(session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?.facts.clone())
}

pub(super) const fn family(id: &'static str, command: &'static str, label: &'static str, spec: fn(&Target) -> Spec) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "!editing && writable",
        target: |session| {
            facts(session)?;
            Target::sheet(session)
        },
        spec,
        begin: Family::no_read,
        poll: |session, _, state| {
            let Some(chart) = session.local::<ActiveChart>().0.get_untracked() else { return Live::Loading };
            state.set_text(NAME, chart.name.clone());
            let facts = &chart.facts;
            if let Some((_, label)) = KINDS.iter().find(|(kind, _)| Some(*kind) == facts.kind) {
                state.set_choice(KIND, *label);
            }
            state.set_text(RANGE, facts.source.map(|area| format!("={}", super::absolute_area(area))).unwrap_or_default());
            state.set_text(TITLE, facts.title.clone().unwrap_or_default());
            for (field, axis) in [(HORIZONTAL, &facts.horizontal), (VERTICAL, &facts.vertical)] {
                state.set_text(field, axis.as_ref().and_then(|axis| axis.title.clone()).unwrap_or_default());
            }
            Live::Ready(())
        },
        end: Family::no_end,
        enabled: Family::always,
        shown: |_, field| field != NAME && field != LOOKS,
        changed: Family::unlinked,
        press: Family::unlinked,
        commit: |_, _| Ok(Commit::Nothing),
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

pub(super) fn edit(state: &State, target: &Target, label: &str, change: ChartEdit) -> Commit {
    let name = state.text(NAME).to_owned();
    Commit::Edit(target.batch(label, ModelChange::ChangeChart { sheet: target.sheet, name, change }))
}

pub(super) fn one_tab(id: &'static str, title: &'static str, mut fields: Vec<Field>) -> Spec {
    fields.push(Field::new(NAME, "", Kind::Note));
    Spec { id, title, accept: "OK", tabs: vec![Tab { id, label: title, fields }] }
}

/// The kinds a series of a combination can have, by Excel's names.
const SERIES_KINDS: [(SeriesKind, &str); 9] = [
    (SeriesKind::Column, "Clustered Column"),
    (SeriesKind::ColumnStacked, "Stacked Column"),
    (SeriesKind::ColumnPercent, "100% Stacked Column"),
    (SeriesKind::Line, "Line"),
    (SeriesKind::LineStacked, "Stacked Line"),
    (SeriesKind::LinePercent, "100% Stacked Line"),
    (SeriesKind::Area, "Area"),
    (SeriesKind::AreaStacked, "Stacked Area"),
    (SeriesKind::AreaPercent, "100% Stacked Area"),
];
const COMBO: &str = "combo";

/// All Charts for one kind, and Combo for a kind and an axis per series. OK takes the tab on show.
fn kind_spec(_: &Target) -> Spec {
    let mut spec = one_tab("chart-kind", "Change Chart Type", vec![Field::new(KIND, "&Chart type:", Kind::List(kind_choices(), 10))]);
    spec.tabs[0].label = "All Charts";
    spec.tabs.push(Tab {
        id: COMBO,
        label: "Combo",
        fields: vec![
            Field::new(SERIES, "Choose the chart type and axis for your data &series:", Kind::List(Vec::new(), 6)),
            Field::new(SERIES_KIND, "Chart &type:", Kind::DropDown(SERIES_KINDS.iter().map(|(_, label)| Choice::new(*label, *label)).collect())),
            Field::new(SECONDARY, "Secondary &axis", Kind::Check),
            Field::new(LOOKS, "", Kind::Edit { max_length: 0 }),
        ],
    });
    spec
}

fn family_of(kind: SeriesKind) -> SeriesKind {
    match kind {
        SeriesKind::Column | SeriesKind::ColumnStacked | SeriesKind::ColumnPercent => SeriesKind::Column,
        SeriesKind::Line | SeriesKind::LineStacked | SeriesKind::LinePercent => SeriesKind::Line,
        SeriesKind::Area | SeriesKind::AreaStacked | SeriesKind::AreaPercent => SeriesKind::Area,
    }
}

fn combining(state: &State) -> bool {
    state.spec.tabs.get(state.tab).is_some_and(|tab| tab.id == COMBO)
}

fn looks(state: &State) -> Vec<(String, SeriesLook)> {
    serde_json::from_str(state.text(LOOKS)).unwrap_or_default()
}

/// The series as the dialog opens: as they are where all can be in a combination, else columns and, for the last
/// of several, a line, as the first combination of Insert > Charts has them.
fn opening(facts: &ChartFacts) -> Vec<(String, SeriesLook)> {
    let known = facts.series.iter().all(|series| series.look.is_some());
    let last = facts.series.len().saturating_sub(1);
    facts.series.iter().enumerate().map(|(at, series)| {
        let kind = if at == last && at > 0 { SeriesKind::Line } else { SeriesKind::Column };
        (series.name.clone(), series.look.filter(|_| known).unwrap_or(SeriesLook { kind, secondary: false }))
    }).collect()
}

fn show_series(state: &mut State, looks: &[(String, SeriesLook)], at: usize) {
    let name = |look: &SeriesLook| SERIES_KINDS.iter().find(|(kind, _)| *kind == look.kind).map_or("", |(_, label)| *label);
    let rows = looks.iter().enumerate().map(|(row, (series, look))| {
        let axis = if look.secondary { ", secondary axis" } else { "" };
        Choice::new(row.to_string(), format!("{}: {}{axis}", series.replace('&', "&&"), name(look)))
    }).collect();
    state.set_text(LOOKS, serde_json::to_string(looks).unwrap_or_default());
    state.set_choices(SERIES, rows);
    if let Some((_, look)) = looks.get(at) {
        state.set_choice(SERIES, at.to_string());
        state.set_choice(SERIES_KIND, name(look));
        state.set_flag(SECONDARY, look.secondary);
    }
}

pub static FAMILIES: [Family; 11] = [
    Family {
        commit: |state, target| {
            let kind = KINDS.iter().find(|(_, label)| state.choice(KIND) == Some(*label)).map(|(kind, _)| *kind).ok_or("Choose a chart type.");
            if combining(state) {
                let looks = looks(state).into_iter().map(|(_, look)| look).collect::<Vec<_>>();
                if looks.iter().all(|look| look.secondary) {
                    return Err("At least one series must be on the primary axis.".into());
                }
                return Ok(edit(state, target, "Change Chart Type", ChartEdit::Series(looks)));
            }
            Ok(edit(state, target, "Change Chart Type", ChartEdit::Kind(kind?)))
        },
        poll: |session, target, state| {
            let plain = family("chart-kind", "classic.chart-kind", "Change Chart Type", kind_spec);
            let ready = (plain.poll)(session, target, state);
            if ready == Live::Ready(()) && let Ok(facts) = facts(session) {
                show_series(state, &opening(&facts), 0);
                state.tab = usize::from(facts.kind.is_none_or(|kind| kind == ChartChoice::Combo));
            }
            ready
        },
        enabled: |state, field| match field {
            SERIES_KIND | SECONDARY => state.choice(SERIES).is_some(),
            _ => true,
        },
        changed: |state, field| {
            let (Some(at), mut looks) = (state.choice(SERIES).and_then(|at| at.parse::<usize>().ok()), looks(state)) else { return };
            let Some((_, look)) = looks.get_mut(at) else { return };
            let was = *look;
            match field {
                SERIES_KIND => if let Some((kind, _)) = SERIES_KINDS.iter().find(|(_, label)| state.choice(SERIES_KIND) == Some(*label)) {
                    look.kind = *kind;
                },
                SECONDARY => look.secondary = state.flag(SECONDARY) == Some(true),
                SERIES => {}
                _ => return,
            }
            // The columns of one axis are all stacked in the same way, and so are its lines and areas.
            let look = *look;
            for (_, other) in looks.iter_mut().filter(|(_, other)| look != was && other.secondary == look.secondary && family_of(other.kind) == family_of(look.kind)) {
                other.kind = look.kind;
            }
            show_series(state, &looks, at);
        },
        ..family("chart-kind", "classic.chart-kind", "Change Chart Type", kind_spec)
    },
    super::chart_data::FAMILY,
    super::chart_axis::FAMILY,
    super::chart_series::SERIES_FAMILY,
    super::chart_series::LABELS_FAMILY,
    super::chart_analysis::TRENDLINE_FAMILY,
    super::chart_analysis::ERROR_BARS_FAMILY,
    super::chart_part::FAMILY,
    Family {
        commit: |state, target| {
            let text = |field| Some(state.text(field).trim().to_owned()).filter(|text: &String| !text.is_empty());
            let change = ChartEdit::Titles { title: text(TITLE), horizontal: text(HORIZONTAL), vertical: text(VERTICAL) };
            Ok(edit(state, target, "Chart Titles", change))
        },
        ..family("chart-titles", "classic.chart-titles", "Edit Titles", |_| one_tab("chart-titles", "Chart Titles", vec![
            Field::new(TITLE, "&Chart title:", Kind::Edit { max_length: 255 }),
            Field::new(HORIZONTAL, "&Horizontal axis title:", Kind::Edit { max_length: 255 }),
            Field::new(VERTICAL, "&Vertical axis title:", Kind::Edit { max_length: 255 }),
        ]))
    },
    Family {
        poll: poll_place,
        enabled: |state, field| match field {
            NEW_SHEET => state.choice(PLACE) == Some("new"),
            WORKSHEET => state.choice(PLACE) == Some("object"),
            _ => true,
        },
        commit: |state, target| {
            let to = if state.choice(PLACE) == Some("new") {
                ChartDestination::NewSheet(state.text(NEW_SHEET).to_owned())
            } else {
                let sheet = state.choice(WORKSHEET).and_then(super::sheet_tabs::parse_sheet).ok_or("Choose a worksheet.")?;
                if sheet == target.sheet {
                    return Ok(Commit::Nothing);
                }
                ChartDestination::Object(sheet)
            };
            let name = state.text(NAME).to_owned();
            Ok(Commit::Edit(target.batch("Move Chart", ModelChange::MoveChart { sheet: target.sheet, name, to })))
        },
        ..family("move-chart", "classic.move-chart", "Move Chart", |_| one_tab("move-chart", "Move Chart", vec![
            Field::new(PLACE, "Choose where you want the chart to be placed:", Kind::Options(vec![
                Choice::new("new", "New &sheet"), Choice::new("object", "&Object in"),
            ])),
            Field::new(NEW_SHEET, "Sheet &name:", Kind::Edit { max_length: 31 }),
            Field::new(WORKSHEET, "&Worksheet:", Kind::DropDown(Vec::new())),
        ]))
    },
    Family {
        target: |session| {
            let some = facts(session)?.series.iter().any(|series| series.trendlines.is_some());
            if !some {
                return Err("This kind of chart has no trendlines.".into());
            }
            Target::sheet(session)
        },
        poll: poll_trendline,
        enabled: trend_enabled,
        commit: |state, target| Ok(edit(state, target, "Trendline", ChartEdit::Trendline(Some(trendline(state)?)))),
        ..family("chart-trendline", "classic.chart-trendline", "Add Trendline", |_| one_tab("chart-trendline", "Add Trendline", vec![
            Field::new(TREND_SERIES, "Add a trendline based on &series:", Kind::List(Vec::new(), 5)),
            Field::new(TREND_KIND, "&Type:", Kind::DropDown(TRENDLINES.iter().map(|(value, label, _)| Choice::new(*value, *label)).collect())),
            Field::new(ORDER, "&Order:", Kind::Edit { max_length: 1 }),
            Field::new(PERIOD, "&Period:", Kind::Edit { max_length: 3 }),
            Field::new(FORWARD, "Forecast &forward:", Kind::Edit { max_length: 15 }),
            Field::new(BACKWARD, "Forecast &backward:", Kind::Edit { max_length: 15 }),
            Field::new(INTERCEPT, "Set &intercept:", Kind::Edit { max_length: 24 }),
        ]))
    },
];

/// The kinds of trendline in Excel's order.
pub(super) const TRENDLINES: [(&str, &str, TrendlineKind); 6] = [
    ("exponential", "Exponential", TrendlineKind::Exponential),
    ("linear", "Linear", TrendlineKind::Linear),
    ("logarithmic", "Logarithmic", TrendlineKind::Logarithmic),
    ("polynomial", "Polynomial", TrendlineKind::Polynomial(2)),
    ("power", "Power", TrendlineKind::Power),
    ("moving-average", "Moving Average", TrendlineKind::MovingAverage(2)),
];

/// Which settings the chosen kind has.
pub(super) fn trend_enabled(state: &State, field: FieldId) -> bool {
    match field {
        ORDER => state.choice(TREND_KIND) == Some("polynomial"),
        PERIOD => state.choice(TREND_KIND) == Some("moving-average"),
        FORWARD | BACKWARD => state.choice(TREND_KIND) != Some("moving-average"),
        INTERCEPT => matches!(state.choice(TREND_KIND), Some("exponential" | "linear" | "polynomial")),
        _ => true,
    }
}

fn trendline(state: &State) -> Result<Trendline, String> {
    let (kind, [forward, backward, intercept]) = trend(state)?;
    let series = state.choice(TREND_SERIES).and_then(|at| at.parse().ok()).ok_or("Choose a series.")?;
    Ok(Trendline { series, kind, forward, backward, intercept })
}

/// The kind, how far it goes on and back, and the intercept.
pub(super) fn trend(state: &State) -> Result<(TrendlineKind, [Option<String>; 3]), String> {
    let whole = |field, message: &str| state.text(field).trim().parse::<u32>().map_err(|_| message.to_owned());
    let kind = match state.choice(TREND_KIND) {
        Some("polynomial") => {
            let message = "The order must be a whole number between 2 and 6.";
            let order = whole(ORDER, message)?;
            if !(2..=6).contains(&order) {
                return Err(message.into());
            }
            TrendlineKind::Polynomial(order)
        }
        Some("moving-average") => {
            let message = "The period must be a whole number of 2 or more.";
            TrendlineKind::MovingAverage(whole(PERIOD, message).and_then(|period| if period < 2 { Err(message.into()) } else { Ok(period) })?)
        }
        chosen => TRENDLINES.iter().find(|(value, ..)| Some(*value) == chosen).map(|(.., kind)| *kind).ok_or("Choose a type of trendline.")?,
    };
    let number = |field, what: &str| -> Result<Option<String>, String> {
        let text = state.text(field).trim();
        if text.is_empty() || !trend_enabled(state, field) {
            return Ok(None);
        }
        match text.parse::<f64>() {
            Ok(value) if value.is_finite() && (value >= 0.0 || field == INTERCEPT) => Ok(Some(value.to_string())),
            _ => Err(format!("{what} must be a number{}.", if field == INTERCEPT { "" } else { " that is not negative" })),
        }
    };
    // No forecast is what the file leaves out.
    let ahead = |text: Option<String>| text.filter(|text| text != "0");
    Ok((kind, [ahead(number(FORWARD, "The forecast")?), ahead(number(BACKWARD, "The forecast")?), number(INTERCEPT, "The intercept")?]))
}

fn poll_trendline(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let Some(chart) = session.local::<ActiveChart>().0.get_untracked() else { return Live::Loading };
    state.set_text(NAME, chart.name.clone());
    let can: Vec<Choice> = chart.facts.series.iter().enumerate().filter(|(_, series)| series.trendlines.is_some())
        .map(|(at, series)| Choice::new(at.to_string(), series.name.replace('&', "&&"))).collect();
    let first = can.first().map(|choice| choice.value.to_string());
    state.set_choices(TREND_SERIES, can);
    if let Some(first) = first {
        state.set_choice(TREND_SERIES, first);
    }
    let asked = session.local::<AskedTrendline>().0;
    let (kind, forward) = asked.get_untracked().unwrap_or((TrendlineKind::Linear, None));
    asked.set(None);
    let same = |own: &TrendlineKind| std::mem::discriminant(own) == std::mem::discriminant(&kind);
    if let Some((value, ..)) = TRENDLINES.iter().find(|(.., own)| same(own)) {
        state.set_choice(TREND_KIND, *value);
    }
    state.set_text(ORDER, "2");
    state.set_text(PERIOD, "2");
    state.set_text(FORWARD, forward.unwrap_or_else(|| "0".into()));
    state.set_text(BACKWARD, "0");
    state.settle();
    Live::Ready(())
}

fn poll_place(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(chart) = session.local::<ActiveChart>().0.get_untracked() else { return Live::Loading };
    let Some(book) = session.summary() else { return Live::Loading };
    state.set_text(NAME, chart.name.clone());
    let taken = |name: &String| book.sheets.iter().any(|entry| entry.name.eq_ignore_ascii_case(name));
    let own = book.sheets.iter().find(|entry| entry.sheet == target.sheet && entry.chart);
    let next = || (1..).map(|number| format!("Chart{number}")).find(|name| !taken(name)).unwrap_or_default();
    state.set_text(NEW_SHEET, own.map_or_else(next, |own| own.name.clone()));
    let worksheets = book.sheets.iter().filter(|entry| entry.worksheet && entry.visible);
    let first = worksheets.clone().next().map(|entry| entry.sheet);
    state.set_choices(WORKSHEET, worksheets.map(|entry| Choice::new(super::sheet_tabs::sheet_value(entry.sheet), entry.name.clone())).collect());
    if let Some(sheet) = if own.is_some() { first } else { Some(target.sheet) } {
        state.set_choice(WORKSHEET, super::sheet_tabs::sheet_value(sheet));
    }
    state.set_choice(PLACE, if own.is_some() { "new" } else { "object" });
    state.settle();
    Live::Ready(())
}

/// These commands are for one chart.
pub(super) fn stated(command: ViewCommand) -> ViewCommand {
    if command.spec.id.as_str() == "classic.chart-trendline" {
        command.state(StateBinding::Chart(ChartState::Trendline))
    } else if FAMILIES.iter().any(|family| family.command == command.spec.id.as_str()) {
        command.state(StateBinding::Chart(ChartState::Any))
    } else {
        command
    }
}
