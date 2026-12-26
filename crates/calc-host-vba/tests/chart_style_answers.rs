//! What charts look like to a macro after `ChartStyle`, `ApplyLayout`, `ChartColor` and `ClearToMatchStyle`, against
//! what Excel 16.0.20729 answered on 26 December 2026 (dc-3zb90): `fixtures/chart-style-answers/answers.tsv` holds the
//! name of each chart, how it is made and what Excel says of it; `asked.bas` holds the questions.
use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::ordinary_macros::run_with;

const ASKED: &str = include_str!("fixtures/chart-style-answers/asked.bas");
const ANSWERS: &str = include_str!("fixtures/chart-style-answers/answers.tsv");
/// The parts of charts that still answer otherwise than in Excel, each with its chart: shadows of styles, which are not
/// drawn, and what Excel says of gaps and overlaps of charts without columns.
const KNOWN: &str = include_str!("fixtures/chart-style-answers/known-differences.tsv");
const DATA: &str = r#"
Dim i: Range("A1:D1").Value = Array("Part", "North", "South", "West")
For i = 2 To 6: Cells(i, 1).Value = "Part " & (i - 1): Cells(i, 2).Value = i * 3: Cells(i, 3).Value = 20 - i * 2: Cells(i, 4).Value = 5 + (i Mod 3) * 4: Next
"#;

/// An answer as its parts: `s1=…`, `title=…`.
fn parts(answer: &str) -> BTreeMap<&str, String> {
    let mut parts = BTreeMap::<&str, String>::new();
    let mut last = "";
    for word in answer.split(' ') {
        match word.split_once('=') {
            Some((name, said)) => {
                last = name;
                parts.insert(name, said.to_owned());
            }
            None => {
                let _ = write!(parts.entry(last).or_default(), " {word}");
            }
        }
    }
    parts
}

fn charts(part: usize, of: usize) {
    let known: BTreeMap<_, _> = KNOWN.lines().filter_map(|line| line.split_once('\t')).collect();
    let asked: Vec<Vec<&str>> = ANSWERS.lines().map(|line| line.split('\t').collect()).collect();
    let mine: Vec<_> = asked.iter().skip(part).step_by(of).collect();
    let mut wrong = String::new();
    for (at, some) in mine.chunks(12).enumerate() {
        let (mut subs, mut calls) = (format!("Private said As String\n{ASKED}"), String::from(DATA));
        for (at, chart) in some.iter().enumerate() {
            let _ = write!(
                subs,
                "Private Sub Chart{at}()\nDim c As Chart, e As Long\n{}\nsaid = said & IIf(e <> 0, \"error \" & e & \" \", \"\") & Look(c) & vbLf\nEnd Sub\n",
                chart[1],
            );
            let _ = writeln!(calls, "Chart{at}");
        }
        let backend = if at % 2 == 0 { calc_vba::Backend::Interpreter } else { calc_vba::Backend::Jit };
        let answer = run_with(&subs, &format!("{calls}r = said"), backend);
        let ours: Vec<_> = answer.lines().collect();
        assert_eq!(ours.len(), some.len(), "{} and the next: {answer}", some[0][0]);
        for (chart, ours) in some.iter().zip(ours) {
            let (excel, ours) = (parts(chart[2]), parts(ours));
            let differ: Vec<_> = excel.keys().chain(ours.keys().filter(|key| !excel.contains_key(*key))).filter(|key| excel.get(*key) != ours.get(*key)).copied().collect();
            if differ.join(" ") != known.get(chart[0]).copied().unwrap_or_default() {
                let _ = writeln!(wrong, "@@{}\t{}", chart[0], differ.join(" "));
                for key in differ {
                    let _ = writeln!(wrong, "    {key}: {:?}, in Excel {:?}", ours.get(key), excel.get(key));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "other differences than known-differences.tsv tells:\n{wrong}");
}

#[test]
fn styled_charts_1() {
    charts(0, 4);
}

#[test]
fn styled_charts_2() {
    charts(1, 4);
}

#[test]
fn styled_charts_3() {
    charts(2, 4);
}

#[test]
fn styled_charts_4() {
    charts(3, 4);
}
