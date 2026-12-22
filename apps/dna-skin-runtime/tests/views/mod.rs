//! The view documents every door is tried with: the checker here, `dnacalc skin validate` and the Studio.

use serde_json::Value;

pub const LEDGER: &str = include_str!("ledger.json");
pub const PAGE_ONLY: &str = include_str!("page-only.json");

pub struct Refused {
    pub why: String,
    pub source: String,
    /// What the message says, or how it starts.
    fault: Result<String, String>,
}

impl Refused {
    pub fn assert(&self, message: &str) {
        match &self.fault {
            Ok(fault) => assert_eq!(message, fault, "{}", self.why),
            Err(start) => assert!(message.starts_with(start), "{}: {message}", self.why),
        }
    }
}

pub fn refused() -> Vec<Refused> {
    let cases: Vec<Value> = serde_json::from_str(include_str!("refused.json")).unwrap();
    cases
        .iter()
        .map(|case| {
            let text = |name: &str| case[name].as_str().map(str::to_owned);
            let base = if case["of"] == "ledger" { LEDGER } else { PAGE_ONLY };
            let mut document: Value = serde_json::from_str(base).unwrap();
            for (pointer, value) in case["set"].as_object().into_iter().flatten() {
                let (parent, name) = pointer.rsplit_once('/').unwrap();
                match document.pointer_mut(parent).unwrap() {
                    Value::Array(list) => list[name.parse::<usize>().unwrap()] = value.clone(),
                    parent => parent[name] = value.clone(),
                }
            }
            let mut source = document.to_string();
            if let [from, to] = case["text"].as_array().map(Vec::as_slice).unwrap_or_default() {
                let (from, to) = (from.as_str().unwrap(), to.as_str().unwrap());
                assert!(source.contains(from), "{case}");
                source = source.replacen(from, to, 1);
            }
            Refused {
                why: text("why").unwrap(),
                source,
                fault: text("fault").ok_or_else(|| text("starts").unwrap()),
            }
        })
        .collect()
}
