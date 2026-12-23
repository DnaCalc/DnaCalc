//! The commands of Excel's Sparkline tab. Each works on every group with a sparkline in the selection, and shows how
//! the group of the active cell is set.

use calc_skin::{ModelChange, SparklineEdit, SparklineEnd, SparklineKind, SparklinePoint};
use dna_kit::commands::{Args, SparklineState, StateBinding};
use dna_kit::sparklines::ActiveSparkline;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::WithUntracked;
use serde_json::json;

use super::{formatting, model_batch, selected_areas};

const KINDS: [(&str, &str, SparklineKind); 3] = [
    ("grid.sparkline-line", "Line", SparklineKind::Line),
    ("grid.sparkline-column", "Column", SparklineKind::Column),
    ("grid.sparkline-win-loss", "Win/Loss", SparklineKind::WinLoss),
];

const POINTS: [(&str, &str, &str, &str, SparklinePoint); 6] = [
    ("grid.sparkline-high-point", "grid.sparkline-high-color", "High Point", "High Point Color", SparklinePoint::High),
    ("grid.sparkline-low-point", "grid.sparkline-low-color", "Low Point", "Low Point Color", SparklinePoint::Low),
    ("grid.sparkline-negative-points", "grid.sparkline-negative-color", "Negative Points", "Negative Points Color", SparklinePoint::Negative),
    ("grid.sparkline-first-point", "grid.sparkline-first-color", "First Point", "First Point Color", SparklinePoint::First),
    ("grid.sparkline-last-point", "grid.sparkline-last-color", "Last Point", "Last Point Color", SparklinePoint::Last),
    ("grid.sparkline-markers", "grid.sparkline-marker-color", "Markers", "Markers Color", SparklinePoint::Markers),
];

const WHOLE: [(&str, &str, SparklineEdit); 4] = [
    ("grid.sparkline-switch", "Switch Row/Column", SparklineEdit::SwitchRowColumn),
    ("grid.sparkline-ungroup", "Ungroup Sparklines", SparklineEdit::Ungroup),
    ("grid.sparkline-clear", "Clear Selected Sparklines", SparklineEdit::Clear),
    ("grid.sparkline-clear-groups", "Clear Selected Sparkline Groups", SparklineEdit::ClearGroups),
];

fn submit(session: Session, label: &str, change: SparklineEdit) -> Result<(), String> {
    let (stamp, active) = session.stamp().zip(session.active()).ok_or("Select a cell that holds a sparkline.")?;
    let selected = selected_areas(session);
    session.submit(model_batch(stamp, label, ModelChange::EditSparklines { selected, active, change }));
    Ok(())
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let command = |id: &'static str, label: &'static str, state, change: SparklineEdit| {
        ViewCommand::new(view, id, label, &[], move |_| submit(session, label, change.clone()))
            .when("mode:ready && writable")
            .state(StateBinding::Sparkline(state))
    };
    // A checkbox turns what the active cell's group shows the other way.
    let toggle = |id: &'static str, label: &'static str, state: SparklineState, change: Box<dyn Fn(bool) -> SparklineEdit>| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let on = session.local::<ActiveSparkline>().0.with_untracked(|shown| {
                shown.as_ref().is_some_and(|shown| state.checked(shown) == Some(true))
            });
            submit(session, label, change(!on))
        })
        .when("mode:ready && writable")
        .state(StateBinding::Sparkline(state))
    };
    let color = |id: &'static str, label: &'static str, point| {
        ViewCommand::new(view, id, label, &[], move |invocation| {
            submit(session, label, SparklineEdit::Color { point, color: formatting::color(&invocation.args)? })
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Sparkline(SparklineState::Any))
    };
    let mut commands: Vec<ViewCommand> = KINDS.into_iter()
        .map(|(id, label, kind)| command(id, label, SparklineState::Kind(kind), SparklineEdit::Kind(kind))).collect();
    for (id, paint, label, paint_label, point) in POINTS {
        commands.push(toggle(id, label, SparklineState::Shows(point), Box::new(move |on| SparklineEdit::Show { point, on })));
        commands.push(color(paint, paint_label, Some(point)));
    }
    commands.push(color("grid.sparkline-color", "Sparkline Color", None));
    commands.push(
        ViewCommand::new(view, "grid.sparkline-style", "Sparkline Style", &[], move |invocation| {
            let style = formatting::number(&invocation.args).filter(|style| (1.0..=36.0).contains(style) && style.fract() == 0.0)
                .ok_or("Give a style from 1 to 36.")?;
            submit(session, "Sparkline Style", SparklineEdit::Style(style as u8))
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": ["integer", "string"] })))
        .state(StateBinding::Sparkline(SparklineState::Any)),
    );
    commands.push(
        ViewCommand::new(view, "grid.sparkline-weight", "Sparkline Weight", &[], move |invocation| {
            let points = formatting::number(&invocation.args).filter(|points| (0.0..=1584.0).contains(points))
                .ok_or("Give a weight from 0 to 1584 points.")?;
            submit(session, "Sparkline Weight", SparklineEdit::Weight(points))
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": ["number", "string"] })))
        .state(StateBinding::Sparkline(SparklineState::Any)),
    );
    commands.push(toggle("grid.sparkline-axis", "Show Axis", SparklineState::Axis, Box::new(SparklineEdit::Axis)));
    commands.push(toggle("grid.sparkline-right-to-left", "Plot Data Right-to-Left", SparklineState::RightToLeft, Box::new(SparklineEdit::RightToLeft)));
    for (id, label, lowest, end) in [
        ("grid.sparkline-minimum-each", "Automatic Minimum for Each Sparkline", true, SparklineEnd::Each),
        ("grid.sparkline-minimum-same", "Same Minimum for All Sparklines", true, SparklineEnd::Group),
        ("grid.sparkline-maximum-each", "Automatic Maximum for Each Sparkline", false, SparklineEnd::Each),
        ("grid.sparkline-maximum-same", "Same Maximum for All Sparklines", false, SparklineEnd::Group),
    ] {
        let shared = end == SparklineEnd::Group;
        let (state, change) = if lowest {
            (SparklineState::Lowest { shared }, SparklineEdit::Lowest(end))
        } else {
            (SparklineState::Highest { shared }, SparklineEdit::Highest(end))
        };
        commands.push(command(id, label, state, change));
    }
    commands.push(command("grid.sparkline-general-axis", "General Axis Type", SparklineState::Dated(false), SparklineEdit::Dates(String::new())));
    commands.push(command("grid.sparkline-group", "Group Sparklines", SparklineState::Cells, SparklineEdit::Group));
    commands.extend(WHOLE.into_iter().map(|(id, label, change)| command(id, label, SparklineState::Any, change)));
    commands
}
