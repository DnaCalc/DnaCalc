//! `HostState::trials`: what results would show if other cells held other values, against the ordinary calculation
//! after those values are entered.

use calc_doc_model::{CellInput, DataTable, DataTableInputs, FiniteNumber};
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
    assert_eq!(tried, [Err(TrialRefusal::DataTable), Err(TrialRefusal::DataTable), Ok(number(1.)), Ok(number(15.))]);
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
