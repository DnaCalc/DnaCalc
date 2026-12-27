//! Data Validation: Settings, Input Message and Error Alert, as Excel's dialog has them.
//!
//! The dialog opens on the rule that covers exactly the selected range and commits the whole
//! rule as one `ModelChange::SetValidationRule`. Clear All returns every box to the state of
//! cells with no rule; OK then removes the rule.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{ModelChange, ValidationAlert, ValidationAllow, ValidationOperator, ValidationRule, query};
use leptos::prelude::*;

pub const OPEN: &str = "classic.data-validation";

pub static FAMILY: Family = Family {
    id: "data-validation",
    command: OPEN,
    label: "Data Validation",
    chords: &[],
    when: "mode:ready && writable",
    target: one_area,
    spec,
    begin,
    poll,
    end,
    enabled,
    shown,
    changed: Family::unlinked,
    press,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

const ALLOW: [(ValidationAllow, &str, &str); 8] = [
    (ValidationAllow::AnyValue, "any", "Any value"),
    (ValidationAllow::WholeNumber, "whole", "Whole number"),
    (ValidationAllow::Decimal, "decimal", "Decimal"),
    (ValidationAllow::List, "list", "List"),
    (ValidationAllow::Date, "date", "Date"),
    (ValidationAllow::Time, "time", "Time"),
    (ValidationAllow::TextLength, "text-length", "Text length"),
    (ValidationAllow::Custom, "custom", "Custom"),
];

const DATA: [(ValidationOperator, &str, &str); 8] = [
    (ValidationOperator::Between, "between", "between"),
    (ValidationOperator::NotBetween, "not-between", "not between"),
    (ValidationOperator::EqualTo, "equal", "equal to"),
    (ValidationOperator::NotEqualTo, "not-equal", "not equal to"),
    (ValidationOperator::GreaterThan, "greater", "greater than"),
    (ValidationOperator::LessThan, "less", "less than"),
    (ValidationOperator::GreaterThanOrEqualTo, "greater-or-equal", "greater than or equal to"),
    (ValidationOperator::LessThanOrEqualTo, "less-or-equal", "less than or equal to"),
];

const STYLE: [(ValidationAlert, &str, &str); 3] = [
    (ValidationAlert::Stop, "stop", "Stop"),
    (ValidationAlert::Warning, "warning", "Warning"),
    (ValidationAlert::Information, "information", "Information"),
];

/// The boxes of the Settings tab that hold the rule's first formula, by what Excel calls each.
const FIRST: [FieldId; 7] = ["dv.minimum", "dv.value", "dv.start-date", "dv.start-time", "dv.date", "dv.source", "dv.formula"];
/// The boxes that hold its second.
const SECOND: [FieldId; 3] = ["dv.maximum", "dv.end-date", "dv.end-time"];

fn named<T: Copy>(table: &[(T, &'static str, &'static str)]) -> Vec<Choice> {
    table.iter().map(|(_, value, label)| Choice::new(*value, *label)).collect()
}

fn spec(_: &Target) -> Spec {
    let text = |id, label, most| Field::new(id, label, Kind::Edit { max_length: most });
    Spec {
        id: "data-validation",
        title: "Data Validation",
        accept: "OK",
        tabs: vec![
            Tab {
                id: "settings",
                label: "Settings",
                fields: vec![
                    Field::new("dv.allow", "&Allow:", Kind::DropDown(named(&ALLOW))).in_group("Validation criteria"),
                    Field::new("dv.ignore-blank", "Ignore &blank", Kind::Check).in_group("Validation criteria"),
                    Field::new("dv.dropdown", "&In-cell dropdown", Kind::Check).in_group("Validation criteria"),
                    Field::new("dv.data", "&Data:", Kind::DropDown(named(&DATA))).in_group("Validation criteria"),
                    text("dv.minimum", "&Minimum:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.maximum", "Ma&ximum:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.value", "&Value:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.start-date", "&Start date:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.end-date", "E&nd date:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.start-time", "&Start time:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.end-time", "E&nd time:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.date", "Da&te:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.source", "&Source:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    text("dv.formula", "&Formula:", 255).picks(Picks::Formula).in_group("Validation criteria"),
                    Field::new("dv.clear", "&Clear All", Kind::Button),
                ],
            },
            Tab {
                id: "input-message",
                label: "Input Message",
                fields: vec![
                    Field::new("dv.show-input", "&Show input message when cell is selected", Kind::Check),
                    text("dv.input-title", "&Title:", 32).in_group("When cell is selected, show this input message"),
                    text("dv.input-message", "&Input message:", 255).in_group("When cell is selected, show this input message"),
                ],
            },
            Tab {
                id: "error-alert",
                label: "Error Alert",
                fields: vec![
                    Field::new("dv.show-error", "&Show error alert after invalid data is entered", Kind::Check),
                    Field::new("dv.style", "St&yle:", Kind::DropDown(named(&STYLE)))
                        .in_group("When user enters invalid data, show this error alert"),
                    text("dv.error-title", "&Title:", 32).in_group("When user enters invalid data, show this error alert"),
                    text("dv.error-message", "&Error message:", 225)
                        .in_group("When user enters invalid data, show this error alert"),
                ],
            },
        ],
    }
}

/// Excel validates one range at a time: several areas get its "multiple selections" refusal.
fn one_area(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("This action won't work on multiple selections.".into());
    }
    Ok(target)
}

#[derive(Clone, Copy, Default)]
struct Reading {
    watch: RwSignal<Option<dna_skin_runtime::client::Watch<query::ValidationRuleFor>>>,
}

fn begin(session: Session, target: &Target) {
    end(session);
    let watch = session.watch(query::ValidationRuleFor { selected: target.areas[0] });
    session.local::<Reading>().watch.set(Some(watch));
}

fn end(session: Session) {
    let reading = session.local::<Reading>();
    if let Some(watch) = reading.watch.get_untracked() {
        session.unwatch(watch);
    }
    reading.watch.set(None);
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Reading>().watch.get() else {
        return Live::Idle;
    };
    match session.read(watch) {
        Live::Ready(answer) if answer.stamp.workbook == target.workbook && answer.stamp.model == target.revision => {
            fill(state, &answer.body);
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn allow(state: &State) -> ValidationAllow {
    let chosen = state.choice("dv.allow");
    ALLOW.iter().find(|(_, value, _)| Some(*value) == chosen).map_or(ValidationAllow::AnyValue, |(allow, ..)| *allow)
}

fn operator(state: &State) -> ValidationOperator {
    let chosen = state.choice("dv.data");
    DATA.iter().find(|(_, value, _)| Some(*value) == chosen).map_or(ValidationOperator::Between, |(operator, ..)| *operator)
}

/// The boxes Excel shows for an Allow and a Data choice: the first formula's and the second's.
fn boxes(allow: ValidationAllow, operator: ValidationOperator) -> (Option<FieldId>, Option<FieldId>) {
    let two = operator.takes_two();
    match allow {
        ValidationAllow::AnyValue => (None, None),
        ValidationAllow::List => (Some("dv.source"), None),
        ValidationAllow::Custom => (Some("dv.formula"), None),
        ValidationAllow::Date if two => (Some("dv.start-date"), Some("dv.end-date")),
        ValidationAllow::Date => (Some("dv.date"), None),
        ValidationAllow::Time if two => (Some("dv.start-time"), Some("dv.end-time")),
        ValidationAllow::WholeNumber | ValidationAllow::Decimal | ValidationAllow::TextLength if two => {
            (Some("dv.minimum"), Some("dv.maximum"))
        }
        ValidationAllow::Time | ValidationAllow::WholeNumber | ValidationAllow::Decimal | ValidationAllow::TextLength => {
            (Some("dv.value"), None)
        }
    }
}

/// The value a table gives an item in its drop-down; the first entry's when it has none.
fn name_of<T: Copy + PartialEq>(table: &[(T, &'static str, &'static str)], item: T) -> &'static str {
    table.iter().find(|(known, ..)| *known == item).map_or(table[0].1, |(_, value, _)| *value)
}

fn fill(state: &mut State, rule: &ValidationRule) {
    state.set_choice("dv.allow", name_of(&ALLOW, rule.allow));
    state.set_choice("dv.data", name_of(&DATA, rule.operator));
    state.set_flag("dv.ignore-blank", rule.ignore_blank);
    state.set_flag("dv.dropdown", rule.in_cell_dropdown);
    for id in FIRST.into_iter().chain(SECOND) {
        state.set_text(id, "");
    }
    let (first, second) = boxes(rule.allow, rule.operator);
    if let Some(first) = first {
        state.set_text(first, rule.first.clone());
    }
    if let Some(second) = second {
        state.set_text(second, rule.second.clone());
    }
    state.set_flag("dv.show-input", rule.show_input_message);
    state.set_text("dv.input-title", rule.input_title.clone());
    state.set_text("dv.input-message", rule.input_message.clone());
    state.set_flag("dv.show-error", rule.show_error_alert);
    state.set_choice("dv.style", name_of(&STYLE, rule.error_style));
    state.set_text("dv.error-title", rule.error_title.clone());
    state.set_text("dv.error-message", rule.error_message.clone());
}

fn shown(state: &State, id: FieldId) -> bool {
    let (first, second) = boxes(allow(state), operator(state));
    if FIRST.contains(&id) {
        return first == Some(id);
    }
    if SECOND.contains(&id) {
        return second == Some(id);
    }
    match id {
        "dv.dropdown" => allow(state) == ValidationAllow::List,
        "dv.data" => !matches!(allow(state), ValidationAllow::AnyValue | ValidationAllow::List | ValidationAllow::Custom),
        _ => true,
    }
}

fn enabled(state: &State, id: FieldId) -> bool {
    match id {
        "dv.ignore-blank" => allow(state) != ValidationAllow::AnyValue,
        "dv.input-title" | "dv.input-message" => state.flag("dv.show-input") == Some(true),
        "dv.style" | "dv.error-title" | "dv.error-message" => state.flag("dv.show-error") == Some(true),
        _ => true,
    }
}

fn press(state: &mut State, id: FieldId) {
    // Clear All: every box as over cells with no rule. The dialog stays open.
    if id == "dv.clear" {
        fill(state, &ValidationRule::default());
    }
}

/// The rule the dialog holds.
pub fn rule(state: &State) -> ValidationRule {
    let (allow, operator) = (allow(state), operator(state));
    let (first, second) = boxes(allow, operator);
    ValidationRule {
        allow,
        operator,
        first: first.map(|id| state.text(id).trim().to_owned()).unwrap_or_default(),
        second: second.map(|id| state.text(id).trim().to_owned()).unwrap_or_default(),
        ignore_blank: state.flag("dv.ignore-blank") == Some(true),
        in_cell_dropdown: state.flag("dv.dropdown") == Some(true),
        show_input_message: state.flag("dv.show-input") == Some(true),
        input_title: state.text("dv.input-title").to_owned(),
        input_message: state.text("dv.input-message").to_owned(),
        show_error_alert: state.flag("dv.show-error") == Some(true),
        error_style: STYLE
            .iter()
            .find(|(_, value, _)| Some(*value) == state.choice("dv.style"))
            .map_or(ValidationAlert::Stop, |(style, ..)| *style),
        error_title: state.text("dv.error-title").to_owned(),
        error_message: state.text("dv.error-message").to_owned(),
    }
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let changed = state
        .spec
        .tabs
        .iter()
        .flat_map(|tab| &tab.fields)
        .any(|field| state.changed(field.id));
    if !changed {
        return Ok(Commit::Nothing);
    }
    let rule = rule(state);
    // Excel's own texts for a rule that lacks its limits.
    let missing = match (boxes(rule.allow, rule.operator), rule.first.is_empty(), rule.second.is_empty()) {
        ((Some("dv.source"), _), true, _) => Some("You must enter a Source."),
        ((Some("dv.formula"), _), true, _) => Some("You must enter a Formula."),
        ((Some(_), Some(_)), first, second) if first || second => Some("You must enter both a Maximum and Minimum."),
        ((Some(_), None), true, _) => Some("You must enter a Value."),
        _ => None,
    };
    if let Some(message) = missing {
        return Err(message.into());
    }
    Ok(Commit::Edit(target.batch("Data Validation", ModelChange::SetValidationRule {
        selected: target.areas[0],
        rule: Box::new(rule),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    fn target() -> Target {
        Target {
            workbook: WorkbookId(1),
            revision: Revision(5),
            sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 2, 2), Key(0, 1, 9, 2))],
            active: Key(0, 1, 2, 2),
        }
    }

    fn opened(rule: &ValidationRule) -> State {
        let mut state = State::new(spec(&target()), []);
        fill(&mut state, rule);
        state.settle();
        state
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_dialog_has_excels_three_tabs_and_opens_on_any_value() {
        let state = opened(&ValidationRule::default());
        let tabs: Vec<_> = state.spec.tabs.iter().map(|tab| tab.label).collect();
        assert_eq!(tabs, ["Settings", "Input Message", "Error Alert"]);
        assert_eq!((state.choice("dv.allow"), state.choice("dv.data"), state.choice("dv.style")), (Some("any"), Some("between"), Some("stop")));
        assert_eq!((state.flag("dv.ignore-blank"), state.flag("dv.show-input"), state.flag("dv.show-error")), (Some(true), Some(true), Some(true)));
        // Any value shows no Data box and no limits, and greys Ignore blank.
        for id in ["dv.data", "dv.dropdown", "dv.minimum", "dv.maximum", "dv.source", "dv.formula", "dv.value"] {
            assert!(!shown(&state, id), "{id}");
        }
        assert!(!enabled(&state, "dv.ignore-blank"));
        assert_eq!(commit(&state, &target()), Ok(Commit::Nothing));
        assert_eq!(rule(&state), ValidationRule::default());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn allow_and_data_choose_the_boxes_and_ok_commits_the_whole_rule() {
        let mut state = opened(&ValidationRule::default());
        state.set_choice("dv.allow", "whole");
        assert!(shown(&state, "dv.data") && shown(&state, "dv.minimum") && shown(&state, "dv.maximum") && !shown(&state, "dv.value"));
        assert_eq!(commit(&state, &target()), Err("You must enter both a Maximum and Minimum.".into()));
        state.set_text("dv.minimum", "1");
        state.set_text("dv.maximum", "=B1*2");
        state.set_text("dv.input-title", "Quantity");
        state.set_choice("dv.style", "warning");
        state.set_text("dv.error-message", "Check the quantity.");
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert_eq!(batch.changes, vec![Change::Model(ModelChange::SetValidationRule {
            selected: target().areas[0],
            rule: Box::new(ValidationRule {
                allow: ValidationAllow::WholeNumber,
                first: "1".into(),
                second: "=B1*2".into(),
                input_title: "Quantity".into(),
                error_style: ValidationAlert::Warning,
                error_message: "Check the quantity.".into(),
                ..ValidationRule::default()
            }),
        })]);
        // One limit for the other operators.
        state.set_choice("dv.data", "greater");
        assert!(shown(&state, "dv.value") && !shown(&state, "dv.minimum"));
        assert_eq!(commit(&state, &target()), Err("You must enter a Value.".into()));
        // A list has a Source and the in-cell drop-down; a custom rule a Formula.
        state.set_choice("dv.allow", "list");
        assert!(shown(&state, "dv.source") && shown(&state, "dv.dropdown") && !shown(&state, "dv.data"));
        assert_eq!(commit(&state, &target()), Err("You must enter a Source.".into()));
        state.set_text("dv.source", " Red,Green,Blue ");
        assert_eq!(rule(&state).first, "Red,Green,Blue");
        state.set_choice("dv.allow", "custom");
        assert_eq!(commit(&state, &target()), Err("You must enter a Formula.".into()));
        state.set_choice("dv.allow", "date");
        state.set_choice("dv.data", "between");
        assert!(shown(&state, "dv.start-date") && shown(&state, "dv.end-date"));
        state.set_choice("dv.allow", "time");
        assert!(shown(&state, "dv.start-time") && shown(&state, "dv.end-time"));
        // Unticking a Show box greys its message boxes.
        state.set_flag("dv.show-error", false);
        assert!(!enabled(&state, "dv.style") && !enabled(&state, "dv.error-message") && enabled(&state, "dv.input-title"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_rule_opens_in_its_boxes_and_clear_all_returns_them_to_no_rule() {
        let existing = ValidationRule {
            allow: ValidationAllow::List,
            first: "Red,Green".into(),
            in_cell_dropdown: false,
            input_message: "Pick a colour".into(),
            error_style: ValidationAlert::Information,
            ..ValidationRule::default()
        };
        let mut state = opened(&existing);
        assert_eq!((state.choice("dv.allow"), state.text("dv.source"), state.flag("dv.dropdown")), (Some("list"), "Red,Green", Some(false)));
        assert_eq!((state.text("dv.input-message"), state.choice("dv.style")), ("Pick a colour", Some("information")));
        assert_eq!(rule(&state), existing);
        assert_eq!(commit(&state, &target()), Ok(Commit::Nothing));
        press(&mut state, "dv.clear");
        assert_eq!(rule(&state), ValidationRule::default());
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("clearing is an edit") };
        assert_eq!(batch.label.as_deref(), Some("Data Validation"));
        assert_eq!(batch.base, Some(Revision(5)));
    }
}
