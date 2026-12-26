//! Cell styles, fills with their gradients, `Range.AutoFormat`, conditional formats and the looks of shapes, against what Excel 16.0.20729
//! answered on 26 December 2026 in the region South Africa (dc-3zb90). In `fixtures/format-answers`, each `.bas` holds the
//! questions as Excel got them, the `.tsv` of the same name Excel's answers, and `.known.txt` the lines that DNA Calc
//! still answers otherwise, named by their first columns and, for one that comes again, its number.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::ordinary_macros::run_at;

/// Each line by its name, with its answer.
fn lines(text: &str) -> Vec<(String, &str)> {
    let mut seen = BTreeMap::<&str, u32>::new();
    text.lines().filter(|line| !line.is_empty()).map(|line| {
        let (name, answer) = line.rsplit_once('\t').unwrap_or((line, ""));
        let times = seen.entry(name).or_default();
        *times += 1;
        (if *times == 1 { name.to_owned() } else { format!("{name} ({times})") }, answer.trim_end())
    }).collect()
}

fn compare(culture: &str, questions: &str, ask: &str, file: &str, excel: &str, known: &str, backend: calc_vba::Backend) {
    let body = format!(
        "{ask}\nDim all As String, one As String\nOpen ThisWorkbook.Path & \"\\{file}\" For Input As #3\n\
         Do Until EOF(3): Line Input #3, one: all = all & one & vbLf: Loop\nClose #3\nr = all"
    );
    let answer = if ask == "AskVbide" {
        super::ordinary_macros::run_on_code(questions, &body, backend)
    } else {
        run_at(calc_host::FormatProfile::for_culture(culture), questions, &body, backend)
    };
    let ours: BTreeMap<_, _> = lines(&answer).into_iter().collect();
    let known: BTreeSet<_> = known.lines().collect();
    let mut wrong = String::new();
    // The first line names the program.
    for (name, excel) in lines(excel).into_iter().skip(1) {
        let same = ours.get(&name) == Some(&excel);
        if same && known.contains(name.as_str()) {
            let _ = writeln!(wrong, "@@{name}\n    is as in Excel now: take it out of the known differences");
        } else if !same && !known.contains(name.as_str()) {
            let _ = writeln!(wrong, "@@{name}\n    {:?}\n    in Excel {excel:?}", ours.get(&name));
        }
    }
    assert!(wrong.is_empty(), "{wrong}{}", if ours.len() < 2 { answer.as_str() } else { "" });
}

macro_rules! answers {
    ($test:ident, $name:literal, $ask:literal, $file:literal, $backend:ident) => {
        answers!($test, $name, $ask, $file, $backend, "en-ZA");
    };
    ($test:ident, $name:literal, $ask:literal, $file:literal, $backend:ident, $culture:literal) => {
        #[test]
        fn $test() {
            compare(
                $culture,
                include_str!(concat!("fixtures/format-answers/", $name, ".bas")),
                $ask,
                $file,
                include_str!(concat!("fixtures/format-answers/", $name, ".tsv")),
                include_str!(concat!("fixtures/format-answers/", $name, ".known.txt")),
                calc_vba::Backend::$backend,
            );
        }
    };
}

answers!(conditional_formats, "conditions", "AskConditions", "cond-format-questions.tsv", Interpreter);
answers!(cell_styles, "styles", "AskStyles", "style-questions.tsv", Jit);
answers!(fills_and_auto_formats, "looks", "AskLooks", "look-questions.tsv", Jit);
answers!(shape_styles, "shapes", "AskShapeStyles", "shape-style-questions.tsv", Jit);
// The lines that name a file on the PC that ran Excel are left out.
answers!(macro_code, "macro-code", "AskVbide", "vbide-questions.tsv", Jit);
// Excel had a decimal point here.
answers!(pivot_cells, "pivot-cells", "AskPivotCells", "pivot-cell-questions.tsv", Jit, "en-US");
