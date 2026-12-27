//! Whether two builds, or one build on two machines, answer the same questions with the same bits. No Excel is
//! asked: `questions` writes what the fuzzer finds worth asking to a file, `answer` answers it on each machine, and
//! `same` compares the two files of answers. Each question is asked three times: as the build calculates by
//! default, and with the software models of AMD's and of Intel's processors. The models must agree everywhere.
//! The questions of `tools/intel-batch` whose last bit differs between the two makers are always among them.
//! The default is this machine's own processor on x86, the Intel model on a Mac with an Apple processor and the AMD model
//! elsewhere, so there the last bits may differ.

use super::excel::{Verdict, judge, usual_settings};
use super::{Options, USAGE, case::Case, visit};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

pub const PROCESSORS: [&str; 3] = ["Default", "Amd", "Intel"];

/// Writes the questions of all functions, a line for each function and processor, for `answer`.
pub fn questions(root: &Path, options: &Options) -> Result<(), String> {
    let out = options.out.as_ref().ok_or(USAGE)?;
    let failed = |why: std::io::Error| format!("{}: {why}", out.display());
    let mut file = std::io::BufWriter::new(std::fs::File::create(out).map_err(failed)?);
    let mut count = 0;
    let mut put = |function: &str, cases: Vec<Case>| {
        count += cases.len();
        for processor in PROCESSORS {
            let mut settings = usual_settings();
            settings["processor"] = json!(processor);
            writeln!(file, "{}", json!({"function": function, "settings": settings, "cases": cases})).map_err(failed)?;
        }
        Ok(())
    };
    super::chosen(root, options, |function, cases| {
        put(function, cases.into_iter().filter(|case| visit::held_back(case).is_none()).collect())
    })?;
    if options.functions.is_empty() {
        put("where Intel and AMD differ", where_processors_differ(root)?)?;
    }
    file.flush().map_err(failed)?;
    println!("{count} questions, each for {}", PROCESSORS.join(", "));
    Ok(())
}

/// The recorded questions to which Excel on AMD and an Intel processor give other last bits.
fn where_processors_differ(root: &Path) -> Result<Vec<Case>, String> {
    let list = crate::cell_book::read_questions(&root.join("tools/intel-batch/questions.tsv"))?;
    let differ = list.all.iter().filter(|question| question.kind == "last-bit");
    differ.map(|question| question.call().ok_or_else(|| format!("{}: not a call over cells", question.formula))).collect()
}

fn lines(path: &str) -> Result<Vec<Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|why| format!("{path}: {why}"))?;
    text.lines().map(|line| serde_json::from_str(line).map_err(|why| format!("{path}: {why}"))).collect()
}

#[derive(Default)]
struct Count {
    same: usize,
    last_bits: usize,
    other: usize,
}

/// Compares two files of answers to one file of questions; an error when a model differs.
pub fn same(paths: &[String]) -> Result<(), String> {
    let [questions, one, two] = paths else { return Err(USAGE.to_owned()) };
    let (questions, one, two) = (lines(questions)?, lines(one)?, lines(two)?);
    if one.len() != questions.len() || two.len() != questions.len() {
        return Err(format!("{} lines of questions, {} and {} of answers", questions.len(), one.len(), two.len()));
    }
    let mut counts: BTreeMap<&str, Count> = BTreeMap::new();
    for (question, (one, two)) in questions.iter().zip(one.iter().zip(&two)) {
        let processor = question["settings"]["processor"].as_str().unwrap_or("Default");
        let cases: Vec<Case> = serde_json::from_value(question["cases"].clone()).map_err(|why| why.to_string())?;
        let (one, two) = (one.as_array().ok_or("not a line of answers")?, two.as_array().ok_or("not a line of answers")?);
        if one.len() != cases.len() || two.len() != cases.len() {
            return Err(format!("{}: the numbers of questions and answers differ", question["function"]));
        }
        let count = counts.entry(processor).or_default();
        for (case, (one, two)) in cases.iter().zip(one.iter().zip(two)) {
            // The texts, so that a zero's sign and two equal faults count too.
            if one == two {
                count.same += 1;
                continue;
            }
            match judge(one, two) {
                Verdict::LastBits => count.last_bits += 1,
                _ => count.other += 1,
            }
            println!("{processor}\t{}\t{}\t{}", case.shown(), crate::cell_ask::shown(one), crate::cell_ask::shown(two));
        }
    }
    for (processor, count) in &counts {
        println!("{processor}: {} the same, {} differ in the last bits, {} otherwise", count.same, count.last_bits, count.other);
    }
    let differ = |name: &str| counts.get(name).is_some_and(|count| count.last_bits + count.other > 0);
    if differ("Amd") || differ("Intel") {
        return Err("a software model does not give the same answers in both".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::excel::ours;

    #[test]
    fn a_model_answers_as_its_processor_did() {
        let root = crate::corpus::repository_root();
        let cases = where_processors_differ(&root).unwrap();
        let list = crate::cell_book::read_questions(&root.join("tools/intel-batch/questions.tsv")).unwrap();
        let known: Vec<_> = list.all.iter().filter(|question| question.kind == "last-bit").map(|question| &question.known).collect();
        assert_eq!((cases.len(), known.len()), (222, 222));
        for (processor, column) in [("Amd", 0), ("Intel", 1)] {
            let mut settings = usual_settings();
            settings["processor"] = json!(processor);
            let answers = ours(&cases, &settings);
            assert_eq!(answers.len(), cases.len(), "{processor}");
            for ((case, answer), known) in cases.iter().zip(&answers).zip(&known) {
                assert_eq!(answer["value"], known[column], "{processor} {}", case.shown());
            }
        }
    }
}
