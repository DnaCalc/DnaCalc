//! A case: what `<case>.drive.json` says.
use crate::value::Cell;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "dnacalc-drive/1";

#[derive(Clone, Debug)]
pub enum Op {
    /// One cell, a number that goes up by `step` and starts again after `period` repetitions.
    Ramp { cell: String, start: f64, step: f64, period: u64 },
    /// One cell, a text that ends in a number from 1 to `period`.
    Label { cell: String, text: String, period: u64 },
    /// Numbers that look random and are the same in every run, in one write or cell by cell.
    Block { range: String, seed: u64, one_by_one: bool },
    /// A formula entered anew, `{i}` standing for the repetition from 1 to `period`.
    Enter { cell: String, text: String, period: u64 },
    Calculate { everything: bool },
    Read { range: String, one_by_one: bool },
    /// A macro of the workbook, without arguments.
    Run { name: String },
    Events(bool),
    Manual(bool),
}

impl Op {
    pub fn kind(&self) -> &'static str {
        match self {
            Op::Ramp { .. } | Op::Label { .. } => "write a cell",
            Op::Block { one_by_one: false, .. } => "write a block",
            Op::Block { .. } => "write cell by cell",
            Op::Enter { .. } => "enter a formula",
            Op::Calculate { .. } => "calculate",
            Op::Read { one_by_one: false, .. } => "read",
            Op::Read { .. } => "read cell by cell",
            Op::Run { .. } => "run a macro",
            Op::Events(_) | Op::Manual(_) => "settings",
        }
    }
}

pub struct Case {
    pub name: String,
    pub workbook: PathBuf,
    pub repeat: u64,
    pub macros: bool,
    /// XLL files by name, loaded before the workbook.
    pub addins: Vec<String>,
    pub setup: Vec<Op>,
    pub each: Vec<Op>,
    /// Ranges read in full before the first repetition and after the last.
    pub whole: Vec<String>,
}

fn op(step: &Value) -> Result<Op, String> {
    let wrong = || format!("this step is not understood: {step}");
    let parts = step.as_array().ok_or_else(wrong)?;
    let text = |at: usize| parts.get(at).and_then(Value::as_str).map(str::to_owned).ok_or_else(wrong);
    let number = |at: usize| parts.get(at).and_then(Value::as_f64).ok_or_else(wrong);
    let whole = |at: usize| parts.get(at).and_then(Value::as_u64).filter(|n| *n > 0).ok_or_else(wrong);
    let yes = |at: usize| parts.get(at).and_then(Value::as_bool).ok_or_else(wrong);
    Ok(match text(0)?.as_str() {
        "ramp" => Op::Ramp { cell: text(1)?, start: number(2)?, step: number(3)?, period: whole(4)? },
        "label" => Op::Label { cell: text(1)?, text: text(2)?, period: whole(3)? },
        "block" => Op::Block { range: text(1)?, seed: whole(2)?, one_by_one: false },
        "cells" => Op::Block { range: text(1)?, seed: whole(2)?, one_by_one: true },
        "enter" => Op::Enter { cell: text(1)?, text: text(2)?, period: whole(3)? },
        "calculate" => Op::Calculate { everything: false },
        "calculate-full" => Op::Calculate { everything: true },
        "read" => Op::Read { range: text(1)?, one_by_one: false },
        "read-cells" => Op::Read { range: text(1)?, one_by_one: true },
        "run" => Op::Run { name: text(1)? },
        "events" => Op::Events(yes(1)?),
        "manual" => Op::Manual(yes(1)?),
        _ => return Err(wrong()),
    })
}

pub fn read(path: &Path) -> Result<Case, String> {
    let fault = |why: String| format!("{}: {why}", path.display());
    let text = std::fs::read_to_string(path).map_err(|why| fault(why.to_string()))?;
    let held: Value = serde_json::from_str(&text).map_err(|why| fault(why.to_string()))?;
    if held["format"] != FORMAT {
        return Err(fault(format!("its format is not {FORMAT}")));
    }
    let list = |name: &str| match &held[name] {
        Value::Null => Ok(&[][..]),
        Value::Array(all) => Ok(all.as_slice()),
        other => Err(fault(format!("\"{name}\" is a list in square brackets, also with one entry, not {other}"))),
    };
    let steps = |name: &str| {
        list(name)?.iter().map(op).collect::<Result<Vec<_>, _>>().map_err(fault)
    };
    let texts = |name: &str| -> Result<Vec<String>, String> {
        let text = |one: &Value| one.as_str().map(str::to_owned).ok_or_else(|| fault(format!("\"{name}\" holds {one}, which is no text")));
        list(name)?.iter().map(text).collect()
    };
    let name = held["case"].as_str().ok_or_else(|| fault("it has no name".into()))?.to_owned();
    let book = held["workbook"].as_str().ok_or_else(|| fault("it names no workbook".into()))?;
    let folder = path.parent().filter(|at| !at.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let folder = std::path::absolute(folder).map_err(|why| fault(why.to_string()))?;
    Ok(Case {
        name,
        workbook: folder.join(book),
        repeat: held["repeat"].as_u64().unwrap_or(1),
        macros: held["macros"].as_bool().unwrap_or(false),
        addins: texts("addins")?,
        setup: steps("setup")?,
        each: steps("each")?,
        whole: texts("whole")?,
    })
}

/// Sheet, first row and column, last row and column of `Sheet!A1:B2` or `Sheet!A1`.
pub fn place(address: &str) -> Result<(&str, [u32; 4]), String> {
    let wrong = || format!("{address:?} is not Sheet!A1 or Sheet!A1:B2");
    let (sheet, cells) = address.rsplit_once('!').ok_or_else(wrong)?;
    let one = |text: &str| -> Option<(u32, u32)> {
        let at = text.find(|c: char| c.is_ascii_digit())?;
        let column = text[..at].bytes().try_fold(0u32, |sum, letter| {
            letter.is_ascii_uppercase().then(|| sum * 26 + u32::from(letter - b'A') + 1)
        })?;
        Some((text[at..].parse().ok()?, column)).filter(|(row, column)| *row > 0 && *column > 0)
    };
    let (first, last) = cells.split_once(':').unwrap_or((cells, cells));
    let ((top, left), (bottom, right)) = one(first).zip(one(last)).ok_or_else(wrong)?;
    (top <= bottom && left <= right).then_some((sheet, [top, left, bottom, right])).ok_or_else(wrong)
}

pub fn a1(row: u32, mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        letters.push(char::from(b'A' + ((column - 1) % 26) as u8));
        column = (column - 1) / 26;
    }
    letters.iter().rev().collect::<String>() + &row.to_string()
}

/// The numbers a `block` step writes: 0 to just under 4096 in steps of 1/256, so that every program holds them exactly.
pub fn numbers(seed: u64, round: u64, count: usize) -> Vec<Cell> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ round.wrapping_mul(0xd1b5_4a32_d192_ed03);
    (0..count)
        .map(|_| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut mixed = state;
            mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            Cell::Number(((mixed ^ (mixed >> 31)) >> 44) as f64 / 256.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_their_text() {
        assert_eq!(place("In!B2:AA10").unwrap(), ("In", [2, 2, 10, 27]));
        assert_eq!(place("My sheet!C3").unwrap(), ("My sheet", [3, 3, 3, 3]));
        assert!(place("B2").is_err() && place("In!B0").is_err() && place("In!B3:B2").is_err());
        assert_eq!((a1(10, 27), a1(1, 26), a1(7, 703)), ("AA10".into(), "Z1".into(), "AAA7".into()));
    }

    #[test]
    fn block_numbers_are_the_same_each_time_and_differ_by_round() {
        assert_eq!(numbers(3, 5, 4), numbers(3, 5, 4));
        assert_ne!(numbers(3, 5, 4), numbers(3, 6, 4));
        for cell in numbers(1, 1, 1000) {
            let Cell::Number(number) = cell else { panic!() };
            assert!((0.0..4096.0).contains(&number) && (number * 256.0).fract() == 0.0);
        }
    }
}
