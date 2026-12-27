//! Format Chart Element: the fill and the line of the parts of a chart that have no window of their own, and where the
//! legend stands.

use super::chart_design::{NAME, edit, facts, family, one_tab};
use super::colors;
use crate::charts::{ActiveChart, chosen_part};
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, State, Target, Value};
use crate::{Live, Session};
use calc_skin::{ChartEdit, ChartFacts, ChartLook, ChartPart, ChartPartLook, LegendPlace, LineDash, PartColor};
use dna_skin_runtime::chart_parts;
use leptos::prelude::{GetUntracked, untrack};
use serde::{Deserialize, Serialize};

const ELEMENT: FieldId = "format-part.element";
const PLACE: FieldId = "format-part.place";
const APART: FieldId = "format-part.apart";
const FILL: FieldId = "format-part.fill";
const FILL_COLOR: FieldId = "format-part.fill-color";
const LINE: FieldId = "format-part.line";
const LINE_COLOR: FieldId = "format-part.line-color";
const WIDTH: FieldId = "format-part.width";
const DASH: FieldId = "format-part.dash";
/// Never shown: the parts as the chart has them.
const HELD: FieldId = "format-part.held";

const CHANGING: [FieldId; 8] = [PLACE, APART, FILL, FILL_COLOR, LINE, LINE_COLOR, WIDTH, DASH];

const PLACES: [(LegendPlace, &str, &str); 5] = [
    (LegendPlace::Top, "top", "Top"),
    (LegendPlace::Bottom, "bottom", "Bottom"),
    (LegendPlace::Left, "left", "Left"),
    (LegendPlace::Right, "right", "Right"),
    (LegendPlace::TopRight, "top-right", "Top Right"),
];

const DASHES: [(LineDash, &str, &str); 8] = [
    (LineDash::Solid, "solid", "Solid"),
    (LineDash::SysDot, "round-dot", "Round Dot"),
    (LineDash::SysDash, "square-dot", "Square Dot"),
    (LineDash::Dash, "dash", "Dash"),
    (LineDash::DashDot, "dash-dot", "Dash Dot"),
    (LineDash::LgDash, "long-dash", "Long Dash"),
    (LineDash::LgDashDot, "long-dash-dot", "Long Dash Dot"),
    (LineDash::LgDashDotDot, "long-dash-dot-dot", "Long Dash Dot Dot"),
];

/// What the chart has that this window cannot say: it stays unless something else is chosen.
const AS_IS: &str = "as-is";

#[derive(Clone, Serialize, Deserialize)]
struct Row {
    name: String,
    look: ChartPartLook,
    legend: Option<(LegendPlace, bool)>,
}

fn rows(facts: &ChartFacts) -> Vec<Row> {
    facts.looks.iter().map(|look| Row {
        name: chart_parts::name(facts, look.part),
        look: look.clone(),
        legend: facts.legend.filter(|_| look.part == Some(ChartPart::Legend)).map(|place| (place, facts.legend_over)),
    }).collect()
}

fn chosen(state: &State) -> Option<Row> {
    let at: usize = state.choice(ELEMENT)?.parse().ok()?;
    serde_json::from_str::<Vec<Row>>(state.text(HELD)).ok()?.into_iter().nth(at)
}

/// The choices for a fill or a line, which `none` names, and the one that `color` is.
fn paints(none: &str, solid: &str, color: PartColor) -> (Vec<Choice>, &'static str) {
    let mut choices = vec![Choice::new("automatic", "Automatic"), Choice::new("none", none), Choice::new("solid", solid)];
    let now = match color {
        PartColor::Automatic => "automatic",
        PartColor::None => "none",
        PartColor::Solid(_) => "solid",
        PartColor::Other => {
            choices.push(Choice::new(AS_IS, "Gradient or pattern"));
            AS_IS
        }
    };
    (choices, now)
}

fn show(state: &mut State) {
    let Some(Row { look, legend, .. }) = chosen(state) else { return };
    if let Some((place, over)) = legend {
        state.set_choice(PLACE, PLACES.iter().find(|(own, ..)| *own == place).map_or("right", |(_, value, _)| *value));
        state.set_flag(APART, !over);
    }
    let color = |color| Value::Choice(match color {
        PartColor::Solid([red, green, blue]) => Some(format!("{red:02X}{green:02X}{blue:02X}")),
        _ => None,
    });
    let fill = look.fill.unwrap_or(PartColor::Automatic);
    for (field, shown, (choices, now), value) in [
        (FILL, FILL_COLOR, paints("No fill", "Solid fill", fill), color(fill)),
        (LINE, LINE_COLOR, paints("No line", "Solid line", look.line), color(look.line)),
    ] {
        state.set_choices(field, choices);
        state.set_choice(field, now);
        state.set(shown, value);
    }
    state.set_text(WIDTH, look.width.unwrap_or_default());
    let mut dashes: Vec<_> = DASHES.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect();
    dashes.extend(look.dash.is_none().then(|| Choice::new(AS_IS, "As it is")));
    state.set_choices(DASH, dashes);
    state.set_choice(DASH, look.dash.map_or(AS_IS, |dash| DASHES.iter().find(|(own, ..)| *own == dash).map_or("solid", |(_, value, _)| *value)));
    state.settle();
}

/// The looks that the changed fields ask for.
fn looks(state: &State, row: &Row) -> Result<Vec<ChartLook>, String> {
    let mut looks = Vec::new();
    let mut paint = |kind, shown, automatic: ChartLook, look: fn(Option<calc_skin::FormatColor>) -> ChartLook, missing: &str| {
        if !state.changed(kind) && !state.changed(shown) {
            return Ok(());
        }
        looks.push(match state.choice(kind) {
            Some("automatic") => automatic,
            Some("none") => look(None),
            Some("solid") => look(Some(state.choice(shown).and_then(colors::format_color).ok_or(missing)?)),
            _ => return Ok(()),
        });
        Ok::<_, String>(())
    };
    if row.look.fill.is_some() {
        paint(FILL, FILL_COLOR, ChartLook::FillAutomatic, ChartLook::Fill, "Choose a color for the fill.")?;
    }
    paint(LINE, LINE_COLOR, ChartLook::OutlineAutomatic, ChartLook::Outline, "Choose a color for the line.")?;
    if state.changed(WIDTH) {
        looks.push(match state.text(WIDTH).trim() {
            "" => ChartLook::OutlineWidthAutomatic,
            text => {
                let quarters = text.replace(',', ".").parse::<f64>().map_or(f64::NAN, |points| points * 4.);
                if !(1. ..=6336.).contains(&quarters) || quarters.fract() != 0. {
                    return Err("Give the width as 0.25 to 1584 points, in steps of a quarter point.".into());
                }
                ChartLook::OutlineWidth(quarters as u16)
            }
        });
    }
    if let Some((dash, ..)) = DASHES.iter().find(|(_, value, _)| state.changed(DASH) && state.choice(DASH) == Some(*value)) {
        looks.push(ChartLook::OutlineDash(*dash));
    }
    Ok(looks)
}

fn change(state: &State) -> Result<Option<(String, ChartEdit)>, String> {
    let row = chosen(state).ok_or("Choose an element.")?;
    let looks = looks(state, &row)?;
    let legend = match row.legend {
        Some(_) if state.changed(PLACE) || state.changed(APART) => {
            let place = PLACES.iter().find(|(_, value, _)| state.choice(PLACE) == Some(*value)).ok_or("Choose where the legend stands.")?.0;
            Some((place, state.flag(APART) == Some(false)))
        }
        _ => None,
    };
    Ok((!looks.is_empty() || legend.is_some()).then(|| (format!("Format {}", row.name), ChartEdit::PartFormat { part: row.look.part, looks, legend })))
}

pub(super) const FAMILY: Family = Family {
    target: |session| {
        if facts(session)?.looks.is_empty() {
            return Err("Nothing of this chart can be formatted here.".into());
        }
        Target::sheet(session)
    },
    begin: |session, _| colors::begin(session),
    end: colors::end,
    poll: |session: Session, _, state| {
        let Some(chart) = session.local::<ActiveChart>().0.get_untracked() else { return Live::Loading };
        match colors::theme(session) {
            Live::Ready(theme) => {
                state.set_choices(FILL_COLOR, theme.clone());
                state.set_choices(LINE_COLOR, theme);
            }
            Live::Refused(reason) => return Live::Refused(reason),
            Live::Idle => return Live::Idle,
            _ => return Live::Loading,
        }
        state.set_text(NAME, chart.name.clone());
        let rows = rows(&chart.facts);
        let part = untrack(|| chosen_part(session));
        let first = rows.iter().position(|row| row.look.part == part).unwrap_or(0);
        state.set_text(HELD, serde_json::to_string(&rows).unwrap_or_default());
        state.set_choices(ELEMENT, rows.iter().enumerate().map(|(at, row)| Choice::new(at.to_string(), row.name.clone())).collect());
        state.set_choice(ELEMENT, first.to_string());
        show(state);
        Live::Ready(())
    },
    enabled: |state, field| match field {
        ELEMENT => !CHANGING.iter().any(|field| state.changed(field)),
        WIDTH | DASH => state.choice(LINE) != Some("none"),
        _ => true,
    },
    shown: |state, field| match field {
        NAME | HELD => false,
        PLACE | APART => chosen(state).is_some_and(|row| row.legend.is_some()),
        FILL | FILL_COLOR => chosen(state).is_some_and(|row| row.look.fill.is_some()),
        _ => true,
    },
    changed: |state, field| match field {
        ELEMENT => show(state),
        // A color is for a solid fill or line.
        FILL_COLOR => state.set_choice(FILL, "solid"),
        LINE_COLOR => state.set_choice(LINE, "solid"),
        _ => {}
    },
    commit: |state, target| Ok(match change(state)? {
        None => Commit::Nothing,
        Some((label, change)) => edit(state, target, &label, change),
    }),
    ..family("format-part", "classic.format-chart-part", "Format Chart Element", |_| {
        let paint = |none, solid| Kind::DropDown(paints(none, solid, PartColor::Automatic).0);
        let palette = || Kind::Palette { none: "", theme: Vec::new() };
        one_tab("format-part", "Format Chart Element", vec![
            Field::new(ELEMENT, "&Element:", Kind::DropDown(Vec::new())),
            Field::new(PLACE, "&Position:", Kind::DropDown(PLACES.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())).in_group("Legend"),
            Field::new(APART, "&Show the legend without overlapping the chart", Kind::Check).in_group("Legend"),
            Field::new(FILL, "&Fill:", paint("No fill", "Solid fill")).in_group("Fill"),
            Field::new(FILL_COLOR, "&Color:", palette()).in_group("Fill"),
            Field::new(LINE, "&Line:", paint("No line", "Solid line")).in_group("Line"),
            Field::new(LINE_COLOR, "C&olor:", palette()).in_group("Line"),
            Field::new(WIDTH, "&Width in points (empty for the automatic one):", Kind::Edit { max_length: 8 }).in_group("Line"),
            Field::new(DASH, "&Dash type:", Kind::DropDown(DASHES.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect())).in_group("Line"),
            Field::new(HELD, "", Kind::Edit { max_length: 0 }),
        ])
    })
};
