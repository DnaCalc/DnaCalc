//! What an agent may see of the workbook (dc-uzzx8). Everything the door gives out asks here first.
//!
//! Under [`AgentAccess::BuildOnly`] no answer may depend on the workbook's data, and a refusal is an answer: an agent
//! that proposes `=IF(B5>50000,1,NA())` must not hear of the error, and one that proposes to enter 50000 must not hear
//! that the cell holds it already.
use super::tools;
use crate::SkinHost;
use calc_skin::grid::Sheet;
use calc_skin::{AgentAccess, AgentRules, AgentSent};
use serde_json::{Value, json};

/// Entries of the list of what was sent. The oldest leave first.
const SENT: usize = 300;

/// Functions whose result can come from somewhere that the formula's own text does not show.
const ELSEWHERE: [&str; 9] =
    ["INDIRECT", "EVALUATE", "GETPIVOTDATA", "RTD", "WEBSERVICE", "CALL", "REGISTER.ID", "STOCKHISTORY", "SHEETS"];

pub(super) struct Reach(pub AgentRules);

impl Reach {
    pub fn of(host: &SkinHost) -> Self {
        Self(host.state.borrow().chat.rules.clone())
    }

    /// Nothing of the data may go out.
    pub fn blind(&self) -> bool {
        matches!(self.0.access, AgentAccess::BuildOnly { .. })
    }

    pub fn whole(&self) -> bool {
        matches!(self.0.access, AgentAccess::Workbook)
    }

    pub fn reads(&self, sheet: Sheet) -> bool {
        match &self.0.access {
            AgentAccess::BuildOnly { .. } => false,
            AgentAccess::Sheets { sheets } => sheets.contains(&sheet),
            AgentAccess::Workbook => true,
        }
    }

    /// What sheets, tables, names and the workbook's own functions are called.
    pub fn names(&self) -> bool {
        matches!(self.0.access, AgentAccess::BuildOnly { names: true } | AgentAccess::Workbook)
    }

    pub fn names_on(&self, sheet: Sheet) -> bool {
        self.names() || self.reads(sheet)
    }

    /// What the agent is told of its own place.
    pub fn told(&self, host: &SkinHost) -> Value {
        match &self.0.access {
            AgentAccess::BuildOnly { names } => json!({
                "level": "Build only",
                "means": if *names {
                    "You see what the sheets, tables, columns and names are called, and no cells, results or errors. Propose formulas, and let the person tell you what they show."
                } else {
                    "You see nothing of this workbook. Ask the person what stands where, propose formulas, and let them tell you what they show."
                },
            }),
            AgentAccess::Sheets { sheets } => json!({
                "level": "Chosen sheets",
                "sheets": sheets.iter().map(|sheet| tools::sheet_text(host, *sheet)).filter(|name| !name.is_empty()).collect::<Vec<_>>(),
                "means": "You see these sheets only. Other sheets exist, and the person decides whether you see them.",
            }),
            AgentAccess::Workbook => json!({ "level": "Whole workbook", "means": "You can read everything in this workbook." }),
        }
    }

    /// Whether everything a formula on a sheet it reads can show comes from sheets it reads. What can't be told from
    /// the text alone counts as coming from elsewhere.
    pub fn stays_inside(&self, host: &SkinHost, formula: &str) -> bool {
        if self.whole() || !formula.trim_start().starts_with(['=', '+', '-', '@']) {
            return !self.blind();
        }
        let state = host.state.borrow();
        let held = state.session();
        let named = |name: &str| {
            held.host().callable_functions(&[]).iter().any(|function| function.name.eq_ignore_ascii_case(name))
                || held.host().defined_names().iter().any(|own| own.name.eq_ignore_ascii_case(name))
        };
        let sheets = crate::query::address_book(&state).sheets;
        let readable = |name: &str| {
            let name = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).map_or_else(|| name.to_owned(), |name| name.replace("''", "'"));
            sheets.iter().any(|(sheet, own)| own.eq_ignore_ascii_case(&name) && self.reads(*sheet))
        };
        let tree = calc_formula_kernel::parse_formula(formula);
        if !tree.diagnostics().is_empty() {
            return false;
        }
        let words: Vec<String> = tree.tokens().iter().map(|token| token.text().to_owned()).filter(|text| !text.is_empty()).collect();
        words.iter().enumerate().all(|(at, word)| {
            let next = words.get(at + 1).map_or("", String::as_str);
            let first = word.chars().next().unwrap_or(' ');
            if word.starts_with('"') || first.is_ascii_digit() {
                // `1:3` are rows of the formula's own sheet, and `1` is a number.
                return true;
            }
            if first == '[' {
                return false;
            }
            if !(first.is_alphanumeric() || matches!(first, '$' | '\'' | '_' | '\\')) {
                return true;
            }
            match next {
                "!" => readable(word),
                "(" => !ELSEWHERE.iter().any(|name| word.eq_ignore_ascii_case(name)) && !named(word),
                _ => place(word, next == ":" || at > 0 && words[at - 1] == ":"),
            }
        })
    }
}

/// A cell, a word that is a value, or in a range also a whole row or column.
fn place(word: &str, in_range: bool) -> bool {
    if ["TRUE", "FALSE"].iter().any(|own| word.eq_ignore_ascii_case(own)) {
        return true;
    }
    let plain: String = word.chars().filter(|letter| *letter != '$').collect();
    let split = plain.find(|letter: char| !letter.is_ascii_alphabetic()).unwrap_or(plain.len());
    let (column, row) = plain.split_at(split);
    let column_is = (1..=3).contains(&column.len())
        && column.bytes().fold(0u32, |sum, letter| sum * 26 + u32::from(letter.to_ascii_uppercase() - b'A') + 1) <= 16_384;
    let row_is = !row.is_empty() && row.bytes().all(|digit| digit.is_ascii_digit())
        && row.parse::<u32>().is_ok_and(|row| (1..=1_048_576).contains(&row));
    column_is && row_is || in_range && (column_is && row.is_empty() || column.is_empty() && row_is)
}

impl SkinHost {
    /// Puts something that goes to the agent on the person's list.
    pub(super) fn agent_got(&self, what: impl Into<String>) {
        let mut state = self.state.borrow_mut();
        let (what, at) = (what.into(), state.wall_clock.and_then(|clock| clock()));
        let sent = &mut state.chat.sent;
        let times = sent.iter().position(|own| own.what == what).map_or(0, |own| sent.remove(own).times);
        sent.push(AgentSent { what, at, times: times + 1 });
        if sent.len() > SENT {
            sent.remove(0);
        }
        state.proposal_revision += 1;
    }
}
