//! The menu of a filter arrow: what it shows, and the filters it sets on a column.

use crate::query::QueryWork;
use calc_host::{ColumnContent, FilterCriteria, FilterOperator, FilterPredicate, HostState, value::CellKey};
use calc_skin::{
    CellFilter, CellIcon, ChosenColor, ColumnFilter, FilterColor, FilterCondition, FilterContent, FilterPeriod, FilterTest, Refusal, grid::Key, query,
};

pub(crate) fn choices(host: &HostState, at: CellKey, meter: &mut QueryWork) -> Result<query::ColumnFilterChoices, Refusal> {
    let menu = calc_host::filter_menu(host, at).map_err(|reason| Refusal::Excel { reason })?;
    let colors = |colors: Vec<(Option<String>, CellKey)>| -> Vec<FilterColor> {
        colors.into_iter().map(|(color, at)| FilterColor { color, at: Key::of(at) }).collect()
    };
    let color = match &menu.criteria {
        Some(FilterCriteria::Color { cell_color, .. }) => {
            Some(ChosenColor { by: if *cell_color { CellFilter::Fill } else { CellFilter::Font }, color: menu.color.clone() })
        }
        _ => None,
    };
    let icon = match &menu.criteria {
        Some(FilterCriteria::Icon { set, index }) => menu.icons.iter().position(|(icon, _)| match (icon, index) {
            (Some((shown, at)), Some(index)) => shown == set && *at == *index as usize,
            (icon, None) => icon.is_none(),
            (None, Some(_)) => false,
        }),
        _ => None,
    };
    let answer = query::ColumnFilterChoices {
        dates: if menu.values.iter().all(|value| value.date.is_empty()) {
            Vec::new()
        } else {
            menu.values.iter().map(|value| value.date.clone()).collect()
        },
        icons: menu.icons.into_iter().map(|(icon, at)| {
            (icon.map(|(set, index)| CellIcon { set, index: index as u8 }), Key::of(at))
        }).collect(),
        icon: icon.map(|icon| icon as u32),
        // A label is sent only where a cell shows its value in another way.
        labels: if menu.values.iter().all(|value| value.label == value.text) {
            Vec::new()
        } else {
            menu.values.iter().map(|value| value.label.clone()).collect()
        },
        values: menu.values.into_iter().map(|value| (value.text, value.chosen)).collect(),
        blank: menu.blank,
        name: menu.name,
        content: content(menu.content),
        fills: colors(menu.fills),
        fonts: colors(menu.fonts),
        colors_unread: menu.colors_unread,
        filtered: menu.criteria.is_some(),
        color,
        current: menu.criteria.as_ref().and_then(|criteria| shown(host, at, criteria)),
    };
    meter.charge_bytes(&answer)?;
    Ok(answer)
}

/// The filter a column has, where the menu can state it.
fn shown(host: &HostState, at: CellKey, criteria: &FilterCriteria) -> Option<ColumnFilter> {
    Some(match criteria {
        FilterCriteria::Custom { and, predicates } => ColumnFilter::Custom {
            and: *and,
            conditions: predicates.iter().map(|predicate| condition(host, at, predicate)).collect(),
        },
        FilterCriteria::Top { top, percent, value } => {
            ColumnFilter::Ranked { bottom: !top, percent: *percent, count: value.parse::<f64>().ok()? as u16 }
        }
        FilterCriteria::Average { above, .. } => ColumnFilter::Average { below: !above },
        FilterCriteria::Calendar { period, .. } => ColumnFilter::Period(periods().find(|(_, name)| name == period)?.0),
        _ => return None,
    })
}

fn condition(host: &HostState, at: CellKey, predicate: &FilterPredicate) -> FilterCondition {
    let test = match predicate.operator {
        FilterOperator::Equal | FilterOperator::NotEqual => {
            let not = predicate.operator == FilterOperator::NotEqual;
            let value = predicate.value.as_str();
            let ends = value.strip_prefix('*').filter(|rest| !rest.is_empty());
            // `~*` is a star of the text itself.
            let open = |text: &str| text.strip_suffix('*').filter(|rest| !rest.is_empty() && !rest.ends_with('~')).map(str::to_owned);
            let (tests, value) = if let Some(inner) = ends.and_then(open) {
                ((FilterTest::Contains, FilterTest::NotContains), inner)
            } else if let Some(rest) = ends {
                ((FilterTest::EndsWith, FilterTest::NotEndsWith), rest.to_owned())
            } else if let Some(start) = open(value) {
                ((FilterTest::BeginsWith, FilterTest::NotBeginsWith), start)
            } else {
                ((FilterTest::Equal, FilterTest::NotEqual), calc_host::shown_filter_operand(host, at, value))
            };
            return FilterCondition { test: if not { tests.1 } else { tests.0 }, value };
        }
        FilterOperator::Less => FilterTest::LessThan,
        FilterOperator::LessEqual => FilterTest::LessThanOrEqual,
        FilterOperator::Greater => FilterTest::GreaterThan,
        FilterOperator::GreaterEqual => FilterTest::GreaterThanOrEqual,
    };
    FilterCondition { test, value: calc_host::shown_filter_operand(host, at, &predicate.value) }
}

pub(crate) fn criteria(host: &HostState, filter: &ColumnFilter) -> Result<FilterCriteria, Refusal> {
    let invalid = |reason: &str| Refusal::Invalid { reason: reason.into() };
    Ok(match filter {
        ColumnFilter::Custom { and, conditions } => {
            if !(1..=2).contains(&conditions.len()) {
                return Err(invalid("A custom filter has one or two conditions."));
            }
            if conditions.iter().any(|condition| condition.value.chars().count() > 255) {
                return Err(invalid("A filter condition holds at most 255 characters."));
            }
            FilterCriteria::Custom { and: *and, predicates: conditions.iter().map(|condition| predicate(host, condition)).collect() }
        }
        ColumnFilter::Ranked { bottom, percent, count } => {
            if !(1..=if *percent { 100 } else { 500 }).contains(count) {
                return Err(invalid("Enter a number between 1 and 500, or a percentage between 1 and 100."));
            }
            FilterCriteria::Top { top: !bottom, percent: *percent, value: count.to_string() }
        }
        ColumnFilter::Average { below } => FilterCriteria::Average { above: !below, val: None },
        ColumnFilter::Period(period) => FilterCriteria::Calendar {
            period: periods().find(|(known, _)| known == period).ok_or_else(|| invalid("This date period is unknown."))?.1.into(),
            val: None,
            max_val: None,
        },
    })
}

fn predicate(host: &HostState, condition: &FilterCondition) -> FilterPredicate {
    let value = condition.value.as_str();
    let (operator, value) = match condition.test {
        FilterTest::Equal => (FilterOperator::Equal, calc_host::filter_operand(host, value)),
        FilterTest::NotEqual => (FilterOperator::NotEqual, calc_host::filter_operand(host, value)),
        FilterTest::GreaterThan => (FilterOperator::Greater, calc_host::filter_operand(host, value)),
        FilterTest::GreaterThanOrEqual => (FilterOperator::GreaterEqual, calc_host::filter_operand(host, value)),
        FilterTest::LessThan => (FilterOperator::Less, calc_host::filter_operand(host, value)),
        FilterTest::LessThanOrEqual => (FilterOperator::LessEqual, calc_host::filter_operand(host, value)),
        FilterTest::BeginsWith => (FilterOperator::Equal, format!("{value}*")),
        FilterTest::NotBeginsWith => (FilterOperator::NotEqual, format!("{value}*")),
        FilterTest::EndsWith => (FilterOperator::Equal, format!("*{value}")),
        FilterTest::NotEndsWith => (FilterOperator::NotEqual, format!("*{value}")),
        FilterTest::Contains => (FilterOperator::Equal, format!("*{value}*")),
        FilterTest::NotContains => (FilterOperator::NotEqual, format!("*{value}*")),
    };
    FilterPredicate { operator, value }
}

/// Every date period with its name in a file.
pub(crate) fn periods() -> impl Iterator<Item = (FilterPeriod, String)> {
    use FilterPeriod::{Day, InMonth, InQuarter, Month, Quarter, Week, Year, YearToDate};
    [(Day(-1), "yesterday"), (Day(0), "today"), (Day(1), "tomorrow"), (YearToDate, "yearToDate")]
        .into_iter()
        .map(|(period, name)| (period, name.to_owned()))
        .chain([(-1, "last"), (0, "this"), (1, "next")].into_iter().flat_map(|(shift, word)| {
            [(Week(shift), "Week"), (Month(shift), "Month"), (Quarter(shift), "Quarter"), (Year(shift), "Year")]
                .map(|(period, unit)| (period, format!("{word}{unit}")))
        }))
        .chain((1..=4).map(|quarter| (InQuarter(quarter), format!("Q{quarter}"))))
        .chain((1..=12).map(|month| (InMonth(month), format!("M{month}"))))
}

pub(crate) fn content(content: ColumnContent) -> FilterContent {
    match content {
        ColumnContent::Text => FilterContent::Text,
        ColumnContent::Number => FilterContent::Number,
        ColumnContent::Date => FilterContent::Date,
    }
}
