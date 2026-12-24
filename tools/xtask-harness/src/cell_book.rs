//! `cargo xtask cells book`: questions as a workbook, for an Excel that no program of ours can reach.
//!
//! The workbook holds the formulas without values, so whichever Excel opens it (on a Mac, an Intel PC, a
//! Windows PC with an ARM processor, in a browser) calculates them, and a file it saves holds each answer with
//! all its digits. Nobody has to allow a macro or a script. Excel takes the calculation mode from the workbook it
//! opened first, so in one set to manual these get no values; such a file is refused.
//!
//! A list of questions is a table with tabs, as `tools/intel-batch/questions.tsv`: the columns `id`, `kind`,
//! `function`, `formula` and `cells` (`B1=0x3ff0000000000000 C1=...`), then any number of columns with an
//! answer someone gave or predicts, headed by whose it is.

use crate::fuzz::smart::Case;
use crate::cell_context::{LaidOut, a1, column_letters, lay_out, witness_form};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, project};
use calc_host::value::CellKey;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

pub const USAGE: &str = "cargo xtask cells book write QUESTIONS.tsv BOOK.xlsx    then open it in Excel, let it calculate, save it
cargo xtask cells book read SAVED.xlsx QUESTIONS.tsv [ANSWERS.tsv]";

/// The column of the formulas, clear of every question's cells.
const ANSWERS: &str = "P";
/// What the workbook says about the Excel that answers: a label and a formula.
const ABOUT: [(&str, &str); 4] = [
    ("system", "=INFO(\"system\")"),
    ("operating system", "=INFO(\"osversion\")"),
    ("Excel", "=INFO(\"release\")"),
    ("one third", "=1/3"),
];

pub(crate) struct Question {
    id: String,
    pub(crate) kind: String,
    function: String,
    pub(crate) formula: String,
    /// The address and the bits of each number.
    cells: Vec<(String, String)>,
    /// One for each of [`Questions::whose`]; empty where nothing is known.
    pub(crate) known: Vec<String>,
    /// Its first row in the workbook.
    top: u32,
}

pub(crate) struct Questions {
    whose: Vec<String>,
    pub(crate) all: Vec<Question>,
}

impl Question {
    /// The call its formula is, with the numbers of the cells as arguments; `None` for any other formula.
    pub(crate) fn call(&self) -> Option<Case> {
        let arguments = self.formula.strip_prefix('=')?.strip_prefix(&self.function)?.strip_prefix('(')?.strip_suffix(')')?;
        let number = |at: &str| self.cells.iter().find(|(cell, _)| cell == at).map(|(_, bits)| json!(bits));
        let argument = |text: &str| match text.split_once(':') {
            None => number(text).or_else(|| serde_json::from_str(&text.to_lowercase()).ok().filter(Value::is_boolean)),
            Some((first, last)) => {
                let ((top, left), (bottom, right)) = (a1(first)?, a1(last)?);
                let row = |row| (left..=right).map(|column| number(&format!("{}{row}", column_letters(column)))).collect::<Option<Vec<_>>>();
                Some(json!({"range": (top..=bottom).map(row).collect::<Option<Vec<_>>>()?}))
            }
        };
        Some(Case {
            function: self.function.clone(),
            args: arguments.split(',').map(argument).collect::<Option<_>>()?,
            typed: 0,
            edge: false,
        })
    }
}

fn questions(text: &str) -> Result<Questions, String> {
    let mut lines = text.lines().filter(|line| !line.starts_with('#') && !line.is_empty());
    let header: Vec<&str> = lines.next().ok_or("no header")?.split('\t').collect();
    if header.get(..5) != Some(&["id", "kind", "function", "formula", "cells"][..]) {
        return Err("the first columns must be id, kind, function, formula and cells".to_owned());
    }
    let (mut all, mut top) = (Vec::new(), 1);
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != header.len() {
            return Err(format!("{line}: {} columns, not {}", fields.len(), header.len()));
        }
        let mut cells = Vec::new();
        let mut height = 1;
        for cell in fields[4].split_whitespace() {
            let (at, bits) = cell.split_once('=').ok_or_else(|| format!("{cell}: not a cell with its bits"))?;
            height = height.max(a1(at).ok_or_else(|| format!("{at}: not a cell"))?.0);
            cells.push((at.to_owned(), bits.to_owned()));
        }
        all.push(Question {
            id: fields[0].to_owned(),
            kind: fields[1].to_owned(),
            function: fields[2].to_owned(),
            formula: fields[3].to_owned(),
            cells,
            known: fields[5..].iter().map(|&s| s.to_owned()).collect(),
            top,
        });
        top += height;
    }
    Ok(Questions { whose: header[5..].iter().map(|&s| s.to_owned()).collect(), all })
}

/// `formula` with each cell reference `down` rows lower. Text between quotes, function names and numbers such as
/// `1E5` stay as they are.
fn lower(formula: &str, down: u32) -> String {
    let (mut out, mut rest, mut quoted) = (String::new(), formula, false);
    while let Some(first) = rest.chars().next() {
        let word = |c: char| c.is_ascii_alphanumeric() || "$._".contains(c);
        let length = if quoted || !word(first) { first.len_utf8() } else { rest.find(|c| !word(c)).unwrap_or(rest.len()) };
        let (part, after) = rest.split_at(length);
        quoted ^= first == '"';
        match a1(part).filter(|_| !quoted && !after.starts_with('(')) {
            Some((row, column)) => {
                let _ = write!(out, "{}{}", column_letters(column), row + down);
            }
            None => out.push_str(part),
        }
        rest = after;
    }
    out
}

fn book(questions: &Questions) -> Result<LaidOut, String> {
    let mut cells = Map::new();
    let mut formulas = Vec::new();
    for question in &questions.all {
        let down = question.top - 1;
        cells.insert(format!("A{}", question.top), json!(format!("text:{}", question.id)));
        for (at, bits) in &question.cells {
            cells.insert(lower(at, down), json!(bits));
        }
        formulas.push((format!("Questions!{ANSWERS}{}", question.top), lower(&question.formula, down)));
    }
    let mut about = Map::new();
    for (row, (label, formula)) in (1..).zip(ABOUT) {
        about.insert(format!("A{row}"), json!(format!("text:{label}")));
        formulas.push((format!("About!B{row}"), formula.to_owned()));
    }
    let sheets = json!({"sheets": [{"name": "Questions", "cells": cells}, {"name": "About", "cells": about}], "names": {}});
    let mut laid = lay_out(&sheets, None, None)?;
    laid.enter_all(&formulas)?;
    Ok(laid)
}

fn write(from: &Path, to: &Path) -> Result<(), String> {
    let questions = read_questions(from)?;
    let mut bytes = Vec::new();
    book(&questions)?.save_uncalculated(&mut bytes)?;
    std::fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    println!("{} questions in {}. Quit Excel, open it, wait until it has calculated, and save it under another name.", questions.all.len(), to.display());
    Ok(())
}

pub(crate) fn read_questions(path: &Path) -> Result<Questions, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    questions(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The values the file holds, not calculated here. `None`: a formula without a value, or an empty cell.
fn saved(bytes: Vec<u8>, at: &[(usize, String)]) -> Result<Vec<Option<String>>, String> {
    let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default())
        .map_err(|e| format!("open: {e}"))?;
    let sheets = session.host().sheets();
    let cells = at
        .iter()
        .map(|(sheet, at)| {
            let id = sheets.get(*sheet).ok_or("a sheet is missing")?.id();
            let (row, column) = a1(at).ok_or("not a cell")?;
            CellKey::new(id, row, column).map_err(|e| format!("{at}: {e:?}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let page = project(session.host(), &ProjectionRequest { cells }).map_err(|e| format!("project: {e:?}"))?;
    Ok(page
        .cells()
        .iter()
        .map(|cell| match cell.value() {
            ProjectedValue::FileCached(cache) => Some(witness_form(&cache.value().to_value())),
            ProjectedValue::Literal(value) => Some(witness_form(value)),
            _ => None,
        })
        .collect())
}

/// The answers of the saved workbook beside those that are known.
fn compared(questions: &Questions, bytes: Vec<u8>) -> Result<(String, String), String> {
    let given = || questions.all.iter().flat_map(|question| question.cells.iter().map(|cell| (question.top, cell)));
    let at: Vec<(usize, String)> = questions
        .all
        .iter()
        .map(|question| (0, format!("{ANSWERS}{}", question.top)))
        .chain((1..=ABOUT.len()).map(|row| (1, format!("B{row}"))))
        .chain(given().map(|(top, (at, _))| (0, lower(at, top - 1))))
        .collect();
    let mut answers = saved(bytes, &at)?;
    let mut about = answers.split_off(questions.all.len());
    let numbers = about.split_off(ABOUT.len());
    // An Excel that reads a number of the file as its neighbour answers another question.
    for ((top, (at, bits)), read) in given().zip(numbers) {
        if read.as_ref() != Some(bits) {
            return Err(format!("{} is {}, not {bits}: this Excel was not asked the same question", lower(at, top - 1), read.unwrap_or_default()));
        }
    }
    if let Some(at) = answers.iter().chain(&about).position(Option::is_none) {
        return Err(format!("formula {} has no value in the file: Excel has not calculated it. Quit Excel, open the workbook first and alone, and save it again", at + 1));
    }
    let answers: Vec<String> = answers.into_iter().flatten().collect();
    let mut table = String::new();
    for ((label, _), answer) in ABOUT.iter().zip(about.into_iter().flatten()) {
        let _ = writeln!(table, "# {label}: {}", answer.trim_start_matches("text:"));
    }
    let mut report = table.clone();
    let _ = writeln!(table, "id\tkind\tfunction\tformula\tcells\texcel_here\t{}", questions.whose.join("\t"));
    // Of the questions of a kind and function: how many there are, how many no column gets right, and how many each does.
    let mut counts: BTreeMap<(&str, &str), (usize, usize, Vec<usize>)> = BTreeMap::new();
    for (question, answer) in questions.all.iter().zip(&answers) {
        let cells: Vec<String> = question.cells.iter().map(|(at, bits)| format!("{at}={bits}")).collect();
        let _ = writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{answer}\t{}",
            question.id, question.kind, question.function, question.formula, cells.join(" "), question.known.join("\t")
        );
        let same: Vec<bool> = question.known.iter().map(|known| known == answer).collect();
        for function in [question.function.as_str(), "all"] {
            let (asked, none, right) = counts.entry((&question.kind, function)).or_insert_with(|| (0, 0, vec![0; same.len()]));
            *asked += 1;
            *none += usize::from(!same.contains(&true));
            for (right, same) in right.iter_mut().zip(&same) {
                *right += usize::from(*same);
            }
        }
    }
    let _ = writeln!(report, "kind\tfunction\tquestions\tas {}\tas none of them", questions.whose.join("\tas "));
    for ((kind, function), (asked, none, right)) in counts {
        let right: Vec<String> = right.iter().map(usize::to_string).collect();
        let _ = writeln!(report, "{kind}\t{function}\t{asked}\t{}\t{none}", right.join("\t"));
    }
    Ok((report, table))
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [verb, from, to] if verb == "write" => write(Path::new(from), Path::new(to)),
        [verb, book, list, out @ ..] if verb == "read" && out.len() < 2 => {
            let bytes = std::fs::read(book).map_err(|e| format!("{book}: {e}"))?;
            let (report, table) = compared(&read_questions(Path::new(list))?, bytes)?;
            print!("{report}");
            out.first().map_or(Ok(()), |out| std::fs::write(out, table).map_err(|e| format!("{out}: {e}")))
        }
        _ => Err("write or read".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_host::{SavePolicy, SkinIntent};

    const LIST: &str = "id\tkind\tfunction\tformula\tcells\tonce\ttwice
1\tplain\t/\t=B1/C1\tB1=0x4000000000000000 C1=0x4008000000000000\t0x3fe5555555555555\t0x3fe5555555555555
2\tplain\tSUM\t=SUM(B1:B2)*1E5\tB1=0x3ff0000000000000 B2=0x4000000000000000\t0x0000000000000000\t0x41124f8000000000
";

    #[test]
    fn only_references_move_down() {
        assert_eq!(lower("=LOG10(B1)+SUM($B$1:C20)*1E5&\"B1\"", 7), "=LOG10(B8)+SUM(B8:C27)*1E5&\"B1\"");
    }

    #[test]
    fn a_workbook_without_values_is_refused_and_a_calculated_one_read() {
        let list = questions(LIST).unwrap();
        let mut bytes = Vec::new();
        book(&list).unwrap().save_uncalculated(&mut bytes).unwrap();
        assert!(compared(&list, bytes.clone()).unwrap_err().contains("has no value"));

        let mut session =
            HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(session.dispatch(SkinIntent::Recalculate).error.is_none());
        let mut bytes = Vec::new();
        session.save(&SavePolicy::default(), &mut bytes).unwrap();
        let (report, table) = compared(&list, bytes).unwrap();
        assert!(report.contains("plain\tall\t2\t1\t2\t0"), "{report}");
        assert!(table.contains("2\tplain\tSUM\t=SUM(B1:B2)*1E5\tB1=0x3ff0000000000000 B2=0x4000000000000000\t0x41124f8000000000\t"), "{table}");
    }
}
