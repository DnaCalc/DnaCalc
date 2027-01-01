//! `DNACALC.UNCERTAIN` in a workbook: built in, and a simulation out of ordinary parts of Excel.

use calc_doc_model::{DataTable, DataTableInputs};
use calc_func::UserFunction;
use calc_host::value::{CalcValue, CellKey, CoreRef, GridArea};
use calc_host::*;
use std::rc::Rc;
use std::sync::Arc;

fn blank() -> HostSession {
    let options = HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() };
    // Nobody registers it: it is there as soon as a workbook is.
    HostSession::open(Arc::new(MemorySource::new(blank_package().to_vec())), &OpenPolicy::default(), options).unwrap()
}

fn at(book: &HostSession, cell: &str) -> CellKey {
    let column = cell.bytes().next().unwrap() - b'A' + 1;
    CellKey::new(book.host().sheets()[0].id(), cell[1..].parse().unwrap(), column.into()).unwrap()
}

fn send(book: &mut HostSession, intent: SkinIntent) {
    assert!(book.dispatch(intent).accepted());
    while book.has_pending_calculation() {
        book.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
}

fn enter(book: &mut HostSession, cell: &str, text: &str) {
    let at = at(book, cell);
    send(book, SkinIntent::EnterCell { at, text: text.into() });
}

fn shown(book: &HostSession, cell: &str) -> String {
    let page = project(book.host(), &ProjectionRequest { cells: vec![at(book, cell)] }).unwrap();
    let value = page.cells()[0].value().shown().expect("a value");
    match value.core_ref() {
        CoreRef::Number(number) => number.to_string(),
        _ => format!("{:?}", value.core()),
    }
}

#[test]
fn an_uncertain_input_has_a_value_for_each_run() {
    let mut book = blank();
    let range = calc_uncertain::Range::new(8.0, 10.0, 15.0).unwrap();
    enter(&mut book, "A1", "=DNACALC.UNCERTAIN(\"Demand\",8,10,15,0)");
    enter(&mut book, "A2", "=dnacalc.uncertain(\"demand\",8,10,15,B1)");
    enter(&mut book, "B1", "7");
    enter(&mut book, "A3", "=SUM(DNACALC.UNCERTAIN(\"Demand\",8,10,15,ROW(1:3)))");
    enter(&mut book, "A4", "=DNACALC.UNCERTAIN(\"Demand\",18,10,15,1)");
    enter(&mut book, "A5", "=DNACALC.UNCERTAIN(\"Demand\",8,\"ten\",15,1)");
    enter(&mut book, "A6", "=DNACALC.UNCERTAIN(\"Demand\",8,10,15,-1)");
    assert_eq!((shown(&book, "A1"), shown(&book, "A2")), ("10".into(), range.value("Demand", 7).to_string()));
    assert_eq!(shown(&book, "A3"), (1..=3).map(|run| range.value("Demand", run)).sum::<f64>().to_string());
    assert_eq!(["A4", "A5", "A6"].map(|cell| shown(&book, cell)), ["Error(Num)", "Error(Value)", "Error(Num)"]);
    assert_eq!(book.host().user_function_descriptors()[0].signature(), "DNACALC.UNCERTAIN(name, low, middle, high, run)");
}

/// What Excel does with the add-in: a one-input data table over the cell with the run is the whole simulation.
#[test]
fn a_data_table_over_the_run_is_a_simulation() {
    let mut book = blank();
    enter(&mut book, "B1", "0");
    enter(&mut book, "B2", "=DNACALC.UNCERTAIN(\"Price\",36,40,44,B1)");
    enter(&mut book, "B3", "=DNACALC.UNCERTAIN(\"Sold\",900,1000,1300,B1)");
    enter(&mut book, "E1", "=B2*B3");
    for run in 1..=5 {
        enter(&mut book, &format!("D{}", run + 1), &run.to_string());
    }
    let (first, last, run) = (at(&book, "E2"), at(&book, "E6"), at(&book, "B1"));
    let table = DataTable::new(GridArea::new(first, last).unwrap(), DataTableInputs::Column(run)).unwrap();
    send(&mut book, SkinIntent::Edit { edits: vec![CellEdit::SetDataTable(table)] });
    let (price, sold) = (calc_uncertain::Range::new(36.0, 40.0, 44.0).unwrap(), calc_uncertain::Range::new(900.0, 1_000.0, 1_300.0).unwrap());
    assert_eq!(shown(&book, "E1"), "40000");
    for run in 1..=5 {
        assert_eq!(shown(&book, &format!("E{}", run + 1)), (price.value("Price", run) * sold.value("Sold", run)).to_string());
    }
}

#[derive(Debug)]
struct Own;

impl UserFunction for Own {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Ok(CalcValue::number(-1.0))
    }
}

#[test]
fn a_function_of_that_name_from_an_add_in_comes_first() {
    let mut book = blank();
    let mut functions = calc_fml::CallableTable::new();
    functions.register("DNACALC.UNCERTAIN", Rc::new(Own)).unwrap();
    book.set_user_functions(functions);
    enter(&mut book, "A1", "=DNACALC.UNCERTAIN(\"Demand\",8,10,15,0)");
    assert_eq!(shown(&book, "A1"), "-1");
}

/// A function that allows trials is called with the values of the trial, and another one is not.
#[test]
fn a_trial_calls_the_function_with_its_values() {
    let mut book = blank();
    enter(&mut book, "B1", "0");
    enter(&mut book, "B2", "=2*DNACALC.UNCERTAIN(\"Price\",36,40,44,B1)");
    let (run, result) = (at(&book, "B1"), at(&book, "B2"));
    let range = calc_uncertain::Range::new(36.0, 40.0, 44.0).unwrap();
    let states = (1..=3).map(|number| vec![(run, CalcValue::number(f64::from(number)))]);
    let told = book.host().fast_calc(states, &[result], || true).unwrap();
    for (number, shown) in (1..).zip(told) {
        assert_eq!(shown, [Ok(CalcValue::number(2.0 * range.value("Price", number)))]);
    }
}

/// The What-if view draws its values as the value of a formula that is in no cell.
#[test]
fn a_formula_in_no_cell_draws_a_table_of_values() {
    let mut book = blank();
    enter(&mut book, "A1", "36");
    let drawn = book.host().inspect_formula(at(&book, "A1")).unwrap()
        .evaluate("=HSTACK(DNACALC.UNCERTAIN(\"Price\",A1,40,44,SEQUENCE(3)),SEQUENCE(3))").unwrap();
    let range = calc_uncertain::Range::new(36.0, 40.0, 44.0).unwrap();
    let values: Vec<f64> = drawn.as_array().unwrap().iter_row_major().filter_map(CalcValue::as_number).collect();
    assert_eq!(values, (1..=3).flat_map(|run| [range.value("Price", run), f64::from(run)]).collect::<Vec<_>>());
}

/// A macro or an add-in function is called in a trial like any other, and gives what it gives in the sheet.
#[test]
fn a_trial_calls_other_functions_too() {
    let mut book = blank();
    let mut functions = calc_fml::CallableTable::new();
    functions.register("OWN", Rc::new(Own)).unwrap();
    book.set_user_functions(functions);
    enter(&mut book, "A1", "1");
    enter(&mut book, "A2", "=IFERROR(OWN(A1),-7)");
    enter(&mut book, "A3", "=A2+DNACALC.UNCERTAIN(\"Price\",36,40,44,A1)");
    enter(&mut book, "A4", "=A1+1");
    let [input, own, over, plain] = ["A1", "A2", "A3", "A4"].map(|name| at(&book, name));
    let told = book.host().fast_calc([vec![(input, CalcValue::number(2.0))]], &[own, over, plain], || true).unwrap();
    let price = calc_uncertain::Range::new(36.0, 40.0, 44.0).unwrap().value("Price", 2);
    assert_eq!(told[0], [Ok(CalcValue::number(-1.0)), Ok(CalcValue::number(price - 1.0)), Ok(CalcValue::number(3.0))]);
}
