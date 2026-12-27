//! The small dialogs of Conditional Formatting's Highlight Cells Rules and Top/Bottom Rules: one condition and
//! one of Excel's ready formats. The New Formatting Rule dialog has every other condition and format.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{
    BorderLine, ConditionalComparison, ConditionalLook, ConditionalTest, DatePeriod, EdgeStroke, FormatColor, ModelChange,
    NewConditionalRule,
};

const VALUE: FieldId = "highlight.value";
const SECOND: FieldId = "highlight.second";
const COUNT: FieldId = "highlight.count";
const WHICH: FieldId = "highlight.which";
const FORMAT: FieldId = "highlight.format";

/// What a dialog asks for besides the format.
#[derive(Clone, Copy)]
enum Ask {
    Value(ConditionalComparison),
    Text,
    Date,
    Repeated,
    Ranked { bottom: bool, percent: bool },
    Average { below: bool },
}

struct Highlight {
    id: &'static str,
    command: &'static str,
    title: &'static str,
    ask: Ask,
}

const HIGHLIGHTS: [Highlight; 13] = {
    const fn new(id: &'static str, command: &'static str, title: &'static str, ask: Ask) -> Highlight {
        Highlight { id, command, title, ask }
    }
    use ConditionalComparison::{Between, Equal, GreaterThan, LessThan};
    [
        new("highlight-greater-than", "classic.highlight-greater-than", "Greater Than", Ask::Value(GreaterThan)),
        new("highlight-less-than", "classic.highlight-less-than", "Less Than", Ask::Value(LessThan)),
        new("highlight-between", "classic.highlight-between", "Between", Ask::Value(Between)),
        new("highlight-equal-to", "classic.highlight-equal-to", "Equal To", Ask::Value(Equal)),
        new("highlight-text", "classic.highlight-text", "Text That Contains", Ask::Text),
        new("highlight-date", "classic.highlight-date", "A Date Occurring", Ask::Date),
        new("highlight-duplicates", "classic.highlight-duplicates", "Duplicate Values", Ask::Repeated),
        new("highlight-top-items", "classic.highlight-top-items", "Top 10 Items", Ask::Ranked { bottom: false, percent: false }),
        new("highlight-top-percent", "classic.highlight-top-percent", "Top 10%", Ask::Ranked { bottom: false, percent: true }),
        new("highlight-bottom-items", "classic.highlight-bottom-items", "Bottom 10 Items", Ask::Ranked { bottom: true, percent: false }),
        new("highlight-bottom-percent", "classic.highlight-bottom-percent", "Bottom 10%", Ask::Ranked { bottom: true, percent: true }),
        new("highlight-above-average", "classic.highlight-above-average", "Above Average", Ask::Average { below: false }),
        new("highlight-below-average", "classic.highlight-below-average", "Below Average", Ask::Average { below: true }),
    ]
};

/// One dialog for each entry of [`HIGHLIGHTS`].
pub static FAMILIES: [Family; 13] = [
    family::<0>(), family::<1>(), family::<2>(), family::<3>(), family::<4>(), family::<5>(), family::<6>(),
    family::<7>(), family::<8>(), family::<9>(), family::<10>(), family::<11>(), family::<12>(),
];

const fn family<const N: usize>() -> Family {
    Family {
        id: HIGHLIGHTS[N].id,
        command: HIGHLIGHTS[N].command,
        label: HIGHLIGHTS[N].title,
        chords: &[],
        when: "mode:ready && writable",
        target: Target::selection,
        spec: |_| spec(&HIGHLIGHTS[N]),
        begin: Family::no_read,
        poll: defaults,
        end: Family::no_end,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        act: Family::no_act,
        commit: |state, target| commit(HIGHLIGHTS[N].ask, state, target),
        done: Family::no_done,
        modal: true,
    }
}

const PERIODS: [(&str, DatePeriod); 10] = [
    ("Yesterday", DatePeriod::Yesterday),
    ("Today", DatePeriod::Today),
    ("Tomorrow", DatePeriod::Tomorrow),
    ("In the last 7 days", DatePeriod::Last7Days),
    ("Last week", DatePeriod::LastWeek),
    ("This week", DatePeriod::ThisWeek),
    ("Next week", DatePeriod::NextWeek),
    ("Last month", DatePeriod::LastMonth),
    ("This month", DatePeriod::ThisMonth),
    ("Next month", DatePeriod::NextMonth),
];

/// A ready format: its fill, its text color and whether it draws a border instead.
struct Ready {
    label: &'static str,
    fill: Option<&'static str>,
    text: Option<[u8; 3]>,
    border: Option<[u8; 3]>,
}

const DARK_RED: [u8; 3] = [0x9C, 0x00, 0x06];
const FORMATS: [Ready; 6] = [
    Ready { label: "Light Red Fill with Dark Red Text", fill: Some("FFC7CE"), text: Some(DARK_RED), border: None },
    Ready { label: "Yellow Fill with Dark Yellow Text", fill: Some("FFEB9C"), text: Some([0x9C, 0x57, 0x00]), border: None },
    Ready { label: "Green Fill with Dark Green Text", fill: Some("C6EFCE"), text: Some([0x00, 0x61, 0x00]), border: None },
    Ready { label: "Light Red Fill", fill: Some("FFC7CE"), text: None, border: None },
    Ready { label: "Red Text", fill: None, text: Some(DARK_RED), border: None },
    Ready { label: "Red Border", fill: None, text: None, border: Some(DARK_RED) },
];

fn labels<T>(list: &[T], label: fn(&T) -> &'static str) -> Vec<Choice> {
    list.iter().map(|entry| Choice::new(label(entry), label(entry))).collect()
}

fn spec(highlight: &Highlight) -> Spec {
    let edit = Kind::Edit { max_length: 8192 };
    let mut fields = match highlight.ask {
        Ask::Value(ConditionalComparison::Between) => vec![
            Field::new(VALUE, "&Format cells that are between", edit.clone()).picks(Picks::Formula),
            Field::new(SECOND, "&And", edit).picks(Picks::Formula),
        ],
        Ask::Value(comparison) => vec![Field::new(VALUE, match comparison {
            ConditionalComparison::GreaterThan => "&Format cells that are greater than",
            ConditionalComparison::LessThan => "&Format cells that are less than",
            _ => "&Format cells that are equal to",
        }, edit).picks(Picks::Formula)],
        Ask::Text => vec![Field::new(VALUE, "&Format cells that contain the text", edit).picks(Picks::Formula)],
        Ask::Date => vec![Field::new(WHICH, "&Format cells that contain a date occurring", Kind::DropDown(labels(&PERIODS, |period| period.0)))],
        Ask::Repeated => vec![Field::new(WHICH, "&Format cells that contain", Kind::DropDown(Choice::plain(&["Duplicate", "Unique"])))],
        Ask::Ranked { bottom, percent } => vec![Field::new(COUNT, match (bottom, percent) {
            (false, false) => "&Format cells that rank in the top",
            (false, true) => "&Format cells that rank in the top %",
            (true, false) => "&Format cells that rank in the bottom",
            (true, true) => "&Format cells that rank in the bottom %",
        }, Kind::Spin { min: 1, max: most(percent) })],
        Ask::Average { .. } => Vec::new(),
    };
    fields.push(Field::new(FORMAT, match highlight.ask {
        Ask::Average { below: false } => "Format cells that are above average &with",
        Ask::Average { below: true } => "Format cells that are below average &with",
        _ => "&With",
    }, Kind::DropDown(labels(&FORMATS, |format| format.label))));
    Spec {
        id: highlight.id,
        title: highlight.title,
        accept: "OK",
        tabs: vec![Tab { id: "highlight", label: "Rule", fields }],
    }
}

const fn most(percent: bool) -> i32 {
    if percent { 100 } else { 1000 }
}

fn defaults(_: Session, _: &Target, state: &mut State) -> Live<()> {
    state.set_choice(FORMAT, FORMATS[0].label);
    if state.field(COUNT).is_some() {
        state.set_text(COUNT, "10");
    }
    if let Some(first) = state.list_choices(WHICH).first().map(|choice| choice.value.clone()) {
        state.set_choice(WHICH, first);
    }
    Live::Ready(())
}

fn test(ask: Ask, state: &State) -> Result<ConditionalTest, String> {
    let entered = |field, what: &str| match state.text(field).trim() {
        text if text.trim_start_matches('=').trim().is_empty() => Err(format!("Enter {what}.")),
        text => Ok(text.to_owned()),
    };
    Ok(match ask {
        Ask::Value(comparison) => ConditionalTest::CellValue {
            comparison,
            first: entered(VALUE, "a value or a formula")?,
            second: match comparison {
                ConditionalComparison::Between => Some(entered(SECOND, "the second value")?),
                _ => None,
            },
        },
        // The spaces of a text count.
        Ask::Text if state.text(VALUE).is_empty() => return Err("Enter the text to look for.".into()),
        Ask::Text => ConditionalTest::Contains(state.text(VALUE).into()),
        Ask::Date => {
            let chosen = state.choice(WHICH);
            let (_, period) = PERIODS.iter().find(|(label, _)| Some(*label) == chosen).ok_or("Choose a period.")?;
            ConditionalTest::Dates(*period)
        }
        Ask::Repeated => ConditionalTest::Repeated { unique: state.choice(WHICH) == Some("Unique") },
        Ask::Ranked { bottom, percent } => {
            let count = state.number(COUNT).filter(|count| (1..=most(percent)).contains(count))
                .ok_or_else(|| format!("Enter a whole number from 1 to {}.", most(percent)))?;
            ConditionalTest::Ranked { bottom, count: count as u32, percent }
        }
        Ask::Average { below } => ConditionalTest::Average { below, or_equal: false, deviations: 0 },
    })
}

fn commit(ask: Ask, state: &State, target: &Target) -> Result<Commit, String> {
    let test = test(ask, state)?;
    let chosen = state.choice(FORMAT);
    let format = FORMATS.iter().find(|format| Some(format.label) == chosen).ok_or("Choose a format.")?;
    let rule = NewConditionalRule {
        areas: target.areas.clone(),
        test,
        fill_rgb: format.fill.map(str::to_owned),
        look: ConditionalLook {
            font_rgb: format.text,
            outline: format.border.map(|rgb| EdgeStroke { line: BorderLine::Thin, color: FormatColor::Rgb(rgb) }),
            ..Default::default()
        },
        stop_if_true: false,
    };
    Ok(Commit::Edit(target.batch(
        "Conditional Formatting",
        ModelChange::AddConditionalRule { sheet: target.sheet, rule: Box::new(rule) },
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::Value;

    fn state(id: &str, values: &[(FieldId, &str)]) -> (Ask, State) {
        let highlight = HIGHLIGHTS.iter().find(|highlight| highlight.id == id).unwrap();
        let values = values.iter().map(|(field, value)| (*field, match *field {
            WHICH | FORMAT => Value::Choice(Some((*value).into())),
            _ => Value::Text((*value).into()),
        }));
        (highlight.ask, State::new(spec(highlight), values))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__each_highlight_dialog_gives_its_condition_or_says_what_is_missing() {
        let read = |id, values: &[(FieldId, &str)]| {
            let (ask, state) = state(id, values);
            test(ask, &state)
        };
        assert_eq!(read("highlight-between", &[(VALUE, "3"), (SECOND, "=B1")]), Ok(ConditionalTest::CellValue {
            comparison: ConditionalComparison::Between, first: "3".into(), second: Some("=B1".into()),
        }));
        assert_eq!(read("highlight-between", &[(VALUE, "3")]), Err("Enter the second value.".into()));
        assert_eq!(read("highlight-greater-than", &[(VALUE, " = ")]), Err("Enter a value or a formula.".into()));
        assert_eq!(read("highlight-text", &[(VALUE, " a")]), Ok(ConditionalTest::Contains(" a".into())));
        assert_eq!(read("highlight-text", &[]), Err("Enter the text to look for.".into()));
        assert_eq!(read("highlight-date", &[(WHICH, "Next week")]), Ok(ConditionalTest::Dates(DatePeriod::NextWeek)));
        assert_eq!(read("highlight-duplicates", &[(WHICH, "Unique")]), Ok(ConditionalTest::Repeated { unique: true }));
        assert_eq!(read("highlight-bottom-percent", &[(COUNT, "25")]), Ok(ConditionalTest::Ranked { bottom: true, count: 25, percent: true }));
        assert_eq!(read("highlight-bottom-percent", &[(COUNT, "250")]), Err("Enter a whole number from 1 to 100.".into()));
        assert_eq!(read("highlight-below-average", &[]), Ok(ConditionalTest::Average { below: true, or_equal: false, deviations: 0 }));
    }
}
