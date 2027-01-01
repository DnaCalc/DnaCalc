//! Asynchronous functions that wait at the same time (dc-26wtr.4, ASYNC_IN_CELLS.md section
//! 3.3.1): the other cells calculate while one waits, whatever order the results come back in.
use calc_fml::{
    CallableTable, UserFunction, UserFunctionContext, UserFunctionInvocation, UserFunctionStep,
    UserInvocationFrame,
};
use calc_host::value::{CalcValue, CellKey, GridArea, SheetId};
use calc_host::{
    AsyncDisposition, CalcMode, HostOptions, HostProgress, HostSession, Interest, MemorySource,
    OpenPolicy, ProjectedValue, ProjectionRequest, RtdConnection, RtdConnector, RtdDisposition, RtdLease, SkinIntent,
    TopicKey, WorkBudget, project,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// `SLOW(x)` waits for the test to answer; `NOTE(x)` answers x at once, and no other call may be
/// waiting on a cell before it. Both write down each entry with its argument.
#[derive(Debug)]
struct Provider {
    entries: Rc<RefCell<Vec<String>>>,
    requests: Rc<Cell<u64>>,
    waits: bool,
}

#[derive(Debug)]
struct Waiting(u64);

fn text(value: &CalcValue) -> String {
    match value.as_number() {
        Some(number) => number.to_string(),
        None if value.is_empty() => "blank".into(),
        None => format!("{value:?}"),
    }
}

impl Provider {
    fn enter(&self, arguments: &[CalcValue], context: &mut dyn UserFunctionContext) -> Result<CalcValue, String> {
        let value = match arguments[0].as_reference() {
            Some(reference) => context.argument_values_of(reference)?,
            None => arguments[0].clone(),
        };
        let name = if self.waits { "SLOW" } else { "NOTE" };
        self.entries.borrow_mut().push(format!("{name} {}", text(&value)));
        Ok(value)
    }
}

impl UserFunction for Provider {
    fn allows_concurrent_async(&self) -> bool {
        self.waits
    }
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err("the test functions need a context".into())
    }
    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        self.enter(arguments, context)
    }
    fn begin_call(
        &self,
        arguments: &[CalcValue],
        _: UserInvocationFrame,
        context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
        if !self.waits {
            return Ok(None);
        }
        self.enter(arguments, context)?;
        self.requests.set(self.requests.get() + 1);
        Ok(Some(Box::new(Waiting(self.requests.get()))))
    }
}

impl UserFunctionInvocation for Waiting {
    fn resume(&mut self, context: &mut dyn UserFunctionContext, _: u64) -> Result<UserFunctionStep, String> {
        Ok(match context.take_async_result(self.0) {
            Some(value) => UserFunctionStep::Complete(value),
            None => UserFunctionStep::Awaiting { request: self.0 },
        })
    }
}

/// `LIVE(x)` shows the latest value pushed for x, 0 at first, and never waits. The same object connects its
/// topics, each under the lease 1.
#[derive(Debug)]
struct Live;

fn live(name: &str) -> TopicKey {
    TopicKey::new("Live", "", &[name.to_owned()])
}

impl RtdConnector for Live {
    fn connect(&self, _: &TopicKey, _: CellKey, _: bool) -> Result<RtdConnection, String> {
        Ok(RtdConnection { lease: RtdLease(1), provisional: Some((1, CalcValue::number(0.0))) })
    }
}

impl UserFunction for Live {
    fn allows_concurrent_async(&self) -> bool {
        true
    }
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err("the test functions need a context".into())
    }
    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let read = context.read_topic(&live(&text(&arguments[0])), false)?;
        Ok(read.value.expect("a connected topic has a value").1)
    }
}

struct Book {
    session: HostSession,
    sheet: SheetId,
    entries: Rc<RefCell<Vec<String>>>,
}

impl Book {
    /// The cells, entered and not calculated yet. `seen` shows the whole sheet to a view.
    fn new(cells: &[(&str, &str)], seen: bool) -> Self {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions { calc_mode: Some(CalcMode::Manual), ..Default::default() },
        )
        .unwrap();
        let sheet = session.host().sheets()[0].id();
        let (entries, requests) = (Rc::default(), Rc::default());
        let mut functions = CallableTable::new();
        for (name, waits) in [("SLOW", true), ("NOTE", false)] {
            let provider = Provider { entries: Rc::clone(&entries), requests: Rc::clone(&requests), waits };
            functions.register(name, Rc::new(provider)).unwrap();
        }
        functions.register("LIVE", Rc::new(Live)).unwrap();
        session.set_user_functions(functions);
        session.set_rtd_connector(Rc::new(Live));
        if seen {
            session.subscribe(Interest::Sheet(sheet), Box::new(|_| {})).unwrap();
        }
        session.set_calculation_budget(WorkBudget::evaluations(1));
        let mut book = Self { session, sheet, entries };
        for (address, input) in cells {
            book.enter(address, input);
        }
        book
    }
    fn at(&self, address: &str) -> CellKey {
        let (column, row) = address.split_at(1);
        let column = u32::from(column.as_bytes()[0] - b'A') + 1;
        CellKey::new(self.sheet, row.parse().unwrap(), column).unwrap()
    }
    fn enter(&mut self, address: &str, input: &str) {
        let edits = self.session.prepare_cell_entry(self.at(address), input).unwrap();
        assert!(self.session.dispatch(SkinIntent::Edit { edits }).accepted(), "{input}");
    }
    /// Calculates until nothing more can be done before a call returns.
    fn run(&mut self) {
        for _ in 0..500 {
            if !self.session.has_pending_calculation() {
                return;
            }
            let progress = self.session.advance_calculation();
            assert!(!matches!(progress, HostProgress::Failed(_)), "{progress:?}");
        }
        panic!("the calculation did not come to rest");
    }
    fn calculate(&mut self) {
        self.session.dispatch(SkinIntent::Recalculate);
        self.run();
    }
    fn waiting(&self) -> Vec<CellKey> {
        self.session.host().pending_async().iter().map(|token| token.target.locus).collect()
    }
    fn answer_with(&mut self, address: &str, value: CalcValue) -> AsyncDisposition {
        let at = self.at(address);
        let token = self.session.host().pending_async().into_iter().find(|token| token.target.locus == at);
        let token = token.unwrap_or_else(|| panic!("{address} does not wait"));
        let answer = self.session.complete_async(&token, value);
        self.run();
        answer
    }
    /// A new value for `LIVE(name)`, and the calculation that shows it.
    fn push(&mut self, name: &str, sequence: u64, value: f64) {
        let pushed = self.session.update_rtd(live(name), RtdLease(1), sequence, number(value));
        assert_eq!(pushed, RtdDisposition::Accepted);
        self.calculate();
    }
    fn answer(&mut self, address: &str, value: f64) {
        assert_eq!(self.answer_with(address, CalcValue::number(value)), AsyncDisposition::Accepted);
    }
    fn waits(&self, addresses: &[&str]) {
        let expected: Vec<_> = addresses.iter().map(|address| self.at(address)).collect();
        assert_eq!(self.waiting(), expected);
    }
    /// What the cells show, and `-` for one without a current value.
    fn shows(&self, expected: &[(&str, &str)]) {
        let cells = expected.iter().map(|(address, _)| self.at(address)).collect();
        let shown = project(self.session.host(), &ProjectionRequest { cells }).unwrap();
        let actual: Vec<_> = shown
            .cells()
            .iter()
            .zip(expected)
            .map(|(cell, (address, _))| {
                let value = match cell.value() {
                    ProjectedValue::Calculated { value, .. } => text(value),
                    ProjectedValue::NotModeled { refusal, .. } => format!("{refusal:?}"),
                    _ => "-".into(),
                };
                (*address, value)
            })
            .collect();
        let expected: Vec<_> = expected.iter().map(|(address, value)| (*address, (*value).to_owned())).collect();
        assert_eq!(actual, expected);
    }
}

/// Runs `test` with nothing shown, and with the whole sheet in view.
fn each(cells: &[(&str, &str)], test: impl Fn(Book)) {
    for seen in [false, true] {
        test(Book::new(cells, seen));
    }
}

fn number(value: f64) -> CalcValue {
    CalcValue::number(value)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_quick_chain_ends_while_a_slow_one_waits() {
    let cells = [
        ("A1", "1"),
        ("B1", "=SLOW(A1)"),
        ("C1", "=SLOW(B1)"),
        ("D1", "=C1+1"),
        ("B2", "=SLOW(2)"),
        ("C2", "=SLOW(B2)"),
        ("D2", "=C2+1"),
        ("E5", "=A1+5"),
    ];
    each(&cells, |mut book| {
        book.calculate();
        book.waits(&["B1", "B2"]);
        book.shows(&[("E5", "6"), ("D1", "-"), ("D2", "-")]);
        book.answer("B2", 20.0);
        book.waits(&["B1", "C2"]);
        book.answer("C2", 30.0);
        book.shows(&[("B2", "20"), ("C2", "30"), ("D2", "31"), ("D1", "-")]);
        book.answer("B1", 10.0);
        book.answer("C1", 11.0);
        book.shows(&[("B1", "10"), ("C1", "11"), ("D1", "12"), ("D2", "31")]);
        assert_eq!(*book.entries.borrow(), ["SLOW 1", "SLOW 2", "SLOW 20", "SLOW 10"]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_formula_that_finds_a_waiting_cell_by_address_waits_for_it() {
    let cells = [
        ("B1", "=SLOW(1)"),
        ("C1", "=B1*2"),
        ("A2", "=INDIRECT(\"C1\")+1"),
        ("A3", "=SUM(INDIRECT(\"B1:C1\"))"),
        ("A4", "=SLOW(INDIRECT(\"B1\"))"),
        ("A5", "=SLOW(5)"),
        ("A6", "=SLOW(6)+SLOW(INDIRECT(\"C1\"))"),
    ];
    each(&cells, |mut book| {
        book.calculate();
        book.answer("A5", 50.0);
        book.answer("A6", 60.0);
        book.answer("B1", 10.0);
        book.waits(&["A4", "A6"]);
        book.answer("A4", 40.0);
        book.answer("A6", 5.0);
        book.shows(&[("A2", "21"), ("A3", "30"), ("A4", "40"), ("A5", "50"), ("A6", "65"), ("C1", "20")]);
        let entries = ["SLOW 1", "SLOW 5", "SLOW 6", "SLOW 10", "SLOW 20"];
        assert_eq!(*book.entries.borrow(), entries);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_circular_reference_beside_waiting_calls_stays_apart() {
    // Z1 is found circular at once; Z3 and Z4 only when they are calculated, with a call waiting.
    for loops in [&[("Z1", "=Z1+1")][..], &[("Z3", "=INDIRECT(\"Z4\")+1"), ("Z4", "=INDIRECT(\"Z3\")+1")]] {
        let mut cells = vec![("B1", "=SLOW(1)"), ("C1", "=B1+1"), ("B2", "=SLOW(2)"), ("C2", "=B2+1")];
        cells.extend(loops);
        each(&cells, |mut book| {
            book.calculate();
            book.answer("B1", 10.0);
            if !book.waiting().is_empty() {
                book.answer("B2", 20.0);
            }
            book.shows(&[("C1", "11"), ("C2", "21")]);
            assert_eq!(*book.entries.borrow(), ["SLOW 1", "SLOW 2"]);
        });
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_function_that_could_look_anywhere_waits_for_the_calls_before_it() {
    let cells = [
        ("A1", "=SLOW(1)"),
        ("A2", "=SLOW(2)"),
        ("A3", "=NOTE(3)"),
        ("A4", "=SLOW(4)"),
        ("A5", "=SLOW(5)"),
    ];
    each(&cells, |mut book| {
        book.calculate();
        book.waits(&["A1", "A2"]);
        book.answer("A2", 20.0);
        book.waits(&["A1"]);
        book.answer("A1", 10.0);
        book.waits(&["A4", "A5"]);
        assert_eq!(*book.entries.borrow(), ["SLOW 1", "SLOW 2", "NOTE 3", "SLOW 4", "SLOW 5"]);
        book.answer("A5", 50.0);
        book.answer("A4", 40.0);
        book.shows(&[("A1", "10"), ("A2", "20"), ("A3", "3"), ("A4", "40"), ("A5", "50")]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_call_is_made_again_when_an_array_fills_the_blank_cell_it_read() {
    // A5 reads A3 while it is blank; then A1 returns 3 and its array fills A1:A3.
    let cells = [("A1", "=SEQUENCE(SLOW(3))"), ("A5", "=SLOW(A3)"), ("B5", "=A5+1"), ("C5", "=SUM(A1:A3)")];
    for early in [false, true] {
        each(&cells, |mut book| {
            book.calculate();
            if early {
                book.answer("A5", 1.0);
            }
            book.answer("A1", 3.0);
            if !early {
                let stale = book.answer_with("A5", number(1.0));
                assert!(matches!(stale, AsyncDisposition::Rejected(_)), "{stale:?}");
            }
            book.waits(&["A5"]);
            book.answer("A5", 7.0);
            book.shows(&[("A1", "1"), ("A3", "3"), ("A5", "7"), ("B5", "8"), ("C5", "6")]);
            assert_eq!(*book.entries.borrow(), ["SLOW 3", "SLOW blank", "SLOW 3"]);
        });
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn two_arrays_that_meet_do_not_depend_on_which_call_returns_first() {
    // Both would fill B2.
    let cells = [("B1", "=SEQUENCE(SLOW(2))"), ("A2", "=SEQUENCE(1,SLOW(3))"), ("D1", "=SUM(A2:C2)")];
    let outcome = |first: (&str, f64), second: (&str, f64), seen: bool| {
        let mut book = Book::new(&cells, seen);
        book.calculate();
        book.answer(first.0, first.1);
        book.answer(second.0, second.1);
        assert!(book.waiting().is_empty());
        let cells = ["A2", "B1", "B2", "C2", "D1"].map(|address| book.at(address)).to_vec();
        let shown = project(book.session.host(), &ProjectionRequest { cells }).unwrap();
        shown.cells().iter().map(|cell| format!("{:?}", cell.value()).chars().take(60).collect()).collect::<Vec<String>>()
    };
    for seen in [false, true] {
        assert_eq!(
            outcome(("B1", 2.0), ("A2", 3.0), seen),
            outcome(("A2", 3.0), ("B1", 2.0), seen)
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_formula_that_shows_the_time_does_not_make_calls_wait_in_turn() {
    each(&[("A1", "=NOW()"), ("B1", "=SLOW(1)"), ("B2", "=SLOW(2)")], |mut book| {
        book.calculate();
        book.waits(&["B1", "B2"]);
        book.answer("B2", 20.0);
        book.answer("B1", 10.0);
        book.shows(&[("B1", "10"), ("B2", "20")]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_edit_while_calls_wait_starts_them_again_and_drops_the_old_results() {
    let cells = [("A1", "1"), ("B1", "=SLOW(A1)"), ("B2", "=SLOW(2)"), ("C1", "=B1+B2")];
    each(&cells, |mut book| {
        book.calculate();
        let old = book.session.host().pending_async();
        book.enter("A1", "9");
        book.calculate();
        for token in &old {
            let answer = book.session.complete_async(token, number(-1.0));
            assert!(matches!(answer, AsyncDisposition::Rejected(_)), "{answer:?}");
        }
        book.waits(&["B1", "B2"]);
        book.answer("B2", 20.0);
        book.answer("B1", 90.0);
        book.shows(&[("C1", "110")]);
        assert_eq!(*book.entries.borrow(), ["SLOW 1", "SLOW 2", "SLOW 9", "SLOW 2"]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_pushed_value_shows_while_a_call_waits_and_does_not_start_it_again() {
    // Excel shows a stream's values while a Promise is pending (async-mechanisms-excel.md, ww11).
    let cells = [
        ("A1", "1"),
        ("B1", "=SLOW(A1)"),
        ("C1", "=B1+D1"),
        ("D1", "=LIVE(7)"),
        ("E1", "=D1+100"),
        ("F1", "=SLOW(D1)"),
    ];
    each(&cells, |mut book| {
        book.calculate();
        book.waits(&["B1", "F1"]);
        for (sequence, value) in [(2, 71.0), (3, 72.0), (4, 73.0)] {
            book.push("7", sequence, value);
            book.shows(&[("B1", "-"), ("D1", &value.to_string()), ("E1", &(value + 100.0).to_string())]);
            book.waits(&["B1", "F1"]);
        }
        book.answer("B1", 10.0);
        book.shows(&[("B1", "10"), ("C1", "83")]);
        book.answer("F1", 5.0);
        book.shows(&[("F1", "5")]);
        // F1 reads the pushed value, so each one calls it again; B1 does not.
        let mut entries = book.entries.borrow().clone();
        entries.sort();
        assert_eq!(entries, ["SLOW 0", "SLOW 1", "SLOW 71", "SLOW 72", "SLOW 73"]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_pushed_value_during_a_calculation_does_not_call_finished_functions_again() {
    let cells = [
        ("A1", "=LIVE(7)"), ("A2", "=NOTE(1)"), ("A3", "=NOTE(2)+1"), ("A4", "=NOTE(A1+10)"), ("A5", "=NOTE(3)"), ("A6", "=A3*2"),
    ];
    for steps in 1..=6 {
        each(&cells, |mut book| {
            book.session.dispatch(SkinIntent::Recalculate);
            for _ in 0..steps {
                book.session.advance_calculation();
            }
            book.session.update_rtd(live("7"), RtdLease(1), 2, number(71.0));
            book.calculate();
            book.shows(&[("A1", "71"), ("A2", "1"), ("A3", "3"), ("A4", "81"), ("A5", "3"), ("A6", "6")]);
            let entries = book.entries.borrow();
            for once in ["NOTE 1", "NOTE 2", "NOTE 3", "NOTE 81"] {
                assert_eq!(entries.iter().filter(|entry| *entry == once).count(), 1, "{once} after {steps} steps: {entries:?}");
            }
        });
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_answer_that_arrives_just_before_a_pushed_value_is_used() {
    each(&[("B1", "=SLOW(1)+1"), ("C1", "=B1*2"), ("D1", "=LIVE(7)")], |mut book| {
        book.calculate();
        let token = book.session.host().pending_async().remove(0);
        assert_eq!(book.session.complete_async(&token, number(10.0)), AsyncDisposition::Accepted);
        book.push("7", 2, 71.0);
        book.shows(&[("B1", "11"), ("C1", "22"), ("D1", "71")]);
        assert_eq!(*book.entries.borrow(), ["SLOW 1"]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_is_finished_stays_when_the_waiting_calculation_is_stopped() {
    let cells = [("B1", "=SLOW(1)"), ("C1", "=B1+1"), ("B2", "=SLOW(2)"), ("C2", "=B2+1")];
    each(&cells, |mut book| {
        book.calculate();
        book.answer("B2", 32.0);
        book.session.cancel_calculation();
        book.shows(&[("B1", "-"), ("C1", "-"), ("B2", "32"), ("C2", "33")]);
    });
}

/// Many calls, answered last to first, each with a formula that reads it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_column_of_calls_waits_together() {
    let formulas: Vec<_> = (1..=40)
        .flat_map(|row| [(format!("A{row}"), format!("=SLOW({row})")), (format!("B{row}"), format!("=A{row}*2"))])
        .collect();
    let cells: Vec<_> = formulas.iter().map(|(address, text)| (address.as_str(), text.as_str())).collect();
    each(&cells, |mut book| {
        book.calculate();
        assert_eq!(book.waiting().len(), 40);
        for row in (1..=40).rev() {
            book.answer(&format!("A{row}"), f64::from(row));
        }
        book.shows(&[("B1", "2"), ("B40", "80")]);
        assert_eq!(book.entries.borrow().len(), 40);
    });
}
