//! `crates/calc-func/fuzz-status.tsv`: how the function fuzzer stands, one line a function. It is made anew from
//! the visits and today's judgement of the findings, so a repaired difference leaves it (dc-1xayr).

use super::store::Visit;
use std::collections::BTreeMap;

pub const PATH: &str = "crates/calc-func/fuzz-status.tsv";
const HEADER: &str = "function\tvisits\tasked\tagreed\tlast_bits\topen\tsettled\tseen\tlast\tengine";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub function: String,
    pub visits: u64,
    pub asked: u64,
    pub agreed: u64,
    /// Answers that differ in the last bits alone.
    pub last_bits: u64,
    /// The findings today's code still answers differently from Excel.
    pub open: u64,
    /// The behaviours of our code that Excel has agreed on, and those seen, at the last visit.
    pub settled: u64,
    pub seen: u64,
    pub last: String,
    pub engine: String,
}

/// The lines for `visits`; `open` counts each function's findings still open.
pub fn lines(visits: &[Visit], open: &BTreeMap<String, u64>) -> Vec<Line> {
    let mut out: BTreeMap<&str, Line> = BTreeMap::new();
    for visit in visits {
        let line = out.entry(&visit.function).or_insert_with(|| Line {
            function: visit.function.clone(),
            open: open.get(&visit.function).copied().unwrap_or(0),
            ..Line::default()
        });
        line.visits += 1;
        line.asked += visit.asked as u64;
        line.agreed += visit.agreed as u64;
        line.last_bits += visit.last_bits as u64;
        (line.settled, line.seen) = (visit.settled as u64, visit.seen as u64);
        line.last = visit.at.get(..10).unwrap_or(&visit.at).to_owned();
        line.engine.clone_from(&visit.engine);
    }
    out.into_values().collect()
}

/// The same lines with the findings open today.
pub fn with_open(mut lines: Vec<Line>, open: &BTreeMap<String, u64>) -> Vec<Line> {
    for line in &mut lines {
        line.open = open.get(&line.function).copied().unwrap_or(0);
    }
    lines
}

pub fn text(lines: &[Line]) -> String {
    let line = |l: &Line| {
        let counts = [l.visits, l.asked, l.agreed, l.last_bits, l.open, l.settled, l.seen].map(|n| n.to_string()).join("\t");
        format!("{}\t{counts}\t{}\t{}\n", l.function, l.last, l.engine)
    };
    format!("{HEADER}\n{}", lines.iter().map(line).collect::<String>())
}

pub fn read(text: &str) -> Result<Vec<Line>, String> {
    let mut rows = text.lines();
    if rows.next() != Some(HEADER) {
        return Err(format!("{PATH}: the first line is not {HEADER:?}"));
    }
    let line = |row: &str| -> Option<Line> {
        let fields: Vec<&str> = row.split('\t').collect();
        let [function, counts @ .., last, engine] = fields.as_slice() else { return None };
        let counts: Vec<u64> = counts.iter().map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [visits, asked, agreed, last_bits, open, settled, seen] = counts[..] else { return None };
        let own = |text: &str| text.to_owned();
        Some(Line { function: own(function), visits, asked, agreed, last_bits, open, settled, seen, last: own(last), engine: own(engine) })
    };
    rows.map(|row| line(row).ok_or_else(|| format!("{PATH}: {row:?} is not a line of the table"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_adds_up_visits_shows_the_last_state_and_reads_back() {
        let visit = |function: &str, at: &str, asked, settled| Visit {
            function: function.to_owned(),
            at: at.to_owned(),
            engine: "abc".to_owned(),
            asked,
            agreed: asked - 1,
            settled,
            seen: 9,
            ..Visit::default()
        };
        let visits = [visit("SUM", "2026-12-23T03:00:00Z", 10, 3), visit("PV", "2026-12-23T03:05:00Z", 5, 1), visit("SUM", "2026-12-24T03:00:00Z", 20, 7)];
        let made = lines(&visits, &BTreeMap::from([("SUM".to_owned(), 2)]));
        assert_eq!(made.iter().map(|l| l.function.as_str()).collect::<Vec<_>>(), ["PV", "SUM"]);
        let sum = &made[1];
        assert_eq!((sum.visits, sum.asked, sum.agreed, sum.open, sum.settled, sum.last.as_str()), (2, 30, 28, 2, 7, "2026-12-24"));
        assert_eq!(read(&text(&made)).unwrap(), made);
        assert!(read("function\tsweeps\n").is_err());
        let handed_over = with_open(made.clone(), &BTreeMap::from([("PV".to_owned(), 1)]));
        assert_eq!(handed_over.iter().map(|l| (l.visits, l.open)).collect::<Vec<_>>(), [(1, 1), (2, 0)]);
    }

    #[test]
    fn the_table_in_the_repository_reads() {
        let path = crate::corpus::repository_root().join(PATH);
        read(&std::fs::read_to_string(path).unwrap()).unwrap();
    }
}
