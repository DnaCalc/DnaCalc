//! `HostState::fast_calc`: what results would show if other cells held other values, against the ordinary calculation
//! after those values are entered.

use calc_doc_model::{CellInput, DataTable, DataTableInputs, FiniteNumber};
use calc_host::value::{CalcValue, CellKey, GridArea};
use calc_host::*;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) fn open(package: Vec<u8>) -> Option<HostSession> {
    let options = HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() };
    HostSession::open(Arc::new(MemorySource::new(package)), &OpenPolicy::default(), options).ok()
}

pub(crate) fn settle(book: &mut HostSession) {
    while book.has_pending_calculation() {
        book.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
}

pub(crate) fn send(book: &mut HostSession, intent: SkinIntent) {
    assert!(book.dispatch(intent).accepted());
    settle(book);
}

pub(crate) fn at(book: &HostSession, cell: &str) -> CellKey {
    let column = cell.bytes().next().unwrap() - b'A' + 1;
    CellKey::new(book.host().sheets()[0].id(), cell[1..].parse().unwrap(), column.into()).unwrap()
}

pub(crate) fn typed(cells: &[(&str, &str)]) -> HostSession {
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

fn stops(at: CellKey, function: Option<&str>, why: Why, result: usize) -> Obstacle {
    Obstacle { at, function: function.map(str::to_owned), why, results: vec![result] }
}

fn trial(book: &HostSession, changed: &[(CellKey, CalcValue)], results: &[CellKey]) -> Vec<Result<CalcValue, Obstacle>> {
    book.host().fast_calc([changed.to_vec()], results, || true).unwrap().remove(0)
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
    let value = |value: &Result<CalcValue, Obstacle>| match value.as_ref().unwrap().core_ref() {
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
    assert_eq!(tried, [Err(stops(at(&book, "C2"), None, Why::DataTable, 0)), Ok(number(11.)), Ok(number(20.))]);
    // A cell that no table is behind of leaves the table's own values standing.
    let tried = trial(&book, &[(at(&book, "B1"), number(1.))], &results);
    assert_eq!(tried[0], Ok(number(6.)));
}

/// Books, values and results of an independent review of the engine: each trial gives what entering the values gives,
/// and what a calculation of every formula gives after that.
#[test]
fn arrays_meet_grow_and_make_way_in_a_trial() {
    type Row<'a> = (&'a [(&'a str, &'a str)], &'a [(&'a str, &'a str)], &'a [&'a str]);
    let spills = [("D1", "1"), ("B1", "=SEQUENCE(D1)"), ("A2", "=SEQUENCE(1,D1,10)"), ("E1", "=SUM(A1:C3)")];
    let blocked = [("B2", "9"), ("B1", "=SEQUENCE(2)"), ("D1", "=SUM(B1:B2)"), ("E1", "=B2+1")];
    let boxed = [
        ("A1", "1"), ("A2", "2"), ("B1", "3"), ("B2", "7"),
        ("C1", "=INDEX(GROUPBY(A1:A2,B1:B2,LAMBDA(x,x),0,0),1,2)"), ("D1", "=C2+0"),
    ];
    let subtotals = [
        ("A1", "3"), ("A2", "7"), ("D1", "1"),
        ("B1", "=BYROW(OFFSET(A1,0,0,D1,1),LAMBDA(r,SUBTOTAL(9,r)))"), ("C1", "=SUBTOTAL(9,B2:B3)"), ("E1", "=SUM(B1:B3)"),
    ];
    let taken = [("D1", "2"), ("B1", "=SEQUENCE(D1)"), ("A2", "=SEQUENCE(1,2,10)"), ("E1", "=B2&A2")];
    let shapes = [("B1", "=SEQUENCE(2)"), ("D1", "=ROWS(B1#)"), ("E1", "=IFERROR(SUM(B1#),-1)"), ("A3", "=SEQUENCE(1,2,5)")];
    let rows: [Row; 22] = [
        // The array's own cell gets a value, and the array that waited for a cell of it does not notice.
        (&shapes, &[("B1", "9")], &["B1", "B2", "D1", "E1", "B3"]),
        (&shapes, &[("B2", "9")], &["B1", "B2", "D1", "E1", "B3"]),
        (&shapes, &[("B3", "9")], &["A3", "B3", "B1"]),
        // Three arrays, each after the one before it.
        (
            &[("D9", "1"), ("A3", "=SEQUENCE(1,D9,10)"), ("B1", "=SEQUENCE(D9+1)"), ("C2", "=SEQUENCE(D9)"), ("E3", "=B3&C3")],
            &[("D9", "3")],
            &["E3", "A3", "B1", "C2", "C4"],
        ),
        // One that fills the cell already keeps it, though the other comes first.
        (
            &[("D1", "1"), ("A2", "=SEQUENCE(1,D1+1,10)"), ("B1", "=SEQUENCE(D1)"), ("E1", "=SUM(A2#)")],
            &[("D1", "2")],
            &["E1", "A2", "B1", "B2"],
        ),
        // An array reads another that stands in its way.
        (
            &[("D1", "1"), ("B1", "=SEQUENCE(D1)"), ("A2", "=B1:B2+D1"), ("C1", "=SUM(A2:A3)")],
            &[("D1", "2")],
            &["A2", "A3", "B2", "C1"],
        ),
        // Two arrays grow into B2: the first in the order of the calculation has it.
        (&spills, &[("D1", "2")], &["B1", "A2", "B2", "E1"]),
        (&spills, &[("D1", "2")], &["B2"]),
        (&spills, &[("D1", "2")], &["A2", "B1"]),
        (&spills, &[("D1", "3")], &["C2", "A2", "B3", "E1"]),
        // An array leaves a cell that another waits for.
        (&taken, &[("D1", "1")], &["B1", "A2", "B2", "E1"]),
        (&taken, &[("D1", "1")], &["E1"]),
        // The changed cell stands in an array's way, or no longer does.
        (&blocked, &[("B2", "")], &["B1", "B2", "D1", "E1"]),
        (&blocked, &[("B2", "")], &["E1"]),
        (&blocked, &[("B2", "5")], &["B1", "B2", "D1", "E1"]),
        (&blocked[1..], &[("B2", "9")], &["B1", "B2", "D1", "E1"]),
        (&blocked[1..], &[("B1", "9")], &["B1", "B2", "D1", "E1"]),
        (&[("A1", "1"), ("B1", "=SEQUENCE(A1)"), ("C1", "=B2+0")], &[("A1", "2"), ("B2", "")], &["B1", "B2", "C1"]),
        (&[("A1", "1"), ("B2", "4"), ("B1", "=SEQUENCE(A1)"), ("C1", "=B2+0")], &[("A1", "2"), ("B2", "")], &["B1", "B2", "C1"]),
        // An array in one cell stays in it, and a function's value shows as it does in a cell.
        (&boxed, &[("A2", "1")], &["C1", "C2", "D1"]),
        (&[("A1", "1"), ("B1", "=IF(A1=1,2,LAMBDA(x,x+A1))"), ("C1", "=IFERROR(B1+1,-1)")], &[("A1", "2")], &["B1", "C1"]),
        // SUBTOTAL leaves out what an array of SUBTOTALs fills in the trial.
        (&subtotals, &[("D1", "2")], &["C1", "B2", "E1"]),
    ];
    let mut wrong = Vec::new();
    for (cells, changed, results) in rows {
        let mut book = typed(cells);
        wrong.extend(unlike_entered(&mut book, changed, results).map(|what| format!("{changed:?} in {cells:?}: {what}")));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Small sheets of arrays that grow, shrink and stand in each other's way: a trial gives what an entry gives, or
/// nothing. `TRIAL_SHEETS=2000` makes that many.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn trials_among_arrays_give_what_an_entry_gives() {
    let count = std::env::var("TRIAL_SHEETS").ok().and_then(|count| count.parse().ok()).unwrap_or(60u64);
    let (mut wrong, mut refused, mut asked) = (Vec::new(), 0, 0);
    for seed in 0..count {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut pick = |choices: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) % choices
        };
        let place = |n: u64| format!("{}{}", char::from(b'A' + (n % 5) as u8), n / 5 + 1);
        let mut cells = vec![("G1".to_string(), (1 + pick(2)).to_string()), ("G2".to_string(), (1 + pick(2)).to_string())];
        for _ in 0..3 + pick(4) {
            let (at, input, other) = (place(pick(20)), format!("G{}", 1 + pick(2)), place(pick(20)));
            let text = match pick(8) {
                0 | 1 => format!("=SEQUENCE({input})"),
                2 | 3 => format!("=SEQUENCE(1,{input},10)"),
                4 => format!("=SEQUENCE({input},{input}+1,20)"),
                5 => format!("=N({other})+{input}"),
                6 => format!("=SEQUENCE(2)*N({other})"),
                _ => "7".to_string(),
            };
            if !cells.iter().any(|(taken, _)| *taken == at) {
                cells.push((at, text));
            }
        }
        let (some, one) = (place(pick(20)), place(pick(20)));
        cells.extend([("H1".into(), "=SUM(A1:E5)".into()), ("H2".into(), format!("=IFERROR(SUM({some}#),-1)")), ("H3".into(), format!("={one}"))]);
        let cells: Vec<_> = cells.iter().map(|(at, text)| (at.as_str(), text.as_str())).collect();
        let changed = match pick(4) {
            0 => (place(pick(20)), ["", "9"][pick(2) as usize].to_string()),
            _ => (format!("G{}", 1 + pick(2)), (1 + pick(3)).to_string()),
        };
        let mut book = typed(&cells);
        let results: Vec<_> = ["H1", "H2", "H3"].into_iter().map(String::from).chain((0..25).map(place)).collect();
        let results: Vec<_> = results.iter().map(|cell| at(&book, cell)).collect();
        let input = at(&book, &changed.0);
        let value = changed.1.parse().map_or_else(|_| CalcValue::empty(), number);
        let tried: Vec<_> = results.iter().map(|at| trial(&book, &[(input, value.clone())], &[*at]).remove(0)).collect();
        let together = trial(&book, &[(input, value)], &results);
        send(&mut book, SkinIntent::EnterCell { at: input, text: changed.1.clone() });
        for ((at, tried), together) in results.iter().zip(tried).zip(together) {
            asked += 1;
            let entered = shown(&book, *at).unwrap_or_else(|| exact(&CalcValue::empty()));
            for tried in [tried, together] {
                match tried {
                    Ok(value) if exact(&value) == entered => {}
                    Ok(value) => wrong.push(format!("{seed}: {changed:?} in {cells:?}: {at:?} tried {} entered {entered}", exact(&value))),
                    Err(_) => refused += 1,
                }
            }
        }
    }
    println!("{asked} cells, {refused} answers refused, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{:#?}", &wrong[..wrong.len().min(12)]);
    assert!(refused * 10 < asked, "{refused} of {asked}");
}

/// Tries the values, enters them, and calculates every formula: what is not the same.
fn unlike_entered(book: &mut HostSession, changed: &[(&str, &str)], results: &[&str]) -> Option<String> {
    let results: Vec<_> = results.iter().map(|cell| at(book, cell)).collect();
    let value = |text: &str| text.parse().map_or_else(|_| CalcValue::empty(), number);
    let state: Vec<_> = changed.iter().map(|(cell, text)| (at(book, cell), value(text))).collect();
    let empty = Some(exact(&CalcValue::empty()));
    let tried: Vec<_> = trial(book, &state, &results)
        .into_iter()
        .map(|tried| Some(tried.map_or_else(|refusal| format!("{refusal:?}"), |value| exact(&value))))
        .collect();
    let read = |book: &HostSession| results.iter().map(|at| shown(book, *at).or_else(|| empty.clone())).collect::<Vec<_>>();
    for (cell, text) in changed {
        let at = at(book, cell);
        send(book, SkinIntent::EnterCell { at, text: (*text).into() });
    }
    let entered = read(book);
    send(book, SkinIntent::Calculate { scope: CalcScope::Workbook, selection: EvalSelection::ForceAll });
    let full = read(book);
    (tried != entered || entered != full).then(|| format!("\n tried {tried:?}\n entered {entered:?}\n full {full:?}"))
}

/// Under manual calculation a cell may show a value that no longer holds. A trial that reads it calculates it.
#[test]
fn a_trial_reads_no_value_that_waits_for_a_calculation() {
    let mut book = typed(&[("A1", "0"), ("C1", "2"), ("D1", "=C1*2"), ("E1", "=IF(A1,D1,7)")]);
    send(&mut book, SkinIntent::SetCalcMode(CalcMode::Manual));
    // A program's change, which calculates nothing.
    let c1 = at(&book, "C1");
    send(&mut book, SkinIntent::Edit { edits: vec![CellEdit::Set { at: c1, input: CellInput::Number(FiniteNumber::new(4.).unwrap()) }] });
    assert_eq!(shown(&book, at(&book, "D1")), Some(exact(&number(4.))));
    let tried = trial(&book, &[(at(&book, "A1"), number(1.))], &[at(&book, "E1")]);
    assert_eq!(tried, [Ok(number(8.))]);
}

/// Under precision as displayed a cell keeps of a number what it shows, also of one that is tried.
#[test]
fn a_tried_number_is_what_the_cell_would_show() {
    let mut book = typed(&[("A1", "1"), ("B1", "=A1*10")]);
    let a1 = at(&book, "A1");
    let patch = FormatPatch { number_format: Some("0.0".into()), ..Default::default() };
    send(&mut book, SkinIntent::Command(WorkbookCommand::FormatCells { areas: vec![GridArea::cell(a1)], patch }));
    send(&mut book, SkinIntent::SetDisplayedPrecision);
    same_as_entered(&mut book, &[("A1", "1.24", number(1.24))], &["A1", "B1"]);
    assert_eq!(shown(&book, at(&book, "B1")), Some(exact(&number(12.))));
}

/// A data table keeps its values in a trial, so a formula that finds one of its cells through a computed address has
/// no value either.
#[test]
fn a_table_cell_behind_a_computed_address_has_no_value_in_a_trial() {
    let mut book = typed(&[
        ("D1", "3"), ("D2", "4"), ("C1", "=D1*D2"), ("B2", "1"), ("B3", "2"),
        ("F1", "=IF(D2=4,0,INDIRECT(\"C2\"))"), ("F2", "=C2"), ("F3", "=IF(D2=4,0,INDIRECT(\"B2\"))"),
    ]);
    let (first, last, input) = (at(&book, "C2"), at(&book, "C3"), at(&book, "D1"));
    let table = DataTable::new(GridArea::new(first, last).unwrap(), DataTableInputs::Column(input)).unwrap();
    send(&mut book, SkinIntent::Edit { edits: vec![CellEdit::SetDataTable(table)] });
    let results = ["F1", "F2", "F3", "C1"].map(|cell| at(&book, cell));
    let tried = trial(&book, &[(at(&book, "D2"), number(5.))], &results);
    let table = |result| Err(stops(at(&book, "C2"), None, Why::DataTable, result));
    assert_eq!(tried, [table(0), table(1), Ok(number(1.)), Ok(number(15.))]);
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
    // A legacy array that reads its own cells finds the values that its rows before had, in the order they were worked
    // out.
    files.retain(|path| path.components().all(|part| part.as_os_str() != "creator-cse-sequence-reverse"));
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

/// What a function counts or finds beside the cells it reads takes the tried values in, as after an entry.
#[test]
fn counts_of_blocks_and_the_last_row_take_the_tried_values_in() {
    let cells = [
        ("A1", "1"), ("A5000", "2"), ("J9", "=COUNTBLANK(A1:C100)"),
        ("D1", "Sold"), ("D2", "4"), ("D3", "5"), ("F1", "x"), ("F2", "=H30<0"), ("J10", "=DCOUNT(D1:D60,1,F1:F2)"),
    ];
    for (cell, text, value) in [("A1", "", CalcValue::empty()), ("A5000", "", CalcValue::empty()), ("B200", "3", number(3.)), ("H30", "-1", number(-1.))] {
        same_as_entered(&mut typed(&cells), &[(cell, text, value)], &["J9", "J10"]);
    }
}

/// Every kind of value a cell holds, entered by a program, and what the engine refuses as an input.
#[test]
fn every_type_of_value_is_tried_as_a_cell_would_hold_it() {
    use calc_host::value::{ExcelText, WorksheetErrorCode};
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    let mut values = vec![number(5.), number(-0.), number(1e-310), number(f64::MAX), text("5"), text("yes"), text(""), CalcValue::logical(true), CalcValue::empty()];
    values.extend(WorksheetErrorCode::all().into_iter().filter(|code| *code != WorksheetErrorCode::Busy).map(CalcValue::error));
    let formulas = [
        ("B1", "=A1"), ("B2", "=TYPE(A1)"), ("B3", "=ISBLANK(A1)"), ("B4", "=A1&\"x\""), ("B5", "=IFERROR(1/A1,\"none\")"), ("B6", "=A1=5"),
        ("B7", "=SUM(A1:A2)"), ("B8", "=COUNTA(A1:A2)"), ("B9", "=IF(ISERROR(A1),ERROR.TYPE(A1),0)"),
    ];
    for value in values {
        let mut book = typed(&[("A1", "1")]);
        for (cell, text) in formulas {
            let at = at(&book, cell);
            send(&mut book, SkinIntent::EnterCell { at, text: text.into() });
        }
        let results: Vec<_> = std::iter::once("A1").chain(formulas.map(|(cell, _)| cell)).map(|cell| at(&book, cell)).collect();
        let tried = trial(&book, &[(results[0], value.clone())], &results);
        let input = match value.core_ref() {
            calc_host::value::CoreRef::Number(number) => Some(CellInput::Number(FiniteNumber::new(number).unwrap())),
            calc_host::value::CoreRef::Text(text) => Some(CellInput::Text(calc_doc_model::CellText::new(text.clone()).unwrap())),
            calc_host::value::CoreRef::Logical(value) => Some(CellInput::Logical(value)),
            calc_host::value::CoreRef::Error(code) => Some(CellInput::Error(code)),
            _ => None,
        };
        let edit = match input {
            Some(input) => CellEdit::Set { at: results[0], input },
            None => CellEdit::Clear { area: GridArea::cell(results[0]) },
        };
        assert!(book.dispatch(SkinIntent::Edit { edits: vec![edit] }).accepted(), "{value:?}");
        settle(&mut book);
        for (at, tried) in results.iter().zip(tried) {
            let entered = shown(&book, *at).unwrap_or_else(|| exact(&CalcValue::empty()));
            assert_eq!(exact(&tried.unwrap()), entered, "{value:?} {at:?}");
        }
    }
    let book = typed(&[("A1", "1"), ("B1", "=A1")]);
    let (a1, b1) = (at(&book, "A1"), at(&book, "B1"));
    let long = CalcValue::text(ExcelText::from_utf16_code_units(vec![97; 32_768]));
    for value in [number(f64::INFINITY), number(f64::NAN), CalcValue::missing(), CalcValue::error(WorksheetErrorCode::Busy), long] {
        let refused = trial(&book, &[(a1, value.clone())], &[b1]).remove(0).unwrap_err();
        assert!(matches!(refused.why, Why::NotAnInput(_)) && refused.at == a1, "{value:?} {refused:?}");
    }
}

/// The core of a value with more to it is what a program that reads the cell gets.
#[test]
fn a_function_as_a_result_gives_what_its_cell_shows() {
    let mut book = typed(&[("A1", "1"), ("B1", "=LAMBDA(x,x+A1)"), ("B2", "=LET(f,B1,f(4))")]);
    let results = ["B1", "B2"].map(|cell| at(&book, cell));
    let tried = trial(&book, &[(at(&book, "A1"), number(3.))], &results);
    assert_eq!(tried[0], Ok(CalcValue::error(calc_host::value::WorksheetErrorCode::Calc)));
    same_as_entered(&mut book, &[("A1", "3", number(3.))], &["B1", "B2"]);
}

fn survey(book: &HostSession, inputs: &[&str], results: &[&str]) -> Survey {
    let cells = |cells: &[&str]| cells.iter().map(|cell| at(book, cell)).collect::<Vec<_>>();
    book.host().with_fast_calc(|fast| fast.survey(&cells(inputs), &cells(results))).unwrap()
}

/// What each kind of formula allows, told before a trial, and the trial agrees.
#[test]
fn the_survey_says_what_stands_in_the_way_and_the_trials_agree() {
    let mut book = typed(&[
        ("A1", "2"), ("A2", "3"), ("B1", "=A1*2"), ("B2", "=B1+RAND()"), ("B3", "=SUM(OFFSET(A1,0,0,2))"),
        ("D1", "=A1+D2"), ("D2", "=D1/2"), ("D3", "=D2+B1"), ("D4", "=IF(A2=3,B1,D1)"), ("E1", "=A2*2"),
        ("G1", "=E1+RAND()"), ("G2", "=G1+B1"),
    ]);
    let clear = survey(&book, &["A1"], &["B1"]);
    assert_eq!((clear.obstacles, clear.remarks, clear.work.formulas, clear.work.cells_read), (vec![], vec![], 1, 1));
    let random = survey(&book, &["A1"], &["B2"]);
    assert_eq!((random.obstacles, random.remarks), (vec![], vec![stops(at(&book, "B2"), Some("RAND"), Why::Random, 0)]));
    // Random numbers beside the path stand still without a word.
    assert_eq!(survey(&book, &["A1"], &["G2"]).remarks, []);
    assert_eq!(survey(&book, &[], &["G2"]).remarks, [stops(at(&book, "G1"), Some("RAND"), Why::Random, 0)]);
    let moved = survey(&book, &["A1"], &["B3"]);
    assert_eq!((moved.obstacles, moved.remarks), (vec![], vec![stops(at(&book, "B3"), Some("OFFSET"), Why::WorkedOutAddress, 0)]));
    let circle = survey(&book, &["A1"], &["D3", "E1", "B1"]);
    assert_eq!(circle.obstacles.len(), 1, "{circle:?}");
    assert_eq!((&circle.obstacles[0].why, &circle.obstacles[0].results), (&Why::Circular, &vec![0]));
    let table = DataTable::new(GridArea::new(at(&book, "I2"), at(&book, "I3")).unwrap(), DataTableInputs::Column(at(&book, "A1"))).unwrap();
    for (cell, text) in [("I1", "=B1"), ("H2", "4"), ("H3", "5"), ("J1", "=SUM(I2:I3)")] {
        let at = at(&book, cell);
        send(&mut book, SkinIntent::EnterCell { at, text: text.into() });
    }
    send(&mut book, SkinIntent::Edit { edits: vec![CellEdit::SetDataTable(table)] });
    let all = ["B1", "B2", "B3", "D1", "D2", "D3", "D4", "E1", "G2", "I2", "J1"];
    let told = survey(&book, &["A1", "A2"], &all);
    let results: Vec<_> = all.iter().map(|cell| at(&book, cell)).collect();
    let tried = trial(&book, &[(at(&book, "A1"), number(7.)), (at(&book, "A2"), number(4.))], &results);
    for (place, tried) in tried.iter().enumerate() {
        let obstacles: Vec<_> = told.obstacles.iter().filter(|obstacle| obstacle.results.contains(&place)).collect();
        match tried {
            Ok(_) => assert!(obstacles.is_empty(), "{}: {obstacles:?}", all[place]),
            Err(met) => assert!(obstacles.iter().any(|told| told.at == met.at && told.why == met.why), "{}: {met:?} of {obstacles:?}", all[place]),
        }
    }
    let sentence = |obstacle: &Obstacle| book.host().obstacle_sentence(obstacle, at(&book, "A1").sheet());
    assert!(told.obstacles.iter().any(|obstacle| sentence(obstacle) == "I2 belongs to a data table that the inputs change"), "{told:?}");
}
