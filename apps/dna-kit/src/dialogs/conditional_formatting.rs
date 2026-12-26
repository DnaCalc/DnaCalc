//! The Rules Manager and New Formatting Rule use the shared Classic dialog frame.

use crate::dialog::{
    self, Choice, Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target, Value,
};
use crate::{Live, Session};
use calc_skin::{
    BarFill, BorderLine, ConditionalComparison, ConditionalLook, EdgeStroke, FormatColor, ConditionalRuleEdit, ConditionalRuleFormat, ConditionalRuleSummary, ConditionalTest,
    ICON_SETS, ModelChange, NewConditionalRule, ScaleValue, UnderlineStyle, address, query,
};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

pub const MANAGE: &str = "classic.conditional-rules-manager";
pub const NEW: &str = "classic.conditional-new-rule";
const EDIT: &str = "classic.conditional-edit-rule";

const RULES: FieldId = "conditional.rules";
const NEW_RULE: FieldId = "conditional.new-rule";
const EDIT_RULE: FieldId = "conditional.edit-rule";
const MOVE_UP: FieldId = "conditional.move-up";
const MOVE_DOWN: FieldId = "conditional.move-down";
const DELETE_RULE: FieldId = "conditional.delete-rule";
const KIND: FieldId = "conditional.kind";
const OPERATOR: FieldId = "conditional.operator";
const FORMULA: FieldId = "conditional.formula";
const SECOND: FieldId = "conditional.second";
const FILL: FieldId = "conditional.fill";
const SIDE: FieldId = "conditional.side";
const COUNT: FieldId = "conditional.count";
const PERCENT: FieldId = "conditional.percent";
const AVERAGE: FieldId = "conditional.average";
const REPEATED: FieldId = "conditional.repeated";
const FONT_COLOR: FieldId = "conditional.font-color";
const FONT_STYLE: FieldId = "conditional.font-style";
const UNDERLINE: FieldId = "conditional.underline";
const STRIKE: FieldId = "conditional.strikethrough";
const BORDER: FieldId = "conditional.border";
const BORDER_COLOR: FieldId = "conditional.border-color";
const NUMBER: FieldId = "conditional.number-format";
const LOOK: FieldId = "conditional.format-style";
const LOW: FieldId = "conditional.minimum";
const LOW_VALUE: FieldId = "conditional.minimum-value";
const LOW_COLOR: FieldId = "conditional.minimum-color";
const MIDDLE: FieldId = "conditional.midpoint";
const MIDDLE_VALUE: FieldId = "conditional.midpoint-value";
const MIDDLE_COLOR: FieldId = "conditional.midpoint-color";
const HIGH: FieldId = "conditional.maximum";
const HIGH_VALUE: FieldId = "conditional.maximum-value";
const HIGH_COLOR: FieldId = "conditional.maximum-color";
const BAR_LOW: FieldId = "conditional.bar-minimum";
const BAR_HIGH: FieldId = "conditional.bar-maximum";
const BAR_COLOR: FieldId = "conditional.bar-color";
const BAR_FILL: FieldId = "conditional.bar-fill";
const ICONS: FieldId = "conditional.icon-set";
const REVERSE: FieldId = "conditional.reverse-icons";
const ALONE: FieldId = "conditional.show-only";
const STOP: FieldId = "conditional.stop-if-true";
const APPLIES: FieldId = "conditional.applies-to";
const SOURCE: FieldId = "conditional.source-index";

const COMPARISONS: &[(&str, ConditionalComparison)] = &[
    ("Between", ConditionalComparison::Between),
    ("Not between", ConditionalComparison::NotBetween),
    ("Equal to", ConditionalComparison::Equal),
    ("Not equal to", ConditionalComparison::NotEqual),
    ("Greater than", ConditionalComparison::GreaterThan),
    ("Less than", ConditionalComparison::LessThan),
    (
        "Greater than or equal to",
        ConditionalComparison::GreaterThanOrEqual,
    ),
    (
        "Less than or equal to",
        ConditionalComparison::LessThanOrEqual,
    ),
];

/// Excel's list for "above or below average", as (below, or equal, standard deviations).
const AVERAGES: &[(&str, (bool, bool, u8))] = &[
    ("Above", (false, false, 0)),
    ("Below", (true, false, 0)),
    ("Equal or above", (false, true, 0)),
    ("Equal or below", (true, true, 0)),
    ("1 std dev above", (false, false, 1)),
    ("1 std dev below", (true, false, 1)),
    ("2 std dev above", (false, false, 2)),
    ("2 std dev below", (true, false, 2)),
    ("3 std dev above", (false, false, 3)),
    ("3 std dev below", (true, false, 3)),
];

/// The first entry of a format list: the rule leaves that part of the cell alone.
const UNCHANGED: &str = "As in the cell";

/// Bold and italic of each font style.
const STYLES: &[(&str, Option<(bool, bool)>)] = &[
    (UNCHANGED, None),
    ("Regular", Some((false, false))),
    ("Italic", Some((false, true))),
    ("Bold", Some((true, false))),
    ("Bold Italic", Some((true, true))),
];

const UNDERLINES: &[(&str, Option<UnderlineStyle>)] = &[
    (UNCHANGED, None),
    ("None", Some(UnderlineStyle::None)),
    ("Single", Some(UnderlineStyle::Single)),
    ("Double", Some(UnderlineStyle::Double)),
];

/// The lines Excel offers for a conditional format: the thin ones.
const LINES: &[(&str, Option<BorderLine>)] = &[
    (UNCHANGED, None),
    ("Hair", Some(BorderLine::Hair)),
    ("Dotted", Some(BorderLine::Dotted)),
    ("Dash Dot Dot", Some(BorderLine::DashDotDot)),
    ("Dash Dot", Some(BorderLine::DashDot)),
    ("Dashed", Some(BorderLine::Dashed)),
    ("Thin", Some(BorderLine::Thin)),
];

/// The ways Excel's "Format all cells based on their values" shows a value.
const LOOKS: [&str; 4] = ["2-Color Scale", "3-Color Scale", "Data Bar", "Icon Sets"];

const BAR_FILLS: &[(&str, BarFill)] =
    &[("Solid", BarFill::Solid), ("Gradient with border", BarFill::Gradient)];

/// Where a scale's point lies: the entry of its list, and whether it takes a number.
const NUMBER_AT: &str = "Number";
const PERCENT_AT: &str = "Percent";
const PERCENTILE_AT: &str = "Percentile";

const AUTOMATIC: &str = "Automatic";

fn points(ends: &[&str]) -> Kind {
    Kind::DropDown(Choice::plain(&[ends, &[NUMBER_AT, PERCENT_AT, PERCENTILE_AT]].concat()))
}

fn scale_value(state: &State, field: FieldId, value: FieldId) -> Result<ScaleValue, String> {
    let make = match state.choice(field) {
        Some(AUTOMATIC) => return Ok(ScaleValue::Automatic),
        Some("Lowest value") => return Ok(ScaleValue::Lowest),
        Some("Highest value") => return Ok(ScaleValue::Highest),
        Some(PERCENT_AT) => ScaleValue::Percent,
        Some(PERCENTILE_AT) => ScaleValue::Percentile,
        _ => return state.text(value).trim().parse().ok().filter(|number: &f64| number.is_finite())
            .map(ScaleValue::Number).ok_or_else(|| "Enter a number for this point.".into()),
    };
    state.text(value).trim().parse().ok().filter(|share| (0.0..=100.0).contains(share)).map(make)
        .ok_or_else(|| "Enter a percentage from 0 to 100.".into())
}

fn new_visual_test(state: &State) -> Result<ConditionalTest, String> {
    let color = |field| rgb(state, field).ok_or_else(|| "Choose a color.".to_owned());
    let low = || scale_value(state, LOW, LOW_VALUE);
    let high = || scale_value(state, HIGH, HIGH_VALUE);
    let alone = state.flag(ALONE) == Some(true);
    Ok(match state.choice(LOOK) {
        Some("Data Bar") => ConditionalTest::DataBar {
            low: scale_value(state, BAR_LOW, LOW_VALUE)?,
            high: scale_value(state, BAR_HIGH, HIGH_VALUE)?,
            rgb: color(BAR_COLOR)?,
            bar_only: alone,
            fill: picked(state, BAR_FILL, BAR_FILLS),
        },
        Some("Icon Sets") => ConditionalTest::IconSet {
            set: state.choice(ICONS).ok_or("Choose an icon set.")?.to_owned(),
            reverse: state.flag(REVERSE) == Some(true),
            icon_only: alone,
        },
        look => {
            let mut points = vec![(low()?, color(LOW_COLOR)?)];
            if look == Some("3-Color Scale") {
                points.push((scale_value(state, MIDDLE, MIDDLE_VALUE)?, color(MIDDLE_COLOR)?));
            }
            points.push((high()?, color(HIGH_COLOR)?));
            ConditionalTest::ColorScale { points }
        }
    })
}

fn names<T>(list: &[(&'static str, T)]) -> Vec<Choice> {
    list.iter().map(|(name, _)| Choice::new(*name, *name)).collect()
}

fn show<T: Copy + PartialEq>(state: &mut State, field: FieldId, list: &[(&str, T)], value: T) {
    if let Some((name, _)) = list.iter().find(|(_, entry)| *entry == value) {
        state.set_choice(field, *name);
    }
}

/// The entry of `list` that `field` shows.
fn picked<T: Copy>(state: &State, field: FieldId, list: &[(&str, T)]) -> Option<T> {
    let choice = state.choice(field)?;
    list.iter().find(|(name, _)| *name == choice).map(|(_, value)| *value)
}

pub static MANAGER: Family = Family {
    id: "conditional-rules-manager",
    command: MANAGE,
    label: "Conditional Formatting Rules Manager",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: manager_spec,
    begin: watch_rules,
    poll: read_rules,
    end: unwatch_rules,
    enabled: manager_enabled,
    shown: Family::always,
    changed: Family::unlinked,
    press: arrange_rule,
    act: manager_action,
    commit: arrange_rules,
    done: Family::no_done,
    modal: true,
};

pub static NEW_RULE_DIALOG: Family = Family {
    id: "conditional-new-rule",
    command: NEW,
    label: "New Formatting Rule",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: new_rule_spec,
    begin: Family::no_read,
    poll: new_rule_defaults,
    end: Family::no_end,
    enabled: Family::always,
    shown: new_rule_shown,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: new_rule,
    done: Family::no_done,
    modal: true,
};

pub static EDIT_RULE_DIALOG: Family = Family {
    id: "conditional-edit-rule",
    command: EDIT,
    label: "Edit Formatting Rule",
    chords: &[],
    when: "mode:ready && writable",
    target: edit_target,
    spec: edit_spec,
    begin: Family::no_read,
    poll: read_edit,
    end: clear_edit,
    enabled: Family::always,
    shown: |state, field| match field {
        FORMULA => state.choice(KIND) != Some(NO_OPERANDS),
        SECOND => state.choice(KIND) == Some("two-operands"),
        _ => true,
    },
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: edit_rule,
    done: Family::no_done,
    modal: true,
};

fn manager_spec(_: &Target) -> Spec {
    Spec {
        id: MANAGER.id,
        title: MANAGER.label,
        accept: "OK",
        tabs: vec![Tab {
            id: "rules",
            label: "Rules",
            fields: vec![
                Field::new(RULES, "&Rules on this worksheet", Kind::List(Vec::new(), 6)),
                Field::new(NEW_RULE, "&New Rule…", Kind::Button),
                Field::new(EDIT_RULE, "&Edit Rule…", Kind::Button),
                Field::new(DELETE_RULE, "&Delete Rule", Kind::Button),
                Field::new(MOVE_UP, "Move &Up", Kind::Button),
                Field::new(MOVE_DOWN, "Move D&own", Kind::Button),
            ],
        }],
    }
}

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::ConditionalRulesOf>>>);

fn watch_rules(session: Session, target: &Target) {
    unwatch_rules(session);
    session
        .local::<Reading>()
        .0
        .set(Some(session.watch(query::ConditionalRulesOf {
            sheet: target.sheet,
        })));
}

fn unwatch_rules(session: Session) {
    let watch = session.local::<Reading>().0;
    if let Some(id) = watch.get_untracked() {
        session.unwatch(id);
    }
    watch.set(None);
}

fn read_rules(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Reading>().0.get() else {
        return Live::Idle;
    };
    match session.read(watch) {
        Live::Ready(answer)
            if answer.stamp.workbook == target.workbook
                && answer.stamp.model == target.revision =>
        {
            state.set_choices(
                RULES,
                answer
                    .body
                    .iter()
                    .map(|rule| Choice::new(rule.source_index.to_string(), rule_label(rule)))
                    .collect(),
            );
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn rule_label(rule: &ConditionalRuleSummary) -> String {
    let kind = match rule.kind.as_str() {
        "expression" => "Formula",
        "cellIs" => "Cell Value",
        "colorScale" => "Color Scale",
        "dataBar" => "Data Bar",
        "iconSet" => "Icon Set",
        other => other,
    };
    let formulas = rule
        .formulas
        .iter()
        .map(|formula| format!("={}", formula.trim_start_matches('=')))
        .collect::<Vec<_>>()
        .join(", ");
    let applies = rule
        .areas
        .iter()
        .filter_map(|area| area.area())
        .map(address::local_area)
        .collect::<Vec<_>>()
        .join(", ");
    let stop = if rule.stop_if_true {
        " · Stop If True"
    } else {
        ""
    };
    format!("{kind} {formulas} · {applies}{stop}").replace('&', "&&")
}

fn selected_rule(state: &State) -> Option<usize> {
    let chosen = state.choice(RULES)?;
    state
        .list_choices(RULES)
        .iter()
        .position(|rule| rule.value == chosen)
}

fn manager_enabled(state: &State, field: FieldId) -> bool {
    match field {
        MOVE_UP => selected_rule(state).is_some_and(|position| position > 0),
        MOVE_DOWN => selected_rule(state)
            .is_some_and(|position| position + 1 < state.list_choices(RULES).len()),
        EDIT_RULE | DELETE_RULE => selected_rule(state).is_some(),
        _ => true,
    }
}

fn arrange_rule(state: &mut State, field: FieldId) {
    if !matches!(field, MOVE_UP | MOVE_DOWN | DELETE_RULE) || !manager_enabled(state, field) {
        return;
    }
    let Some(position) = selected_rule(state) else {
        return;
    };
    let mut rules = state.list_choices(RULES).to_vec();
    match field {
        MOVE_UP => rules.swap(position - 1, position),
        MOVE_DOWN => rules.swap(position, position + 1),
        DELETE_RULE => {
            rules.remove(position);
            let next = rules.get(position).or_else(|| rules.last());
            state.set(RULES, Value::Choice(next.map(|rule| rule.value.clone())));
        }
        _ => return,
    }
    state.set_choices(RULES, rules);
}

fn arrange_rules(state: &State, target: &Target) -> Result<Commit, String> {
    if !state.list_changed(RULES) {
        return Ok(Commit::Nothing);
    }
    let order = state
        .list_choices(RULES)
        .iter()
        .map(|rule| rule.value.parse())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Reopen Conditional Formatting Rules Manager to refresh its rules.")?;
    Ok(Commit::Edit(target.batch(
        "Conditional Formatting",
        ModelChange::ArrangeConditionalRules {
            sheet: target.sheet,
            order,
        },
    )))
}

fn manager_action(session: Session, state: &State, field: FieldId) {
    if !matches!(field, NEW_RULE | EDIT_RULE) {
        return;
    }
    if state.list_changed(RULES) {
        dialog::say(
            session,
            "Click OK to save the pending rule changes first.".into(),
        );
        return;
    }
    if field == NEW_RULE {
        dialog::close(session);
        let _ = session.command(NEW);
    } else if let Err(message) = begin_edit(session, state) {
        dialog::say(session, message);
    }
}

#[derive(Clone, Copy, Default)]
struct Editing(RwSignal<Option<(Target, ConditionalRuleSummary)>>);

fn begin_edit(session: Session, state: &State) -> Result<(), String> {
    let index = state
        .choice(RULES)
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or("Select a rule first.")?;
    let target =
        dialog::target(session).ok_or("Open Conditional Formatting Rules Manager first.")?;
    let watch = session
        .local::<Reading>()
        .0
        .get_untracked()
        .ok_or("The rules are still loading.")?;
    let Live::Ready(answer) = session.read(watch) else {
        return Err("The rules are still loading.".into());
    };
    if answer.stamp.workbook != target.workbook || answer.stamp.model != target.revision {
        return Err("The workbook changed. Reopen Conditional Formatting Rules Manager.".into());
    }
    let rule = answer
        .body
        .into_iter()
        .find(|rule| rule.source_index == index)
        .ok_or("Select a current rule.")?;
    let editable = match rule.kind.as_str() {
        "expression" | "cellIs" => matches!(rule.formulas.len(), 1 | 2),
        "top10" | "aboveAverage" | "duplicateValues" | "uniqueValues" => rule.formulas.is_empty(),
        _ => false,
    };
    if !editable {
        return Err("This rule's condition cannot be edited yet (dc-971p).".into());
    }
    session.local::<Editing>().0.set(Some((target, rule)));
    if let Err(error) = session.command(EDIT) {
        clear_edit(session);
        return Err(session.command_error(&error));
    }
    Ok(())
}

/// A rule whose condition has no formula: only its range and format can be edited.
const NO_OPERANDS: &str = "no-operands";

const FORMAT: [FieldId; 8] = [FILL, FONT_COLOR, FONT_STYLE, UNDERLINE, STRIKE, BORDER, BORDER_COLOR, NUMBER];

fn show_format(state: &mut State, format: &ConditionalRuleFormat) {
    let look = &format.look;
    let digits = |[red, green, blue]: [u8; 3]| format!("{red:02X}{green:02X}{blue:02X}");
    state.set_choice(FILL, format.fill_rgb.clone().unwrap_or_else(|| "auto".into()));
    state.set_choice(FONT_COLOR, look.font_rgb.map_or_else(|| "auto".into(), digits));
    // The file can state one of the two alone; the list then shows the other as off.
    let style = (look.bold.is_some() || look.italic.is_some())
        .then_some((look.bold == Some(true), look.italic == Some(true)));
    show(state, FONT_STYLE, STYLES, style);
    show(state, UNDERLINE, UNDERLINES, look.underline);
    state.set_flag(STRIKE, look.strikethrough);
    show(state, BORDER, LINES, look.outline.map(|stroke| stroke.line));
    state.set_choice(BORDER_COLOR, match look.outline.map(|stroke| stroke.color) {
        Some(FormatColor::Rgb(rgb)) => digits(rgb),
        _ => "auto".into(),
    });
    state.set_text(NUMBER, look.number_format.clone().unwrap_or_default());
}

fn fill(state: &State) -> Option<String> {
    state.choice(FILL).filter(|color| *color != "auto").map(str::to_owned)
}

fn edit_target(session: Session) -> Result<Target, String> {
    session.local::<Editing>().0.with_untracked(|editing| {
        editing
            .as_ref()
            .map(|(target, _)| target.clone())
            .ok_or_else(|| "Choose a rule in Rules Manager.".into())
    })
}

fn edit_spec(_: &Target) -> Spec {
    Spec {
        id: EDIT_RULE_DIALOG.id,
        title: EDIT_RULE_DIALOG.label,
        accept: "OK",
        tabs: vec![Tab {
            id: "rule",
            label: "Rule",
            fields: vec![
                Field::new(
                    FORMULA,
                    "&Formula or value",
                    Kind::Edit { max_length: 8192 },
                ).picks(Picks::Formula),
                Field::new(SECOND, "S&econd value", Kind::Edit { max_length: 8192 }).picks(Picks::Formula),
                Field::new(APPLIES, "&Applies to", Kind::Edit { max_length: 8192 }).picks(Picks::Reference),
                Field::new(STOP, "&Stop If True", Kind::Check),
            ],
        }, Tab {
            id: "rule-format",
            label: "Format",
            fields: std::iter::once(Field::new(FILL, "Fi&ll color", Kind::Color { automatic: "No Color" }))
                .chain(format_fields()).collect(),
        }],
    }
}

fn read_edit(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let Some((_, rule)) = session.local::<Editing>().0.get_untracked() else {
        return Live::Idle;
    };
    if rule.formulas.is_empty() {
        state.set_choice(KIND, NO_OPERANDS);
    }
    let mut formulas = rule.formulas.iter();
    if let Some(first) = formulas.next() {
        state.set_text(FORMULA, format!("={}", first.trim_start_matches('=')));
    }
    if let Some(second) = formulas.next() {
        state.set_choice(KIND, "two-operands");
        state.set_text(SECOND, format!("={}", second.trim_start_matches('=')));
    }
    let applies = rule
        .areas
        .iter()
        .filter_map(|area| area.area())
        .map(address::local_area)
        .collect::<Vec<_>>()
        .join(" ");
    state.set_text(APPLIES, applies);
    state.set_text(SOURCE, rule.source_index.to_string());
    state.set_flag(STOP, rule.stop_if_true);
    show_format(state, &rule.format);
    Live::Ready(())
}

fn clear_edit(session: Session) {
    session.local::<Editing>().0.set(None);
}

fn edit_rule(state: &State, target: &Target) -> Result<Commit, String> {
    let format = FORMAT.iter().any(|field| state.changed(field));
    if !format && ![FORMULA, SECOND, APPLIES, STOP].iter().any(|field| state.changed(field)) {
        return Ok(Commit::Nothing);
    }
    let source_index = state
        .text(SOURCE)
        .parse()
        .map_err(|_| "Select a current rule.")?;
    let mut formulas = Vec::new();
    if state.choice(KIND) != Some(NO_OPERANDS) {
        formulas.push(state.text(FORMULA).trim().trim_start_matches('='));
    }
    if state.choice(KIND) == Some("two-operands") {
        formulas.push(state.text(SECOND).trim().trim_start_matches('='));
    }
    if formulas.iter().any(|formula| formula.trim().is_empty()) {
        return Err("Enter a formula or value for this rule.".into());
    }
    let applies_to = state.text(APPLIES).trim().trim_start_matches('=');
    if applies_to.trim().is_empty() {
        return Err("Enter the worksheet ranges for this rule.".into());
    }
    let edit = ConditionalRuleEdit {
        source_index,
        applies_to: applies_to.into(),
        formulas: formulas.into_iter().map(str::to_owned).collect(),
        stop_if_true: state.flag(STOP) == Some(true),
        format: format.then(|| Box::new(ConditionalRuleFormat { fill_rgb: fill(state), look: chosen_look(state) })),
    };
    Ok(Commit::Edit(target.batch(
        "Conditional Formatting",
        ModelChange::EditConditionalRule {
            sheet: target.sheet,
            edit: Box::new(edit),
        },
    )))
}

fn new_rule_spec(_: &Target) -> Spec {
    Spec {
        id: NEW_RULE_DIALOG.id,
        title: NEW_RULE_DIALOG.label,
        accept: "OK",
        tabs: vec![Tab {
            id: "new-rule",
            label: "Rule",
            fields: vec![
                Field::new(
                    KIND,
                    "&Rule type",
                    Kind::Options(vec![
                        Choice::new("all", "Format all cells based on their values"),
                        Choice::new(
                            "formula",
                            "Use a formula to determine which cells to format",
                        ),
                        Choice::new("value", "Format only cells that contain a matching value"),
                        Choice::new("ranked", "Format only top or bottom ranked values"),
                        Choice::new("average", "Format only values that are above or below average"),
                        Choice::new("repeated", "Format only unique or duplicate values"),
                    ]),
                ),
                Field::new(
                    OPERATOR,
                    "&Comparison",
                    Kind::DropDown(names(COMPARISONS)),
                ),
                Field::new(
                    FORMULA,
                    "&Formula or value",
                    Kind::Edit { max_length: 8192 },
                ).picks(Picks::Formula),
                Field::new(SECOND, "&Second value", Kind::Edit { max_length: 8192 }).picks(Picks::Formula),
                Field::new(SIDE, "Ran&k", Kind::DropDown(Choice::plain(&["Top", "Bottom"]))),
                Field::new(COUNT, "&How many", Kind::Spin { min: 1, max: 1000 }),
                Field::new(PERCENT, "% of the selecte&d range", Kind::Check),
                Field::new(AVERAGE, "&Values that are", Kind::DropDown(names(AVERAGES))),
                Field::new(REPEATED, "&Values that are", Kind::DropDown(Choice::plain(&["Duplicate", "Unique"]))),
                Field::new(LOOK, "F&ormat style", Kind::DropDown(Choice::plain(&LOOKS))),
                Field::new(LOW, "&Minimum", points(&["Lowest value"])).in_group("Lowest"),
                Field::new(BAR_LOW, "&Minimum", points(&[AUTOMATIC, "Lowest value"])).in_group("Lowest"),
                Field::new(LOW_VALUE, "V&alue", Kind::Edit { max_length: 40 }).picks(Picks::Formula).in_group("Lowest"),
                Field::new(LOW_COLOR, "Color", Kind::Color { automatic: "White" }).in_group("Lowest"),
                Field::new(MIDDLE, "Mid&point", Kind::DropDown(Choice::plain(&[NUMBER_AT, PERCENT_AT, PERCENTILE_AT]))).in_group("Middle"),
                Field::new(MIDDLE_VALUE, "Val&ue", Kind::Edit { max_length: 40 }).picks(Picks::Formula).in_group("Middle"),
                Field::new(MIDDLE_COLOR, "Color", Kind::Color { automatic: "White" }).in_group("Middle"),
                Field::new(HIGH, "Ma&ximum", points(&["Highest value"])).in_group("Highest"),
                Field::new(BAR_HIGH, "Ma&ximum", points(&[AUTOMATIC, "Highest value"])).in_group("Highest"),
                Field::new(HIGH_VALUE, "Valu&e", Kind::Edit { max_length: 40 }).picks(Picks::Formula).in_group("Highest"),
                Field::new(HIGH_COLOR, "Color", Kind::Color { automatic: "White" }).in_group("Highest"),
                Field::new(BAR_COLOR, "&Bar color", Kind::Color { automatic: "White" }),
                Field::new(BAR_FILL, "Bar &fill", Kind::DropDown(names(BAR_FILLS))),
                Field::new(ICONS, "&Icon style", Kind::DropDown(
                    ICON_SETS.iter().map(|(name, label)| Choice::new(*name, *label)).collect())),
                Field::new(REVERSE, "Reverse icon or&der", Kind::Check),
                Field::new(ALONE, "Sho&w bar or icon only", Kind::Check),
                Field::new(
                    FILL,
                    "Fi&ll color",
                    Kind::Color {
                        automatic: "No Color",
                    },
                ),
                Field::new(STOP, "S&top If True", Kind::Check),
            ],
        }, Tab { id: "new-rule-format", label: "Format", fields: format_fields() }],
    }
}

fn format_fields() -> Vec<Field> {
    vec![
                Field::new(FONT_COLOR, "Font &color", Kind::Color { automatic: UNCHANGED }).in_group("Font"),
                Field::new(FONT_STYLE, "F&ont style", Kind::DropDown(names(STYLES))).in_group("Font"),
                Field::new(UNDERLINE, "&Underline", Kind::DropDown(names(UNDERLINES))).in_group("Font"),
                Field::new(STRIKE, "Stri&kethrough", Kind::Check).in_group("Font"),
                Field::new(BORDER, "Outline of each cell, &line", Kind::DropDown(names(LINES))).in_group("Border"),
                Field::new(BORDER_COLOR, "Border colo&r", Kind::Color { automatic: "Automatic" }).in_group("Border"),
                Field::new(NUMBER, "Number format code (e&mpty keeps the cell's)", Kind::Edit { max_length: 255 }).in_group("Number"),
    ]
}

fn new_rule_defaults(_: Session, _: &Target, state: &mut State) -> Live<()> {
    state.set_choice(KIND, "formula");
    state.set_choice(OPERATOR, "Greater than");
    state.set_choice(FILL, "FFC7CE");
    state.set_choice(SIDE, "Top");
    // Excel's own starting colors: white to orange, red to green, and the blue bar.
    for (field, choice) in [
        (LOOK, LOOKS[0]), (LOW, "Lowest value"), (MIDDLE, PERCENTILE_AT), (HIGH, "Highest value"),
        (LOW_COLOR, "FF7128"), (MIDDLE_COLOR, "FFEB84"), (HIGH_COLOR, "FFEF9C"), (BAR_COLOR, "638EC6"),
        (BAR_LOW, AUTOMATIC), (BAR_HIGH, AUTOMATIC), (BAR_FILL, BAR_FILLS[0].0), (ICONS, ICON_SETS[0].0),
    ] {
        state.set_choice(field, choice);
    }
    state.set_text(MIDDLE_VALUE, "50");
    state.set_text(LOW_VALUE, "0");
    state.set_text(HIGH_VALUE, "100");
    state.set_flag(REVERSE, false);
    state.set_flag(ALONE, false);
    state.set_text(COUNT, "10");
    state.set_choice(AVERAGE, "Above");
    state.set_choice(REPEATED, "Duplicate");
    for field in [FONT_STYLE, BORDER, UNDERLINE] {
        state.set_choice(field, UNCHANGED);
    }
    for field in [FONT_COLOR, BORDER_COLOR] {
        state.set_choice(field, "auto");
    }
    for field in [PERCENT, STRIKE] {
        state.set_flag(field, false);
    }
    Live::Ready(())
}

fn comparison(state: &State) -> Option<ConditionalComparison> {
    picked(state, OPERATOR, COMPARISONS)
}

fn takes_second(comparison: ConditionalComparison) -> bool {
    matches!(
        comparison,
        ConditionalComparison::Between | ConditionalComparison::NotBetween
    )
}

fn new_rule_shown(state: &State, field: FieldId) -> bool {
    let all = |looks: &[&str]| state.choice(KIND) == Some("all") && state.choice(LOOK).is_some_and(|look| looks.contains(&look));
    // The two ends of a color scale and of a data bar have lists of their own, and one field for the number.
    let takes_number = |scale, bar| {
        let end = if all(&LOOKS[2..3]) { bar } else { scale };
        all(&LOOKS[..3]) && matches!(state.choice(end), Some(NUMBER_AT | PERCENT_AT | PERCENTILE_AT))
    };
    match field {
        OPERATOR => state.choice(KIND) == Some("value"),
        SECOND => {
            state.choice(KIND) == Some("value") && comparison(state).is_some_and(takes_second)
        }
        FORMULA => matches!(state.choice(KIND), Some("value" | "formula")),
        SIDE | COUNT | PERCENT => state.choice(KIND) == Some("ranked"),
        AVERAGE => state.choice(KIND) == Some("average"),
        REPEATED => state.choice(KIND) == Some("repeated"),
        LOOK => all(&LOOKS),
        LOW | HIGH => all(&LOOKS[..2]),
        BAR_LOW | BAR_HIGH => all(&LOOKS[2..3]),
        LOW_VALUE => takes_number(LOW, BAR_LOW),
        HIGH_VALUE => takes_number(HIGH, BAR_HIGH),
        LOW_COLOR | HIGH_COLOR => all(&LOOKS[..2]),
        MIDDLE | MIDDLE_VALUE | MIDDLE_COLOR => all(&LOOKS[1..2]),
        BAR_COLOR | BAR_FILL => all(&LOOKS[2..3]),
        ICONS | REVERSE => all(&LOOKS[3..]),
        ALONE => all(&LOOKS[2..]),
        // A scale, bar or icon is the whole format, and Excel never stops at such a rule.
        FILL | STOP | FONT_COLOR | FONT_STYLE | UNDERLINE | STRIKE | BORDER | BORDER_COLOR | NUMBER => {
            state.choice(KIND) != Some("all")
        }
        _ => true,
    }
}

fn rgb(state: &State, field: FieldId) -> Option<[u8; 3]> {
    let digits = state.choice(field).filter(|digits| digits.len() == 6)?;
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([red, green, blue])
}

fn chosen_look(state: &State) -> ConditionalLook {
    let style = picked(state, FONT_STYLE, STYLES).flatten();
    let code = state.text(NUMBER).trim();
    ConditionalLook {
        font_rgb: rgb(state, FONT_COLOR),
        bold: style.map(|(bold, _)| bold),
        italic: style.map(|(_, italic)| italic),
        underline: picked(state, UNDERLINE, UNDERLINES).flatten(),
        strikethrough: state.flag(STRIKE) == Some(true),
        number_format: (!code.is_empty()).then(|| code.to_owned()),
        outline: picked(state, BORDER, LINES).flatten().map(|line| EdgeStroke {
            line,
            color: rgb(state, BORDER_COLOR).map_or(FormatColor::Automatic, FormatColor::Rgb),
        }),
    }
}

fn new_rule_test(state: &State) -> Result<ConditionalTest, String> {
    match state.choice(KIND) {
        Some("all") => return new_visual_test(state),
        Some("ranked") => {
            let percent = state.flag(PERCENT) == Some(true);
            let most = if percent { 100 } else { 1000 };
            let count = state.number(COUNT).filter(|count| (1..=most).contains(count))
                .ok_or_else(|| format!("Enter a whole number from 1 to {most}."))?;
            return Ok(ConditionalTest::Ranked { bottom: state.choice(SIDE) == Some("Bottom"), count: count as u32, percent });
        }
        Some("average") => {
            let (below, or_equal, deviations) = picked(state, AVERAGE, AVERAGES).ok_or("Choose which values to format.")?;
            return Ok(ConditionalTest::Average { below, or_equal, deviations });
        }
        Some("repeated") => return Ok(ConditionalTest::Repeated { unique: state.choice(REPEATED) == Some("Unique") }),
        _ => {}
    }
    let first = state.text(FORMULA).trim();
    if first.trim_start_matches('=').trim().is_empty() {
        return Err("Enter a formula or value for this rule.".into());
    }
    if state.choice(KIND) != Some("value") {
        return Ok(ConditionalTest::Formula(first.into()));
    }
    let comparison = comparison(state).ok_or("Choose a comparison.")?;
    let second = if takes_second(comparison) {
        let value = state.text(SECOND).trim();
        if value.trim_start_matches('=').trim().is_empty() {
            return Err("Enter the second value for this comparison.".into());
        }
        Some(value.into())
    } else {
        None
    };
    Ok(ConditionalTest::CellValue { comparison, first: first.into(), second })
}

fn new_rule(state: &State, target: &Target) -> Result<Commit, String> {
    let test = new_rule_test(state)?;
    let rule = NewConditionalRule {
        areas: target.areas.clone(),
        test,
        fill_rgb: fill(state),
        look: chosen_look(state),
        stop_if_true: state.flag(STOP) == Some(true),
    };
    Ok(Commit::Edit(target.batch(
        "Conditional Formatting",
        ModelChange::AddConditionalRule {
            sheet: target.sheet,
            rule: Box::new(rule),
        },
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Revision, WorkbookId};

    fn target() -> Target {
        let at = Key(0, 1, 1, 1);
        Target { workbook: WorkbookId(1), revision: Revision(4), sheet: Sheet(0, 1), areas: vec![Area(at, at)], active: at }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_rule_type_shows_its_own_fields_and_gives_its_condition() {
        let mut state = State::new(new_rule_spec(&target()), [
            (COUNT, Value::Text("10".into())),
            (FORMULA, Value::Text("=A1>1".into())),
        ]);
        let conditions = [FORMULA, OPERATOR, SECOND, SIDE, COUNT, PERCENT, AVERAGE, REPEATED];
        let mut shown = |kind: &str| {
            state.set_choice(KIND, kind);
            let fields: Vec<_> = conditions.into_iter().filter(|field| new_rule_shown(&state, field)).collect();
            fields
        };
        assert_eq!(shown("formula"), [FORMULA]);
        assert_eq!(shown("value"), [FORMULA, OPERATOR]);
        assert_eq!(shown("average"), [AVERAGE]);
        assert_eq!(shown("repeated"), [REPEATED]);
        assert_eq!(shown("ranked"), [SIDE, COUNT, PERCENT]);

        state.set_choice(SIDE, "Bottom");
        assert_eq!(new_rule_test(&state), Ok(ConditionalTest::Ranked { bottom: true, count: 10, percent: false }));
        state.set_text(COUNT, "200");
        state.set_flag(PERCENT, true);
        assert_eq!(new_rule_test(&state), Err("Enter a whole number from 1 to 100.".into()));
        state.set_choice(KIND, "average");
        state.set_choice(AVERAGE, "2 std dev below");
        assert_eq!(new_rule_test(&state), Ok(ConditionalTest::Average { below: true, or_equal: false, deviations: 2 }));
        state.set_choice(KIND, "repeated");
        state.set_choice(REPEATED, "Unique");
        assert_eq!(new_rule_test(&state), Ok(ConditionalTest::Repeated { unique: true }));

        state.set_choice(KIND, "all");
        for (field, choice) in [(LOOK, "Data Bar"), (BAR_LOW, AUTOMATIC), (BAR_HIGH, "Highest value"), (BAR_COLOR, "638EC6")] {
            state.set_choice(field, choice);
        }
        for (choice, fill) in BAR_FILLS {
            state.set_choice(BAR_FILL, *choice);
            assert_eq!(new_rule_test(&state), Ok(ConditionalTest::DataBar {
                low: ScaleValue::Automatic, high: ScaleValue::Highest, rgb: [0x63, 0x8E, 0xC6], bar_only: false, fill: Some(*fill),
            }));
        }

        state.set_choice(KIND, "all");
        for (field, choice) in [(LOOK, LOOKS[1]), (LOW, "Lowest value"), (MIDDLE, PERCENT_AT), (HIGH, NUMBER_AT),
            (LOW_COLOR, "F8696B"), (MIDDLE_COLOR, "FFEB84"), (HIGH_COLOR, "63BE7B")] {
            state.set_choice(field, choice);
        }
        state.set_text(MIDDLE_VALUE, "120");
        state.set_text(HIGH_VALUE, "9.5");
        assert_eq!(new_rule_test(&state), Err("Enter a percentage from 0 to 100.".into()));
        state.set_text(MIDDLE_VALUE, "40");
        assert_eq!(new_rule_test(&state), Ok(ConditionalTest::ColorScale { points: vec![
            (ScaleValue::Lowest, [0xF8, 0x69, 0x6B]), (ScaleValue::Percent(40.), [0xFF, 0xEB, 0x84]),
            (ScaleValue::Number(9.5), [0x63, 0xBE, 0x7B]),
        ] }));
        assert!(!new_rule_shown(&state, LOW_VALUE) && new_rule_shown(&state, HIGH_VALUE) && !new_rule_shown(&state, FILL));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_format_left_alone_changes_nothing_and_a_chosen_one_is_stated() {
        let mut state = State::new(new_rule_spec(&target()), [
            (FONT_STYLE, Value::Choice(Some(UNCHANGED.into()))),
            (BORDER, Value::Choice(Some(UNCHANGED.into()))),
            (FONT_COLOR, Value::Choice(Some("auto".into()))),
        ]);
        assert_eq!(chosen_look(&state), ConditionalLook::default());
        state.set_choice(FONT_STYLE, "Italic");
        state.set_choice(FONT_COLOR, "9C0006");
        state.set_choice(BORDER, "Dashed");
        state.set_text(NUMBER, " 0.0% ");
        assert_eq!(chosen_look(&state), ConditionalLook {
            font_rgb: Some([0x9C, 0, 6]),
            bold: Some(false),
            italic: Some(true),
            number_format: Some("0.0%".into()),
            outline: Some(EdgeStroke { line: BorderLine::Dashed, color: FormatColor::Automatic }),
            ..Default::default()
        });

        // Edit Rule shows a stored format as the same choices.
        let format = ConditionalRuleFormat { fill_rgb: Some("FFC7CE".into()), look: chosen_look(&state) };
        let mut shown = State::new(edit_spec(&target()), []);
        show_format(&mut shown, &format);
        assert_eq!((fill(&shown), chosen_look(&shown)), (format.fill_rgb, format.look));
    }
}
