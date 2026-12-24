//! Which function to visit next: the much used, those whose code has changed, those not visited for long, and
//! those whose relatives have just shown a difference.

use super::store::Visit;
use smart_fuzz::hash64;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What the queue knows of a function (`docs/fuzz/order.tsv`).
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub usage: f64,
    pub family: String,
    /// The file its code is in, from the repository's root.
    pub source: String,
}

pub fn read_order(root: &Path) -> Result<BTreeMap<String, Known>, String> {
    let path = root.join("docs/fuzz/order.tsv");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = text.lines().filter(|line| !line.starts_with('#')).map(|line| line.split('\t').collect::<Vec<_>>());
    let head = lines.next().unwrap_or_default();
    let at = |name: &str| head.iter().position(|h| *h == name).ok_or(format!("{}: no column {name}", path.display()));
    let (function, usage, family, source) = (at("function")?, at("usage_score")?, at("family")?, at("kernel_file")?);
    let field = |row: &[&str], at: usize| row.get(at).copied().unwrap_or_default().to_owned();
    Ok(lines
        .map(|row| {
            let known = Known {
                usage: field(&row, usage).parse().unwrap_or(0.0),
                family: field(&row, family),
                source: field(&row, source),
            };
            (field(&row, function), known)
        })
        .collect())
}

/// How much a function is worth a visit. `hours` is the time since its last visit, None when there was none.
fn worth(known: &Known, hours: Option<f64>, changed: bool, relatives: usize, last: Option<&Visit>) -> f64 {
    let waited = match hours {
        None => 30.0,
        Some(hours) => (hours / 24.0).min(30.0),
    };
    let taught = 1.0 + relatives.min(8) as f64 / 2.0;
    // Behaviour of our code that Excel has not agreed on is work left.
    let left = last.map_or(1.0, |v| 0.3 + v.seen.saturating_sub(v.settled) as f64 / v.seen.max(1) as f64);
    (1.0 + known.usage) * waited * taught * left * if changed { 20.0 } else { 1.0 }
}

/// The functions of `all` in the order they are worth a visit. `sources` gives the present text of a file.
pub fn order(
    all: &[String],
    known: &BTreeMap<String, Known>,
    visits: &[Visit],
    now: &str,
    source: impl Fn(&str) -> String,
) -> Vec<String> {
    let last: BTreeMap<&str, &Visit> = visits.iter().map(|visit| (visit.function.as_str(), visit)).collect();
    let nobody = Known::default();
    let of = |function: &str| known.get(function).unwrap_or(&nobody);
    let mut out: Vec<(f64, &String)> = all
        .iter()
        .map(|function| {
            let (mine, visited) = (of(function), last.get(function.as_str()).copied());
            let related = |other: &str| {
                let other = of(other);
                other.source == mine.source && other.source.len() > 1 || other.family == mine.family && !mine.family.is_empty()
            };
            // Only what relatives showed since this function's own last visit is news to it.
            let news = last.values().filter(|v| {
                v.function != *function && related(&v.function) && visited.is_none_or(|mine| v.at > mine.at)
            });
            let changed = visited.is_some_and(|v| v.code != format!("{:016x}", hash64(source(&mine.source).as_bytes())));
            let hours = visited.map(|v| hours_between(&v.at, now));
            (worth(mine, hours, changed, news.map(|v| v.findings).sum(), visited), function)
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    out.into_iter().map(|(_, function)| function.clone()).collect()
}

/// How long a function whose visit got no answer from Excel is left alone: the others come first.
const ASIDE: f64 = 6.0;

/// The functions whose last visit took Excel's time and got no answer, for the next [`ASIDE`] hours.
pub fn set_aside(visits: &[Visit], now: &str) -> BTreeSet<String> {
    let last: BTreeMap<&str, &Visit> = visits.iter().map(|visit| (visit.function.as_str(), visit)).collect();
    let futile = |v: &&Visit| v.asked == 0 && v.excel_seconds > 0.0 && hours_between(&v.at, now) < ASIDE;
    last.into_values().filter(futile).map(|v| v.function.clone()).collect()
}

/// The hours from one time to another, both as `2026-12-22T23:09:00Z`.
fn hours_between(from: &str, to: &str) -> f64 {
    let hours = |text: &str| {
        let part = |range: std::ops::Range<usize>| text.get(range).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        let (year, month, day) = (part(0..4), part(5..7), part(8..10));
        // Days of the proleptic calendar, with March as the first month.
        let (y, m) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
        let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + day;
        (days * 24 + part(11..13)) as f64 + part(14..16) as f64 / 60.0
    };
    (hours(to) - hours(from)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_whose_visit_got_no_answer_is_left_alone_for_some_hours() {
        let visit = |at: &str, asked: usize| Visit {
            function: "MODE".to_owned(), at: at.to_owned(), asked, excel_seconds: 9.0, ..Visit::default()
        };
        let mut visits = vec![visit("2026-12-23T10:00:00Z", 40), visit("2026-12-23T11:00:00Z", 0)];
        assert_eq!(set_aside(&visits, "2026-12-23T16:00:00Z").len(), 1);
        assert!(set_aside(&visits, "2026-12-23T17:00:00Z").is_empty());
        visits.push(visit("2026-12-23T12:00:00Z", 128));
        assert!(set_aside(&visits, "2026-12-23T13:00:00Z").is_empty());
    }

    #[test]
    fn changed_code_and_news_from_relatives_go_first() {
        let known = |usage: f64, source: &str| Known { usage, family: String::new(), source: source.to_owned() };
        let table = BTreeMap::from([
            ("SUM".to_owned(), known(9.0, "a.rs")),
            ("MAX".to_owned(), known(9.0, "b.rs")),
            ("MIN".to_owned(), known(9.0, "b.rs")),
            ("ODD".to_owned(), known(0.5, "c.rs")),
        ]);
        let all: Vec<String> = table.keys().cloned().collect();
        let code = format!("{:016x}", hash64(b"text"));
        let visit = |function: &str, at: &str, findings: usize| Visit {
            function: function.to_owned(), at: at.to_owned(), code: code.clone(), findings, seen: 100, settled: 90, ..Visit::default()
        };
        let mut visits = vec![
            visit("SUM", "2026-12-22T10:00:00Z", 0),
            visit("MIN", "2026-12-22T10:00:00Z", 0),
            visit("ODD", "2026-12-22T10:00:00Z", 0),
            visit("MAX", "2026-12-22T11:00:00Z", 3),
        ];
        let now = "2026-12-23T10:00:00Z";
        let text = |_: &str| "text".to_owned();
        assert_eq!(order(&all, &table, &visits, now, text)[0], "MIN");
        visits[2].code = "old".to_owned();
        assert_eq!(order(&all, &table, &visits, now, text)[0], "ODD");
        assert_eq!(order(&all, &table, &[], now, text).last().unwrap(), "ODD");
        assert_eq!(hours_between("2026-12-31T23:30:00Z", "2027-01-01T01:00:00Z"), 1.5);
        assert_eq!(hours_between("2028-02-28T00:00:00Z", "2028-03-01T00:00:00Z"), 48.0);
    }
}
