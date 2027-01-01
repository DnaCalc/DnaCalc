//! Solver set-ups from the names that Excel keeps, solved by the workbook's own formulas.

use super::trials::{at, open, send, settle, typed};
use calc_host::value::CellKey;
use calc_host::*;

/// Names as they stand in a set-up, without `solver_`. `typ` 1 is largest, 2 smallest, 3 a value; `rel` 1 at most, 2 equal,
/// 3 at least, 4 whole, 5 yes or no, 6 all different.
fn book(cells: &[(&str, &str)], names: &[(&str, &str)]) -> HostSession {
    let mut book = typed(cells);
    let sheet = at(&book, "A1").sheet();
    let edits = names.iter().map(|(name, formula)| CellEdit::SetName {
        name: format!("solver_{name}"),
        scope: NameScope::Sheet(sheet),
        formula: Some((*formula).into()),
    });
    send(&mut book, SkinIntent::Edit { edits: edits.collect() });
    settle(&mut book);
    book
}

fn set_up(book: &HostSession) -> SolverSetUp {
    book.host().solver_set_up(book.host().sheets()[0].id()).unwrap().expect("a set-up")
}

fn solved(book: &HostSession) -> SolverAnswer {
    book.host().solve(&set_up(book), &mut || true).unwrap()
}

fn refused(book: &HostSession) -> String {
    let host = book.host();
    host.solver_set_up(host.sheets()[0].id()).and_then(|found| host.solve(&found.unwrap(), &mut || true)).unwrap_err()
}

fn is(answer: &SolverAnswer, values: &[f64], objective: f64) {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
    assert_eq!(answer.end, SolverEnd::Solved, "{answer:?}");
    assert!(answer.values.len() == values.len() && answer.values.iter().zip(values).all(|(a, b)| near(*a, *b)), "{answer:?}");
    assert!(near(answer.objective.unwrap(), objective), "{answer:?}");
}

const LARGEST_B1: [(&str, &str); 4] = [("adj", "=Sheet1!$A$1"), ("opt", "=Sheet1!$B$1"), ("typ", "=1"), ("eng", "=2")];

fn largest_b1(cells: &[(&str, &str)], more: &[(&str, &str)]) -> HostSession {
    book(cells, &[&LARGEST_B1, more].concat())
}

#[test]
fn a_set_up_saved_by_excel() {
    let mut book = open(include_bytes!("fixtures/solver/saved-by-excel.xlsx").to_vec()).unwrap();
    settle(&mut book);
    let found = set_up(&book);
    let (a1, b1) = (at(&book, "A1"), at(&book, "B1"));
    assert_eq!(found, SolverSetUp {
        sheet: a1.sheet(),
        objective: Some((b1, SolverAim::Maximize)),
        changing: vec![a1],
        constraints: vec![SolverConstraint { left: vec![a1], must: SolverMust::Compare(SolverRelation::AtMost, SolverRight::Number(5.0)) }],
        method: SolverMethod::Linear,
        not_negative: true,
        precision: 1e-6,
        seconds: None,
    });
    // Excel's own Solver ends here too.
    is(&solved(&book), &[5.0], 11.0);
    assert_eq!(typed(&[]).host().solver_set_up(a1.sheet()), Ok(None));
}

/// A save by our engine after an edit keeps every name of the set-up.
#[test]
fn a_save_keeps_the_set_up() {
    let mut book = open(include_bytes!("fixtures/solver/saved-by-excel.xlsx").to_vec()).unwrap();
    settle(&mut book);
    let before = book.host().defined_names().to_vec();
    assert_eq!(before.iter().filter(|name| name.hidden && name.name.starts_with("solver_")).count(), 11);
    let d9 = at(&book, "D9");
    send(&mut book, SkinIntent::EnterCell { at: d9, text: "edited".into() });
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let saved = open(saved).unwrap();
    assert_eq!(saved.host().defined_names(), before);
}

#[test]
fn whole_numbers_and_yes_or_no() {
    let cells = [("A1", "1"), ("B1", "=2*A1+1")];
    let from_zero = [("num", "=3"), ("lhs1", "=Sheet1!$A$1"), ("rel1", "=3"), ("rhs1", "=0"), ("lhs2", "=Sheet1!$A$1"), ("rel2", "=1"), ("lhs3", "=Sheet1!$A$1")];
    let whole = [&from_zero[..], &[("rhs2", "=2.5"), ("rel3", "=4"), ("rhs3", "=\"integer\"")]].concat();
    is(&solved(&largest_b1(&cells, &whole)), &[2.0], 5.0);
    let yes_or_no = [&from_zero[..], &[("rhs2", "=75%"), ("rel3", "=5"), ("rhs3", "=\"binary\"")]].concat();
    is(&solved(&largest_b1(&cells, &yes_or_no)), &[0.0], 1.0);
    let different = [&from_zero[..], &[("rhs2", "=5"), ("rel3", "=6"), ("rhs3", "=\"AllDifferent\"")]].concat();
    assert!(refused(&largest_b1(&cells, &different)).contains("all different"));
}

#[test]
fn several_areas_and_both_sides_in_cells() {
    // Two products in different places, with what there is of two materials beside what is used.
    let cells = [
        ("A1", "0"), ("A2", "0"), ("C5", "0"), ("B1", "=3*A1+5*A2+C5"),
        ("D1", "=A1+C5"), ("D2", "=2*A2"), ("D3", "=3*A1+2*A2"), ("E1", "4"), ("E2", "12"), ("E3", "18"),
    ];
    let names = [
        ("adj", "=Sheet1!$A$1:$A$2,Sheet1!$C$5"), ("opt", "=Sheet1!$B$1"), ("typ", "=1"), ("neg", "=1"), ("num", "=1"),
        ("lhs1", "=Sheet1!$D$1:$D$3"), ("rel1", "=1"), ("rhs1", "=Sheet1!$E$1:$E$3"),
        // Deleted constraints that Excel left behind.
        ("lhs2", "=Sheet1!$A$1"), ("rel2", "=3"), ("rhs2", "=100"), ("lhs3", "=#REF!"), ("rel3", "=1"), ("rhs3", "=0"),
    ];
    is(&solved(&book(&cells, &names)), &[2.0, 6.0, 2.0], 38.0);
    let uneven = book(&cells, &[&names[..], &[("rhs1", "=Sheet1!$E$1:$E$2")]].concat());
    assert!(refused(&uneven).contains("different numbers of cells"));
}

/// As Excel answered: a limit on the cell itself counts as its lower limit, and one on a formula with its value doesn't.
#[test]
fn cells_without_a_lower_limit_stay_at_zero() {
    let cells = [("A1", "1"), ("B1", "=A1"), ("C1", "=A1")];
    let least = |cell: &'static str, neg: &'static str| {
        [("adj", "=Sheet1!$A$1"), ("opt", "=Sheet1!$B$1"), ("typ", "=2"), ("num", "=1"), ("lhs1", cell), ("rel1", "=3"), ("rhs1", "=-5"), ("neg", neg)]
    };
    for (cell, neg, expected) in [("=Sheet1!$A$1", "=1", -5.0), ("=Sheet1!$A$1", "=2", -5.0), ("=Sheet1!$C$1", "=1", 0.0), ("=Sheet1!$C$1", "=2", -5.0)] {
        is(&solved(&book(&cells, &least(cell, neg))), &[expected], expected);
    }
}

#[test]
fn a_badly_scaled_model() {
    // Excel's Solver stops at 1 here.
    let cells = [("A1", "0"), ("A2", "0"), ("B1", "=0.000001*A1+1000000*A2"), ("C1", "=0.000001*A1"), ("C2", "=1000000*A2")];
    let names = [("adj", "=Sheet1!$A$1:$A$2"), ("neg", "=1"), ("num", "=1"), ("lhs1", "=Sheet1!$C$1:$C$2"), ("rel1", "=1"), ("rhs1", "=1")];
    is(&solved(&largest_b1(&cells, &names)), &[1e6, 1e-6], 2.0);
}

#[test]
fn a_value_to_reach() {
    let names = [("adj", "=Sheet1!$A$1"), ("opt", "=Sheet1!$B$1"), ("typ", "=3"), ("val", "=10")];
    is(&solved(&book(&[("A1", ""), ("B1", "=4*A1-2")], &names)), &[3.0], 10.0);
}

#[test]
fn no_answer_says_why() {
    let end = |cells: &[(&str, &str)], more: &[(&str, &str)]| {
        let book = largest_b1(cells, more);
        (solved(&book).end, at(&book, "B1"))
    };
    let rising = [("A1", "1"), ("B1", "=A1+1")];
    assert_eq!(end(&rising, &[]).0, SolverEnd::Unbounded);
    let both = [("num", "=2"), ("lhs1", "=Sheet1!$A$1"), ("rel1", "=3"), ("rhs1", "=2"), ("lhs2", "=Sheet1!$A$1"), ("rel2", "=1"), ("rhs2", "=1")];
    assert_eq!(end(&rising, &both).0, SolverEnd::Infeasible);
    for bent in ["=(A1-2)^2", "=ABS(A1-3)", "=MAX(A1,2)", "=ROUND(A1,0)", "=IF(A1>5,A1,2*A1)", "=1/0", "=\"text\""] {
        let (end, b1) = end(&[("A1", "1"), ("B1", bent)], &both);
        assert_eq!(end, SolverEnd::NotLinear(b1), "{bent}");
    }
    let book = |names: &[(&str, &str)]| largest_b1(&rising, names);
    assert!(refused(&book(&[("num", "=1"), ("lhs1", "=Sheet1!$A$1"), ("rel1", "=1"), ("rhs1", "=#REF!")])).contains("deleted"));
    assert!(refused(&book(&[("num", "=1"), ("lhs1", "=Sheet1!$A$1"), ("rel1", "=1"), ("rhs1", "=Sheet1!$B$1*2")])).contains("formula"));
    assert!(refused(&book(&[("num", "=1"), ("lhs1", "=Sheet1!$A$1"), ("rel1", "=1")])).contains("isn't complete"));
    assert!(refused(&book(&[("num", "=1"), ("lhs1", "=Sheet1!$B$1"), ("rel1", "=4")])).contains("B1 must be a whole number"));
    assert!(refused(&book(&[("num", "=1+1")])).contains("number of constraints"));
    assert!(refused(&book(&[("adj", "=Sheet1!$A:$D")])).contains("too many cells"));
}

/// Before Excel 2010 a set-up had no method, only whether to assume a linear model.
#[test]
fn a_set_up_from_an_older_excel() {
    let method = |names: &[(&str, &str)]| set_up(&book(&[("A1", "1"), ("B1", "=A1")], &[&LARGEST_B1[..3], names].concat())).method;
    assert_eq!(method(&[("lin", "=1")]), SolverMethod::Linear);
    assert_eq!(method(&[("lin", "=2")]), SolverMethod::Smooth);
    assert_eq!(method(&[("lin", "=1"), ("eng", "=3")]), SolverMethod::Evolutionary);
}

/// A search writes nothing.
#[test]
fn the_workbook_stays_as_it_is() {
    let book = largest_b1(&[("A1", "1"), ("B1", "=2*A1")], &[("num", "=1"), ("lhs1", "=Sheet1!$A$1"), ("rel1", "=1"), ("rhs1", "=5")]);
    let revision = book.host().revision();
    is(&solved(&book), &[5.0], 10.0);
    let a1: CellKey = at(&book, "A1");
    assert_eq!((book.host().revision(), book.host().model().cell(a1)), (revision, Some(&CellInput::Number(FiniteNumber::new(1.0).unwrap()))));
}
