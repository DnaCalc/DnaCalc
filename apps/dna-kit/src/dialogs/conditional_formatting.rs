//! The Rules Manager and New Formatting Rule use the shared Classic dialog frame.

use crate::dialog::{
    self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value,
};
use crate::{Live, Session};
use calc_skin::{
    ConditionalComparison, ConditionalRuleSummary, ConditionalTest, ModelChange,
    NewConditionalRule, address, query,
};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

pub const MANAGE: &str = "classic.conditional-rules-manager";
pub const NEW: &str = "classic.conditional-new-rule";

const RULES: FieldId = "conditional.rules";
const NEW_RULE: FieldId = "conditional.new-rule";
const MOVE_UP: FieldId = "conditional.move-up";
const MOVE_DOWN: FieldId = "conditional.move-down";
const DELETE_RULE: FieldId = "conditional.delete-rule";
const KIND: FieldId = "conditional.kind";
const OPERATOR: FieldId = "conditional.operator";
const FORMULA: FieldId = "conditional.formula";
const SECOND: FieldId = "conditional.second";
const FILL: FieldId = "conditional.fill";
const STOP: FieldId = "conditional.stop-if-true";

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
    format!("{kind} {formulas} · {applies}{stop}")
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
        DELETE_RULE => selected_rule(state).is_some(),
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
    if field == NEW_RULE {
        if state.list_changed(RULES) {
            dialog::say(
                session,
                "Click OK to save the pending rule changes before adding a rule.".into(),
            );
            return;
        }
        dialog::close(session);
        let _ = session.command(NEW);
    }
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
                    ]),
                ),
                Field::new(
                    OPERATOR,
                    "&Comparison",
                    Kind::DropDown(
                        COMPARISONS
                            .iter()
                            .map(|(label, _)| Choice::new(*label, *label))
                            .collect(),
                    ),
                ),
                Field::new(
                    FORMULA,
                    "&Formula or value",
                    Kind::Edit { max_length: 8192 },
                ),
                Field::new(SECOND, "&Second value", Kind::Edit { max_length: 8192 }),
                Field::new(
                    FILL,
                    "Fi&ll color",
                    Kind::Color {
                        automatic: "No Color",
                    },
                ),
                Field::new(STOP, "&Stop If True", Kind::Check),
            ],
        }],
    }
}

fn new_rule_defaults(_: Session, _: &Target, state: &mut State) -> Live<()> {
    state.set_choice(KIND, "formula");
    state.set_choice(OPERATOR, "Greater than");
    state.set_choice(FILL, "FFC7CE");
    Live::Ready(())
}

fn comparison(state: &State) -> Option<ConditionalComparison> {
    let choice = state.choice(OPERATOR)?;
    COMPARISONS
        .iter()
        .find(|(label, _)| *label == choice)
        .map(|(_, comparison)| *comparison)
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
        _ => true,
    }
}

fn new_rule(state: &State, target: &Target) -> Result<Commit, String> {
    let first = state.text(FORMULA).trim();
    if first.trim_start_matches('=').trim().is_empty() {
        return Err("Enter a formula or value for this rule.".into());
    }
    let test = if state.choice(KIND) == Some("value") {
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
        ConditionalTest::CellValue {
            comparison,
            first: first.into(),
            second,
        }
    } else {
        ConditionalTest::Formula(first.into())
    };
    let fill_rgb = state
        .choice(FILL)
        .filter(|color| *color != "auto")
        .map(str::to_owned);
    let rule = NewConditionalRule {
        areas: target.areas.clone(),
        test,
        fill_rgb,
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
