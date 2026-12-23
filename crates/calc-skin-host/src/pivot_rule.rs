//! The filters of a PivotTable's field, between the contract and the host.
use crate::column_filter::periods;
use calc_skin::{PivotRule, PivotTest as Test, PivotTop};

const TESTS: [(Test, calc_host::PivotTest); 14] = [
    (Test::Equal, calc_host::PivotTest::Equal),
    (Test::NotEqual, calc_host::PivotTest::NotEqual),
    (Test::BeginsWith, calc_host::PivotTest::Begins),
    (Test::NotBeginsWith, calc_host::PivotTest::NotBegins),
    (Test::EndsWith, calc_host::PivotTest::Ends),
    (Test::NotEndsWith, calc_host::PivotTest::NotEnds),
    (Test::Contains, calc_host::PivotTest::Contains),
    (Test::NotContains, calc_host::PivotTest::NotContains),
    (Test::GreaterThan, calc_host::PivotTest::Greater),
    (Test::GreaterThanOrEqual, calc_host::PivotTest::GreaterOrEqual),
    (Test::LessThan, calc_host::PivotTest::Less),
    (Test::LessThanOrEqual, calc_host::PivotTest::LessOrEqual),
    (Test::Between, calc_host::PivotTest::Between),
    (Test::NotBetween, calc_host::PivotTest::NotBetween),
];

const TOPS: [(PivotTop, calc_host::PivotTop); 3] = [
    (PivotTop::Items, calc_host::PivotTop::Items),
    (PivotTop::Percent, calc_host::PivotTop::Percent),
    (PivotTop::Sum, calc_host::PivotTop::Sum),
];

fn condition(test: Test, operand: &str, upper: &Option<String>) -> calc_host::PivotCondition {
    let test = TESTS.iter().find(|(ours, _)| *ours == test).expect("every test is listed").1;
    calc_host::PivotCondition { test, operand: operand.into(), upper: upper.clone(), whole_days: false }
}

pub(crate) fn to_host(rule: &PivotRule) -> calc_host::PivotRule {
    match rule {
        PivotRule::Label { test, text, upper } => calc_host::PivotRule::Label(condition(*test, text, upper)),
        PivotRule::Date { test, date, upper, whole_days } => {
            calc_host::PivotRule::Date(calc_host::PivotCondition { whole_days: *whole_days, ..condition(*test, date, upper) })
        }
        // A period nobody knows gets a name no PivotTable takes.
        PivotRule::Period(period) => calc_host::PivotRule::Period(
            periods().find(|(known, _)| known == period).map(|(_, name)| name).unwrap_or_default(),
        ),
        PivotRule::Value { measure, test, number, upper } => {
            calc_host::PivotRule::Value { measure: *measure, condition: condition(*test, number, upper) }
        }
        PivotRule::Top { measure, by, smallest, amount } => calc_host::PivotRule::Top {
            measure: *measure,
            by: TOPS.iter().find(|(ours, _)| ours == by).expect("every kind is listed").1,
            smallest: *smallest,
            amount: amount.clone(),
        },
    }
}

/// `shown` writes a number of the file the way the person's region does.
pub(crate) fn from_host(rule: calc_host::PivotRule, shown: impl Fn(&str) -> String) -> PivotRule {
    let test = |test| TESTS.iter().find(|(_, theirs)| *theirs == test).expect("every test is listed").0;
    match rule {
        calc_host::PivotRule::Label(condition) => {
            PivotRule::Label { test: test(condition.test), text: condition.operand, upper: condition.upper }
        }
        calc_host::PivotRule::Date(condition) => {
            PivotRule::Date {
                test: test(condition.test), date: condition.operand, upper: condition.upper, whole_days: condition.whole_days,
            }
        }
        calc_host::PivotRule::Period(name) => {
            PivotRule::Period(periods().find(|(_, known)| *known == name).expect("every period is listed").0)
        }
        calc_host::PivotRule::Value { measure, condition } => PivotRule::Value {
            measure,
            test: test(condition.test),
            number: shown(&condition.operand),
            upper: condition.upper.as_deref().map(shown),
        },
        calc_host::PivotRule::Top { measure, by, smallest, amount } => PivotRule::Top {
            measure,
            by: TOPS.iter().find(|(_, theirs)| *theirs == by).expect("every kind is listed").0,
            smallest,
            amount: shown(&amount),
        },
    }
}
