//! Macro functions in fast-calc (docs/design/fast-calc/SPEC.md, 5.3): each is called and watched. One that works on its
//! arguments gives what an entry gives, and any other leaves the reason in place of a value.

use calc_host::value::{CalcValue, CellKey, CoreRef, GridArea};
use calc_host::*;

const MODULE: &str = r#"
Private Total As Long
Public Function Plain(ByVal x As Double) As Double
 Plain = x * x + 1
End Function
Public Function Looped(r As Range) As Double
 Dim c As Range, s As Double
 For Each c In r.Cells
  s = s + c.Value * 2
 Next
 Looped = s
End Function
Public Function UsesSum(r As Range) As Double
 UsesSum = Application.WorksheetFunction.Sum(r)
End Function
Public Function Beside(r As Range) As Double
 Beside = r.Offset(0, 1).Value
End Function
Public Function Hidden(ByVal x As Double) As Double
 Hidden = x + ActiveSheet.Range("B1").Value
End Function
Public Function Vol(ByVal x As Double) As Double
 Application.Volatile
 Vol = x + 1
End Function
Public Function VolIf(ByVal x As Double) As Double
 If x > 2.5 Then Application.Volatile
 VolIf = x + 1
End Function
Public Function NotVol(ByVal x As Double) As Double
 Application.Volatile False
 NotVol = x + 1
End Function
Public Function Place(ByVal x As Double) As String
 Place = Application.Caller.Address & x
End Function
Public Function Writes(ByVal x As Double) As Double
 ActiveSheet.Range("Z1").Value = x
 Writes = x
End Function
Public Function Fails(ByVal x As Double) As Double
 Fails = 1 / (x - 3)
End Function
Public Function Calls(ByVal x As Double) As Double
 Calls = Plain(x) + 1
End Function
Public Function Fills(ByVal x As Double) As Variant
 Fills = Array(x, x + 1, x + 2)
End Function
Public Function Coloured(r As Range) As Double
 Coloured = r.Interior.Color
End Function
Public Function Asks(ByVal x As Double) As String
 Asks = "calculation"
 On Error Resume Next
 Asks = Application.Run("DNACALC.PURPOSE")
End Function
Public Function Holds(ByVal x As Double) As Double
 Application.Run "DNACALC.HOLDBACK", "it pays somebody"
 Holds = x + 1
End Function
Public Function Counted(ByVal x As Double) As Double
 Total = Total + 1
 Counted = Total
End Function
"#;

fn settle(book: &mut HostSession) {
    while book.has_pending_calculation() {
        book.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
}

fn at(book: &HostSession, cell: &str) -> CellKey {
    let column = cell.bytes().next().unwrap() - b'A' + 1;
    CellKey::new(book.host().sheets()[0].id(), cell[1..].parse().unwrap(), column.into()).unwrap()
}

fn enter(book: &mut HostSession, cell: &str, text: &str) {
    let at = at(book, cell);
    assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted(), "{cell} {text}");
    settle(book);
}

fn exact(value: &CalcValue) -> String {
    match value.core_ref() {
        CoreRef::Number(number) => format!("{number} {:x}", number.to_bits()),
        _ => format!("{:?}", value.core()),
    }
}

fn shown(book: &HostSession, cell: &str) -> String {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at(book, cell)] }).unwrap();
    page.cells()[0].value().shown().map_or_else(|| "nothing".into(), |value| exact(&value))
}

fn book() -> HostSession {
    let backend = super::commands::backends().remove(0);
    let (mut book, _) = super::commands::project_with(MODULE, calc_macro_security::VbaPolicy::Guarded, backend);
    for (cell, text) in [
        ("A1", "2"), ("A2", "=A1*10"), ("A3", "5"), ("B1", "=A1*100"), ("D1", "Qty"), ("D2", "4001"), ("D3", "5000"),
        ("E2", "=D2>Plain(A1)+4000"), ("G2", "=D2>Vol(A1)+4000"),
    ] {
        enter(&mut book, cell, text);
    }
    book
}

/// What a trial of 3 in A1 gives C5 with this formula, and the book.
fn tried(formula: &str) -> (HostSession, Result<CalcValue, Obstacle>) {
    let mut book = book();
    enter(&mut book, "C5", formula);
    let answer = book.host().fast_calc([vec![(at(&book, "A1"), CalcValue::number(3.))]], &[at(&book, "C5")], || true).unwrap().remove(0).remove(0);
    (book, answer)
}

#[test]
fn a_macro_function_that_works_on_its_arguments_gives_what_an_entry_gives() {
    for formula in [
        "=Plain(A1)", "=SUM(Plain(A1),Plain(A1+1))", "=IFERROR(Plain(A1),-7)", "=IF(A1>100,Hidden(A1),A1)", "=Looped(A1:A3)",
        "=Looped(B1:B1)", "=UsesSum(A1:A3)", "=NotVol(A1)", "=Place(A1)", "=Fails(A1)", "=IFERROR(Fails(A1),-7)", "=Calls(A1)",
        "=SUM(Fills(A1))", "=DSUM(D1:D3,1,E1:E2)", "=LET(x,Plain(A1),x+1)", "=SUM(MAP(A1:A3,LAMBDA(x,Plain(x))))",
    ] {
        let (mut book, answer) = tried(formula);
        let answer = exact(&answer.unwrap_or_else(|met| panic!("{formula} {met:?}")));
        enter(&mut book, "A1", "3");
        assert_eq!(answer, shown(&book, "C5"), "{formula}");
    }
}

#[test]
fn a_macro_function_that_does_more_leaves_its_reason() {
    let cells = |first: &str, last: &str| {
        let book = book();
        Why::ReadsOtherCells(GridArea::new(at(&book, first), at(&book, last)).unwrap())
    };
    let rows = [
        ("=Vol(A1)", "Vol", Why::Volatile), ("=IFERROR(Vol(A1),-7)", "Vol", Why::Volatile), ("=VolIf(A1)", "VolIf", Why::Volatile),
        ("=Beside(A1)", "Beside", cells("B1", "B1")), ("=Hidden(A1)", "Hidden", Why::AsksTheWorkbook),
        ("=IFERROR(Hidden(A1),-7)", "Hidden", Why::AsksTheWorkbook), ("=Writes(A1)", "Writes", Why::AsksTheWorkbook),
        ("=Coloured(A1)", "Coloured", Why::AsksTheWorkbook), ("=LET(x,Vol(A1),1)", "Vol", Why::Volatile),
        ("=SUM(MAP(A1:A3,LAMBDA(x,Vol(x))))", "Vol", Why::Volatile),
    ];
    for (formula, function, why) in rows {
        let (book, answer) = tried(formula);
        let met = answer.expect_err(formula);
        assert_eq!((met.at, &met.why, &met.results), (at(&book, "C5"), &why, &vec![0]), "{formula}");
        assert!(met.function.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(function)), "{formula} {met:?}");
        assert_eq!(shown(&book, "Z1"), "nothing", "{formula} wrote in the sheet");
    }
}

/// A macro function asks what it is called for and ends a call without a value, with its reason.
#[test]
fn dc_5htuu__a_macro_function_hears_what_it_is_called_for_and_may_hold_back() {
    let mut book = book();
    enter(&mut book, "C5", "=Asks(A1)");
    enter(&mut book, "C6", "=IFERROR(Holds(A1),-7)");
    let word = |value: &CalcValue| match value.core_ref() {
        CoreRef::Text(text) => text.to_string_lossy(),
        _ => exact(value),
    };
    let page = project(book.host(), &ProjectionRequest { cells: vec![at(&book, "C5"), at(&book, "C6")] }).unwrap();
    let cells: Vec<_> = page.cells().iter().map(|cell| word(&cell.value().shown().unwrap())).collect();
    assert_eq!(cells, ["calculation".to_owned(), exact(&CalcValue::number(3.))]);
    let (input, results) = (at(&book, "A1"), [at(&book, "C5"), at(&book, "C6")]);
    let trial = || [(input, CalcValue::number(3.))].into();
    for (exploring, purpose) in [(false, "search"), (true, "exploring")] {
        let told = book.host().with_fast_calc_of(|fast| if exploring { fast.exploring() } else { fast }.trial(trial(), &results)).unwrap();
        assert_eq!(word(told[0].as_ref().unwrap()), purpose);
        assert_eq!(told[1].as_ref().unwrap_err().why, Why::HeldBack("it pays somebody".into()));
    }
}

/// What the last calculation showed is known without a call, and what only another value brings out is not.
#[test]
fn the_survey_knows_what_a_macro_did_in_the_last_calculation() {
    let survey = |formula: &str| {
        let mut book = book();
        enter(&mut book, "C5", formula);
        let told = book.host().with_fast_calc(|fast| fast.survey(&[at(&book, "A1")], &[at(&book, "C5")])).unwrap();
        let reasons = |list: &[Obstacle]| list.iter().map(|found| book.host().obstacle_sentence(found, found.at.sheet())).collect::<Vec<_>>();
        (reasons(&told.obstacles), reasons(&told.remarks), told.work.calls)
    };
    let none = Vec::<String>::new();
    assert_eq!(survey("=Plain(A1)"), (none.clone(), vec!["C5 calls Plain, which is a macro or an add-in function".into()], 1));
    assert_eq!(survey("=Vol(A1)"), (vec!["C5 calls Vol, which makes itself volatile".into()], none.clone(), 1));
    assert_eq!(survey("=VolIf(A1)"), (none.clone(), vec!["C5 calls VolIf, which is a macro or an add-in function".into()], 1));
    assert_eq!(survey("=Beside(A1)"), (vec!["C5 calls Beside, which reads B1. B1 isn't one of its arguments".into()], none.clone(), 1));
    assert_eq!(survey("=Hidden(A1)").0, ["C5 calls Hidden, which uses the workbook in another way than through its arguments"]);
}

/// A volatile function that no input reaches runs again in each calculation, so its value now is not the value then.
#[test]
fn a_volatile_macro_beside_the_path_stands_in_the_way() {
    let mut book = book();
    enter(&mut book, "C4", "=Vol(A3)");
    enter(&mut book, "C5", "=C4+A1");
    let (input, result, beside) = (at(&book, "A1"), at(&book, "C5"), at(&book, "C4"));
    let met = book.host().fast_calc([vec![(input, CalcValue::number(3.))]], &[result, at(&book, "B1")], || true).unwrap().remove(0);
    assert!(matches!(&met[0], Err(met) if met.at == beside && met.why == Why::Volatile), "{met:?}");
    assert_eq!(met[1], Ok(CalcValue::number(300.)));
    let told = book.host().with_fast_calc(|fast| fast.survey(&[input], &[result])).unwrap();
    assert!(matches!(&told.obstacles[..], [met] if met.at == beside && met.why == Why::Volatile), "{told:?}");
}

/// Each trial calls a function once for each formula that calls it.
#[test]
fn a_trial_calls_a_macro_once_for_each_formula() {
    let mut book = book();
    enter(&mut book, "C5", "=Counted(A1)");
    let before: f64 = shown(&book, "C5").split(' ').next().unwrap().parse().unwrap();
    let trials = (3..6).map(|value| vec![(at(&book, "A1"), CalcValue::number(f64::from(value)))]);
    let told = book.host().fast_calc(trials, &[at(&book, "C5")], || true).unwrap();
    assert_eq!(told, (1..=3).map(|call| vec![Ok(CalcValue::number(before + f64::from(call)))]).collect::<Vec<_>>());
}

/// A criterion of a D function is a formula of its own, and the reason names its cell.
#[test]
fn a_macro_in_a_criterion_is_found_where_it_stands() {
    let (book, answer) = tried("=DSUM(D1:D3,1,G1:G2)");
    let met = answer.unwrap_err();
    assert_eq!((met.at, met.why), (at(&book, "G2"), Why::Volatile));
}
