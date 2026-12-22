//! The Rules Manager and New Formatting Rule use the shared Classic dialog frame.

use crate::dialog::{
    self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value,
};
use crate::{Live, Session};
use calc_skin::{
    BorderLine, ConditionalComparison, ConditionalLook, EdgeStroke, FormatColor, ConditionalRuleEdit, ConditionalRuleSummary, ConditionalTest,
    ModelChange, NewConditionalRule, address, query,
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

fn names<T>(list: &[(&'static str, T)]) -> Vec<Choice> {
    list.iter().map(|(name, _)| Choice::new(*name, *name)).collect()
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
    custom: Family::no_custom,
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
    custom: Family::no_custom,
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
    shown: |state, field| field != SECOND || state.choice(KIND) == Some("two-operands"),
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: Family::no_custom,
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
    if !matches!(rule.kind.as_str(), "expression" | "cellIs")
        || !matches!(rule.formulas.len(), 1 | 2)
    {
        return Err("This rule's condition cannot be edited yet (dc-971p).".into());
    }
    session.local::<Editing>().0.set(Some((target, rule)));
    if let Err(error) = session.command(EDIT) {
        clear_edit(session);
        return Err(session.command_error(&error));
    }
    Ok(())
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
                ),
                Field::new(SECOND, "S&econd value", Kind::Edit { max_length: 8192 }),
                Field::new(APPLIES, "&Applies to", Kind::Edit { max_length: 8192 }),
                Field::new(STOP, "&Stop If True", Kind::Check),
            ],
        }],
    }
}

fn read_edit(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let Some((_, rule)) = session.local::<Editing>().0.get_untracked() else {
        return Live::Idle;
    };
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
    Live::Ready(())
}

fn clear_edit(session: Session) {
    session.local::<Editing>().0.set(None);
}

fn edit_rule(state: &State, target: &Target) -> Result<Commit, String> {
    if ![FORMULA, SECOND, APPLIES, STOP]
        .iter()
        .any(|field| state.changed(field))
    {
        return Ok(Commit::Nothing);
    }
    let source_index = state
        .text(SOURCE)
        .parse()
        .map_err(|_| "Select a current rule.")?;
    let mut formulas = vec![state.text(FORMULA).trim().trim_start_matches('=')];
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
                ),
                Field::new(SECOND, "&Second value", Kind::Edit { max_length: 8192 }),
                Field::new(SIDE, "Ran&k", Kind::DropDown(Choice::plain(&["Top", "Bottom"]))),
                Field::new(COUNT, "&How many", Kind::Spin { min: 1, max: 1000 }),
                Field::new(PERCENT, "% of the selecte&d range", Kind::Check),
                Field::new(AVERAGE, "&Values that are", Kind::DropDown(names(AVERAGES))),
                Field::new(REPEATED, "&Values that are", Kind::DropDown(Choice::plain(&["Duplicate", "Unique"]))),
                Field::new(
                    FILL,
                    "Fi&ll color",
                    Kind::Color {
                        automatic: "No Color",
                    },
                ),
                Field::new(STOP, "S&top If True", Kind::Check),
            ],
        }, Tab {
            id: "new-rule-format",
            label: "Format",
            fields: vec![
                Field::new(FONT_COLOR, "Font &color", Kind::Color { automatic: UNCHANGED }).in_group("Font"),
                Field::new(FONT_STYLE, "F&ont style", Kind::DropDown(names(STYLES))).in_group("Font"),
                Field::new(UNDERLINE, "&Underline", Kind::Check).in_group("Font"),
                Field::new(STRIKE, "Stri&kethrough", Kind::Check).in_group("Font"),
                Field::new(BORDER, "Outline of each cell, &line", Kind::DropDown(names(LINES))).in_group("Border"),
                Field::new(BORDER_COLOR, "Border colo&r", Kind::Color { automatic: "Automatic" }).in_group("Border"),
                Field::new(NUMBER, "Number format code (e&mpty keeps the cell's)", Kind::Edit { max_length: 255 }).in_group("Number"),
            ],
        }],
    }
}

fn new_rule_defaults(_: Session, _: &Target, state: &mut State) -> Live<()> {
    state.set_choice(KIND, "formula");
    state.set_choice(OPERATOR, "Greater than");
    state.set_choice(FILL, "FFC7CE");
    state.set_choice(SIDE, "Top");
    state.set_text(COUNT, "10");
    state.set_choice(AVERAGE, "Above");
    state.set_choice(REPEATED, "Duplicate");
    for field in [FONT_STYLE, BORDER] {
        state.set_choice(field, UNCHANGED);
    }
    for field in [FONT_COLOR, BORDER_COLOR] {
        state.set_choice(field, "auto");
    }
    for field in [PERCENT, UNDERLINE, STRIKE] {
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
    match field {
        OPERATOR => state.choice(KIND) == Some("value"),
        SECOND => {
            state.choice(KIND) == Some("value") && comparison(state).is_some_and(takes_second)
        }
        FORMULA => matches!(state.choice(KIND), Some("value" | "formula")),
        SIDE | COUNT | PERCENT => state.choice(KIND) == Some("ranked"),
        AVERAGE => state.choice(KIND) == Some("average"),
        REPEATED => state.choice(KIND) == Some("repeated"),
        _ => true,
    }
}

fn rgb(state: &State, field: FieldId) -> Option<[u8; 3]> {
    let digits = state.choice(field).filter(|digits| digits.len() == 6)?;
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([red, green, blue])
}

fn new_rule_look(state: &State) -> ConditionalLook {
    let style = picked(state, FONT_STYLE, STYLES).flatten();
    let code = state.text(NUMBER).trim();
    ConditionalLook {
        font_rgb: rgb(state, FONT_COLOR),
        bold: style.map(|(bold, _)| bold),
        italic: style.map(|(_, italic)| italic),
        underline: state.flag(UNDERLINE) == Some(true),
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
    let fill_rgb = state
        .choice(FILL)
        .filter(|color| *color != "auto")
        .map(str::to_owned);
    let rule = NewConditionalRule {
        areas: target.areas.clone(),
        test,
        fill_rgb,
        look: new_rule_look(state),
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
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_format_left_alone_changes_nothing_and_a_chosen_one_is_stated() {
        let mut state = State::new(new_rule_spec(&target()), [
            (FONT_STYLE, Value::Choice(Some(UNCHANGED.into()))),
            (BORDER, Value::Choice(Some(UNCHANGED.into()))),
            (FONT_COLOR, Value::Choice(Some("auto".into()))),
        ]);
        assert_eq!(new_rule_look(&state), ConditionalLook::default());
        state.set_choice(FONT_STYLE, "Italic");
        state.set_choice(FONT_COLOR, "9C0006");
        state.set_choice(BORDER, "Dashed");
        state.set_text(NUMBER, " 0.0% ");
        assert_eq!(new_rule_look(&state), ConditionalLook {
            font_rgb: Some([0x9C, 0, 6]),
            bold: Some(false),
            italic: Some(true),
            number_format: Some("0.0%".into()),
            outline: Some(EdgeStroke { line: BorderLine::Dashed, color: FormatColor::Automatic }),
            ..Default::default()
        });
    }
}
