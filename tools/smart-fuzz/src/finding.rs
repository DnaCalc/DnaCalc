//! A finding: the case, what it shows, and what is needed to see it again. Findings are told apart by their
//! signature, which the fuzzer writes from the fault and not from the case, so that two cases that show
//! one fault count as one.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The format's name, in every record.
pub const FORMAT: &str = "smart-fuzz-finding/1";

/// One finding, as a line of JSON holds it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finding {
    pub format: String,
    /// `functions`, `workbooks` or `readers`.
    pub fuzzer: String,
    /// The property or comparison that failed.
    pub property: String,
    /// What tells this fault from another.
    pub signature: String,
    /// The shrunk case, as a person reads it, or the name of the file that holds it.
    pub case: String,
    /// What was expected and what came instead.
    pub detail: String,
    /// The commit the engine was built from.
    pub engine: String,
    /// The seed of the run, and the generator that made the case.
    pub seed: u64,
    pub arm: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bead: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excel_build: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// The decimal, thousands and list separators, in that order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separators: Option<String>,
}

/// The signatures seen and how often.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Findings {
    seen: BTreeMap<String, u64>,
}

impl Findings {
    /// Marks a signature as known, so that it is never new.
    pub fn know(&mut self, signature: &str) {
        self.seen.entry(signature.to_owned()).or_insert(0);
    }

    /// Counts one sighting; whether it is the first.
    pub fn see(&mut self, signature: &str) -> bool {
        let new = !self.seen.contains_key(signature);
        *self.seen.entry(signature.to_owned()).or_insert(0) += 1;
        new
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, u64)> {
        self.seen
            .iter()
            .map(|(signature, count)| (signature.as_str(), *count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_reads_back_and_a_known_one_is_not_new() {
        let finding = Finding {
            format: FORMAT.to_owned(),
            signature: "stale/SUM".to_owned(),
            bead: Some("dc-1".to_owned()),
            ..Finding::default()
        };
        let text = serde_json::to_string(&finding).unwrap();
        assert!(!text.contains("excel_build"));
        assert_eq!(serde_json::from_str::<Finding>(&text).unwrap(), finding);
        let mut findings = Findings::default();
        findings.know("old");
        assert!(!findings.see("old"));
        assert!(findings.see("stale/SUM") && !findings.see("stale/SUM"));
    }
}
