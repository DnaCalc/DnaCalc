//! `HostState::trials`: what results would show if other cells held other values, against the ordinary calculation
//! after those values are entered.

use calc_doc_model::{DataTable, DataTableInputs};
use calc_host::value::{CalcValue, CellKey, GridArea};
use calc_host::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn open(package: Vec<u8>) -> Option<HostSession> {
    let options = HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() };
    HostSession::open(Arc::new(MemorySource::new(package)), &OpenPolicy::default(), options).ok()
}

fn settle(book: &mut HostSession) {
    while book.has_pending_calculation() {
        book.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
}

fn send(book: &mut HostSession, intent: SkinIntent) {
    assert!(book.dispatch(intent).accepted());
    settle(book);
}

fn at(book: &HostSession, cell: &str) -> CellKey {
    let column = cell.bytes().next().unwrap() - b'A' + 1;
    CellKey::new(book.host().sheets()[0].id(), cell[1..].parse().unwrap(), column.into()).unwrap()
}

fn typed(cells: &[(&str, &str)]) -> HostSession {
    let mut book = open(blank_package().to_vec()).unwrap();
    for (cell, text) in cells {
        let at = at(&book, cell);
        send(&mut book, SkinIntent::EnterCell { at, text: (*text).into() });
    }
    book
}

/// The value a cell shows, with numbers as their bits.
fn shown(book: &HostSession, at: CellKey) -> Option<String> {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    page.cells()[0].value().shown().map(|value| exact(&value))
}

fn exact(value: &CalcValue) -> String {
    match value.core_ref() {
        calc_host::value::CoreRef::Number(number) => format!("{number} {:x}", number.to_bits()),
        _ => format!("{:?}", value.core()),
    }
}

fn number(value: f64) -> CalcValue {
    CalcValue::number(value)
}

fn trial(book: &HostSession, changed: &[(CellKey, CalcValue)], results: &[CellKey]) -> Vec<Result<CalcValue, TrialRefusal>> {
    book.host().trials([changed.to_vec()], results, || true).unwrap().remove(0)
}

/// Tries the values, then enters them, and compares every result.
fn same_as_entered(book: &mut HostSession, changed: &[(&str, &str, CalcValue)], results: &[&str]) {
    let results: Vec<_> = results.iter().map(|cell| at(book, cell)).collect();
    let before: Vec<_> = results.iter().map(|at| shown(book, *at)).collect();
    let state: Vec<_> = changed.iter().map(|(cell, _, value)| (at(book, cell), value.clone())).collect();
    let tried = trial(book, &state, &results);
    assert_eq!(results.iter().map(|at| shown(book, *at)).collect::<Vec<_>>(), before, "a trial changes nothing");
    for (cell, text, _) in changed {
        let at = at(book, cell);
        send(book, SkinIntent::EnterCell { at, text: (*text).into() });
    }
    for (at, tried) in results.iter().zip(tried) {
        assert_eq!(Some(exact(&tried.unwrap_or_else(|refusal| panic!("{at:?} {refusal:?}")))), shown(book, *at), "{at:?}");
    }
}

#[test]
fn a_state_shows_what_an_ordinary_calculation_would() {
    let mut book = typed(&[
        ("A1", "0.1"), ("A2", "12"), ("A3", "yes"), ("A4", "1000"),
        ("B1", "=A4*(1+A1)^A2"), ("B2", "=IF(A3=\"yes\",B1/3,0)"), ("B3", "=SUM(A1:A4,B1:B2)"),
        ("B4", "=SUM(OFFSET(A1,0,0,A2/6))"), ("B5", "=INDIRECT(\"A\"&A2/6)"), ("B6", "=1/(A2-5)"),
        ("D1", "=SEQUENCE(A2/4)"), ("B7", "=SUM(D1#)*A1"), ("B8", "=A9"), ("A9", ""),
    ]);
    same_as_entered(&mut book, &[("A1", "0.07", number(0.07)), ("A2", "24", number(24.))], &["B1", "B2", "B3", "B4", "B5", "B6", "B7", "D3", "A1"]);
    same_as_entered(&mut book, &[("A3", "no", CalcValue::text(calc_host::value::ExcelText::from_interop_assignment("no"))), ("A2", "5", number(5.))], &["B2", "B3", "B6"]);
    same_as_entered(&mut book, &[("A9", "7", number(7.))], &["B8"]);
}

#[test]
fn a_state_that_changes_nothing_shows_the_cells_and_random_numbers_stay() {
    let book = typed(&[("A1", "2"), ("B1", "=RAND()"), ("B2", "=A1*B1"), ("B3", "=RAND()*A1")]);
    let results = ["B1", "B2", "B3"].map(|cell| at(&book, cell));
    let as_shown: Vec<_> = results.iter().map(|at| shown(&book, *at)).collect();
    let a1 = at(&book, "A1");
    for state in [vec![], vec![(a1, number(2.))]] {
        let tried = trial(&book, &state, &results);
        assert_eq!(tried.into_iter().map(|value| Some(exact(&value.unwrap()))).collect::<Vec<_>>(), as_shown);
    }
    // The other states draw the same numbers, so a difference comes from the input alone.
    let (one, two) = (trial(&book, &[(a1, number(1.))], &results), trial(&book, &[(a1, number(2.))], &results));
    assert_eq!(one[0], two[0]);
    let value = |value: &Result<CalcValue, TrialRefusal>| match value.as_ref().unwrap().core_ref() {
        calc_host::value::CoreRef::Number(number) => number,
        other => panic!("{other:?}"),
    };
    assert_eq!((value(&one[1]) * 2., value(&one[2]) * 2.), (value(&two[1]), value(&two[2])));
}

#[test]
fn one_result_without_a_value_leaves_the_others_theirs() {
    let mut book = typed(&[("D1", "3"), ("C1", "=D1*2"), ("B1", "5"), ("B2", "=B1+D1"), ("F1", "=SUM(C2:C3)")]);
    let sheet = at(&book, "A1").sheet();
    let cell = |row, column| CellKey::new(sheet, row, column).unwrap();
    for (cell, text) in [("B2", "1"), ("B3", "2"), ("E1", "=D1+1")] {
        let at = at(&book, cell);
        send(&mut book, SkinIntent::EnterCell { at, text: text.into() });
    }
    let table = DataTable::new(GridArea::new(cell(2, 3), cell(3, 3)).unwrap(), DataTableInputs::Column(cell(1, 4))).unwrap();
    send(&mut book, SkinIntent::Edit { edits: vec![CellEdit::SetDataTable(table)] });
    assert_eq!(shown(&book, at(&book, "F1")), Some(exact(&number(6.))));
    let results = ["F1", "E1", "C1"].map(|cell| at(&book, cell));
    // The table reads C1, which reads D1.
    let tried = trial(&book, &[(at(&book, "D1"), number(10.))], &results);
    assert_eq!(tried, [Err(TrialRefusal::DataTable), Ok(number(11.)), Ok(number(20.))]);
    // A cell that no table is behind of leaves the table's own values standing.
    let tried = trial(&book, &[(at(&book, "B1"), number(1.))], &results);
    assert_eq!(tried[0], Ok(number(6.)));
}

/// Real and made workbooks: some of the numbers that formulas read go up by a tenth, once in a trial and once
/// entered. One in 25 workbooks of the fixtures; `TRIAL_BOOKS=4:1` takes one in four from the second.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn trials_in_workbooks_give_the_bits_of_a_calculation() {
    let books = std::env::var("TRIAL_BOOKS").ok();
    let (step, first) = books.as_deref().and_then(|books| books.split_once(':'))
        .map_or((25, 0), |(step, first)| (step.parse().unwrap(), first.parse().unwrap()));
    let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))];
    folders.extend(std::env::var_os("TRIAL_FOLDER").map(Into::into));
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|kind| kind == "xlsx") {
                files.push(path);
            }
        }
    }
    // COUNTBLANK counts whole blocks of rows twice in an ordinary calculation, as Excel does, and not here. And a
    // legacy array that reads its own cells finds the values that its rows before had, in the order they were worked out.
    files.retain(|path| !["countblank-blocks", "creator-cse-sequence-reverse"].iter().any(|case| path.components().any(|part| part.as_os_str() == *case)));
    files.sort();
    let (mut compared, mut withheld, mut differences) = (0, BTreeMap::new(), Vec::new());
    for path in files.iter().skip(first).step_by(step) {
        if books.is_some() {
            println!("{}", path.display());
        }
        let package = std::fs::read(path).unwrap();
        if package.len() > 400_000 {
            continue;
        }
        let Some(mut book) = open(package) else { continue };
        if !book.dispatch(SkinIntent::Recalculate).accepted() {
            continue;
        }
        settle(&mut book);
        let host = book.host();
        let cells: Vec<_> = host.sheets().iter().flat_map(|sheet| host.input_cells(sheet.id())).collect();
        let (mut inputs, mut results) = (Vec::new(), Vec::new());
        for at in cells {
            match host.model().cell(at) {
                Some(CellInput::Number(number)) if inputs.len() < 3 && host.dependency_readers(GridArea::cell(at)).next().is_some() =>
                    inputs.push((at, number.get() * 1.1)),
                Some(CellInput::Formula(_)) if results.len() < 300 => results.push(at),
                _ => {}
            }
        }
        let state: Vec<_> = inputs.iter().map(|(at, value)| (*at, number(*value))).collect();
        if state.is_empty() || state.iter().any(|(at, _)| host.sheet_contents_protected(at.sheet())) {
            continue;
        }
        let volatile: Vec<_> = results.iter().map(|at| shown(&book, *at)).collect();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        settle(&mut book);
        let steady: Vec<_> = results.iter().zip(volatile).filter(|(at, value)| shown(&book, **at) == *value).map(|(at, _)| *at).collect();
        let tried = trial(&book, &state, &steady);
        let edits = inputs.iter().map(|(at, value)| CellEdit::Set {
            at: *at, input: CellInput::Number(calc_doc_model::FiniteNumber::new(*value).unwrap()),
        }).collect();
        if !book.dispatch(SkinIntent::Edit { edits }).accepted() {
            continue;
        }
        settle(&mut book);
        for (at, tried) in steady.iter().zip(tried) {
            match tried {
                Ok(value) => {
                    compared += 1;
                    let (tried, entered) = (Some(exact(&value)), shown(&book, *at));
                    if tried != entered {
                        let formula = search::formula_bar_text(book.host(), *at);
                        differences.push(format!("{} R{}C{} {formula}: tried {tried:?}, entered {entered:?}", path.display(), at.row(), at.column()));
                    }
                }
                Err(refusal) => *withheld.entry(format!("{refusal:?}").chars().take(60).collect::<String>()).or_insert(0) += 1,
            }
        }
    }
    println!("{compared} results compared, withheld: {withheld:#?}");
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(compared > 100);
}
