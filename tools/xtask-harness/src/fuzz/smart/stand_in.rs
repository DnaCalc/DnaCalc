//! Another build of our own code in Excel's place, to measure what the fuzzer finds: a build with an old fault
//! put back asks, a build without it answers (`run --against PROGRAM`). It costs no Excel time.

use super::case::Case;
use super::excel::{Excel, ours, ours_alone, usual_settings};
use crate::cell_service::{Failure, Reading};
use serde_json::{Map, Value, json};
use std::io::{BufRead, BufReader, Lines, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Instant;

pub struct StandIn {
    child: Child,
    questions: Option<ChildStdin>,
    answers: Lines<BufReader<ChildStdout>>,
    settings: Value,
    spent: f64,
}

impl StandIn {
    /// Starts `program`, the test harness of the other build.
    pub fn new(program: &Path) -> Result<Self, String> {
        let failed = |why: &dyn std::fmt::Display| format!("{}: {why}", program.display());
        let mut child = Command::new(program)
            .args(["fuzz", "smart", "answer"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|why| failed(&why))?;
        let answers = BufReader::new(child.stdout.take().ok_or(failed(&"no output"))?).lines();
        let questions = child.stdin.take();
        Ok(Self { child, questions, answers, settings: usual_settings(), spent: 0.0 })
    }

    fn ask(&mut self, question: &Value) -> Result<Vec<Value>, Failure> {
        let started = Instant::now();
        let gone = |why: String| Failure::NoConnection(format!("the build that answers for Excel: {why}"));
        let mut pipe = self.questions.as_ref().ok_or_else(|| gone("closed".to_owned()))?;
        writeln!(pipe, "{question}").and_then(|()| pipe.flush()).map_err(|why| gone(why.to_string()))?;
        let line = self.answers.next().ok_or_else(|| gone("it ended".to_owned()))?;
        self.spent += started.elapsed().as_secs_f64();
        let line = line.map_err(|why| gone(why.to_string()))?;
        serde_json::from_str(&line).map_err(|why| gone(why.to_string()))
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        // It ends at the end of its input.
        self.questions = None;
        let _ = self.child.wait();
    }
}

/// An answer, unless the other build has none either.
fn read(answer: Value) -> Result<Value, String> {
    match answer["value"].as_str() {
        Some(value) if !value.starts_with("fault:") => Ok(answer),
        value => Err(value.unwrap_or("no value").to_owned()),
    }
}

impl Excel for StandIn {
    fn sheet(&mut self, cases: &[Case]) -> Result<Vec<Result<Value, String>>, Failure> {
        let question = json!({"settings": self.settings, "cases": cases});
        Ok(self.ask(&question)?.into_iter().map(read).collect())
    }

    fn alone(&mut self, cells: &Map<String, Value>, formula: &str) -> Result<Reading, Failure> {
        let question = json!({"settings": self.settings, "cells": cells, "formula": formula});
        let answer = self.ask(&question)?.into_iter().next().ok_or(Failure::Partial)?;
        Ok(Reading {
            answer: read(answer).map_err(Failure::Unread)?,
            book: String::new(),
            marked: true,
            excel_build: String::new(),
            worker: "stand-in".to_owned(),
            threading: "off".to_owned(),
            answered_at: String::new(),
            environment: Value::Null,
        })
    }

    fn quick(&mut self) -> bool {
        true
    }

    fn misses(&self, _: Option<&str>) -> usize {
        0
    }

    fn settings(&self) -> &Value {
        &self.settings
    }

    fn spent(&self) -> f64 {
        self.spent
    }
}

fn answers(line: &str) -> Result<Vec<Value>, String> {
    let question: Value = serde_json::from_str(line).map_err(|why| why.to_string())?;
    let settings = &question["settings"];
    if let (Some(cells), Some(formula)) = (question["cells"].as_object(), question["formula"].as_str()) {
        return Ok(vec![ours_alone(cells, formula, settings)]);
    }
    let cases: Vec<Case> = serde_json::from_value(question["cases"].clone()).map_err(|why| why.to_string())?;
    Ok(ours(&cases, settings))
}

/// `answer`: one line of answers for each line of questions, until the input ends.
pub fn answer() -> Result<(), String> {
    for line in std::io::stdin().lines() {
        let answers = answers(&line.map_err(|why| why.to_string())?)?;
        println!("{}", Value::from(answers));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_answers_together_as_alone() {
        let case = json!({"function": "SUM", "args": ["0x3ff0000000000000", "0x4000000000000000"]});
        let together = answers(&json!({"settings": usual_settings(), "cases": [case]}).to_string()).unwrap();
        let cells = json!({"B1": "0x3ff0000000000000", "C1": "0x4000000000000000"});
        let alone = answers(&json!({"settings": usual_settings(), "cells": cells, "formula": "=SUM(B1,C1)"}).to_string()).unwrap();
        assert_eq!(together, alone);
        assert_eq!(read(alone[0].clone()).unwrap()["value"], "0x4008000000000000");
        assert!(read(json!({"value": "fault:NotImplemented"})).is_err());
    }
}
