//! Which counts are judged, how much growth is worth a word, and the growth we know of and have accepted for now.

/// A count, its name for a reader, and the least growth over a run that counts.
pub const JUDGED: &[(&str, &str, f64)] = &[
    ("handles", "handles", 12.0),
    ("gdi", "GDI objects", 6.0),
    ("user", "USER objects", 6.0),
    ("threads", "threads", 3.0),
    ("private_kb", "own memory (KB)", 6144.0),
    ("paged_pool_kb", "paged kernel pool (KB)", 96.0),
    ("nonpaged_pool_kb", "non-paged kernel pool (KB)", 32.0),
    ("js_heap_kb", "JavaScript memory (KB)", 1024.0),
    ("nodes", "DOM nodes", 300.0),
    ("listeners", "event listeners", 60.0),
    ("documents", "documents", 3.0),
    ("processes", "processes", 2.0),
    ("temp_files", "files left in the temporary folder", 3.0),
    ("round_ms", "time of a round (ms)", 0.0),
];

/// The least growth of `count` that is worth a word, with `first` its value after the warm-up.
pub fn floor(count: &str, first: f64) -> Option<f64> {
    let (_, _, floor) = JUDGED.iter().find(|one| one.0 == count)?;
    // A machine's speed wanders, so a round has to become half as slow again.
    Some(if count == "round_ms" { first * 0.5 + 5.0 } else { *floor })
}

pub fn name(count: &str) -> &str {
    JUDGED.iter().find(|one| one.0 == count).map_or(count, |one| one.1)
}

/// One line of `known.tsv`: growth that has been looked into and stays for now.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub scenario: String,
    pub part: String,
    pub count: String,
    /// The most that one round may add.
    pub most: f64,
    pub why: String,
}

pub fn known(table: &str) -> Result<Vec<Known>, String> {
    table.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).map(|line| {
        let parts: Vec<&str> = line.split('\t').collect();
        let [scenario, part, count, most, why] = parts.as_slice() else { return Err(format!("known.tsv needs five columns: {line}")) };
        if floor(count, 0.0).is_none() {
            return Err(format!("known.tsv: no count is called {count}"));
        }
        Ok(Known {
            scenario: (*scenario).into(), part: (*part).into(), count: (*count).into(),
            most: most.parse().map_err(|_| format!("known.tsv: {most} is no number"))?, why: (*why).into(),
        })
    }).collect()
}

pub const KNOWN: &str = include_str!("../known.tsv");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_of_known_growth_can_be_read() {
        known(KNOWN).unwrap();
        assert!(known("a\tb\thandles\t1").is_err() && known("a\tb\tnothing\t1\tc").is_err());
    }
}
