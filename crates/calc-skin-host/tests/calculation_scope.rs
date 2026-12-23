//! What a page's outputs depend on, back to its inputs (dc-vaqcu, APP_AS_CALCULATION.md step 1).

use calc_func::UserFunction;
use calc_func::value::CalcValue;
use calc_host::{CallableProvider, CallableTable, HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::Query;
use calc_skin::*;
use calc_skin_host::SkinHost;
use std::num::NonZeroU128;
use std::rc::Rc;
use std::sync::Arc;

const BUDGET: Budget = Budget { cells: 4096, nodes: 4096, edges: 4096, bytes: 1024 * 1024, millis: 10_000 };

/// An add-in's function that gives back its first argument.
#[derive(Debug)]
struct Curve;

impl UserFunction for Curve {
    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        Ok(arguments[0].clone())
    }
}

/// A workbook whose cells were entered, with the bindings a page keeps.
struct Book {
    port: Box<dyn WorkbookPort>,
    sheet: Sheet,
    next: std::cell::Cell<u64>,
}

impl Book {
    fn new(cells: &[(&str, &str)]) -> Self {
        Self::with_names(&[], cells)
    }

    fn with_names(names: &[(&str, &str)], cells: &[(&str, &str)]) -> Self {
        let source = Arc::new(MemorySource::new(blank_package()));
        let mut session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        let mut functions = CallableTable::new();
        functions.register_provider(CallableProvider::Xll, None, "CURVE", Rc::new(Curve), None).unwrap();
        session.set_user_functions(functions);
        let sheet = Sheet::of(session.host().sheets()[0].id());
        let host = SkinHost::new(session);
        let port = host.connect(Origin::User { view: ViewId("forms".into()) }, WritePolicy::Commit);
        let book = Self { port: Box::new(port), sheet, next: std::cell::Cell::new(1) };
        for (name, formula) in names {
            book.commit(vec![Change::Model(ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::Define { name: (*name).into(), formula: (*formula).into(), comment: None },
            })]);
        }
        for (at, text) in cells {
            book.enter(at, text);
        }
        book
    }

    fn enter(&self, at: &str, text: &str) {
        self.commit(vec![Change::Model(ModelChange::Enter { at: self.area(at).0, text: text.into(), over: false })]);
    }

    fn commit(&self, changes: Vec<Change>) {
        let id = self.next.replace(self.next.get() + 1);
        let base = self.port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model;
        self.port.commit(Batch {
            id: id.to_string(), workbook: None, base: Some(base), expects: Vec::new(),
            selection_seq: None, label: None, changes,
        }).unwrap();
    }

    /// `B2` or `A1:B2` on the workbook's sheet.
    fn area(&self, text: &str) -> Area {
        let corner = |text: &str| {
            let letters = text.find(|c: char| c.is_ascii_digit()).unwrap();
            let column = text[..letters].bytes().fold(0, |column, letter| column * 26 + u32::from(letter - b'A') + 1);
            Key(self.sheet.0, self.sheet.1, text[letters..].parse().unwrap(), column)
        };
        let (first, last) = text.split_once(':').unwrap_or((text, text));
        Area(corner(first), corner(last))
    }

    fn bind(&self, at: &str) -> Bound {
        let anchor = AnchorId(NonZeroU128::new(u128::from(self.next.get())).unwrap());
        let source = SourceRef::Cells { sheet: self.sheet, areas: vec![self.area(at)] };
        self.commit(vec![Change::Presentation(PresentationChange::Bind { anchor, source })]);
        Bound { anchor, address: format!("Sheet1!{at}") }
    }

    fn scope(&self, inputs: &[&str], outputs: &[&str]) -> CalculationScope {
        let bind = |cells: &[&str]| cells.iter().map(|at| self.bind(at)).collect();
        self.ask(bind(inputs), bind(outputs))
    }

    fn ask(&self, inputs: Vec<Bound>, outputs: Vec<Bound>) -> CalculationScope {
        let query = query::CalculationScopeOf { inputs, outputs };
        query::CalculationScopeOf::decode(self.port.ask(query.request(), BUDGET).unwrap()).unwrap().body
    }

    fn show(&self, areas: &[Area]) -> String {
        let corner = |at: Key| {
            let letter = char::from_digit(at.3 + 9, 36).unwrap().to_ascii_uppercase();
            format!("{letter}{}", at.2)
        };
        let show = |area: &Area| if area.0 == area.1 {
            corner(area.0)
        } else {
            format!("{}:{}", corner(area.0), corner(area.1))
        };
        areas.iter().map(show).collect::<Vec<_>>().join(" ")
    }

    fn needs(&self, scope: &CalculationScope) -> Vec<String> {
        scope.needs.iter().map(|need| format!("{:?} {} {}", need.kind, need.name, self.show(&need.cells))).collect()
    }

    fn obstacles(&self, scope: &CalculationScope) -> Vec<String> {
        scope.obstacles.iter().map(|found| format!("{:?} {}", found.kind, self.show(&found.cells))).collect()
    }
}

fn linked(ports: &[ScopePort]) -> Vec<bool> {
    ports.iter().map(|port| port.linked).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_loan_lists_its_inputs_its_rate_table_and_the_cell_that_was_forgotten() {
    let book = Book::with_names(&[("Fee", "=Sheet1!$B$4")], &[
        ("B1", "100000"), // principal, an input
        ("B2", "30"),     // years, an input
        ("B3", "7"),      // an input nothing reads
        ("B4", "250"),    // the fee nobody put on the page
        ("D1", "10"), ("E1", "0.05"), ("D2", "20"), ("E2", "0.055"), ("D3", "30"), ("E3", "0.06"),
        ("B6", "=VLOOKUP(B2,D1:E3,2)"),
        ("B7", "=-PMT(B6/12,B2*12,B1)+Fee+H9"),
        ("B8", "=B4*2"),
        ("B9", "=B7*3"), // reads the result, so is no part of it
    ]);
    let scope = book.scope(&["B1", "B2", "B3"], &["B7", "B8"]);
    assert_eq!(linked(&scope.inputs), [true, true, false]);
    assert_eq!(linked(&scope.outputs), [true, false]);
    assert_eq!(scope.formulas, 3);
    assert_eq!(book.show(&scope.fixed), "D1:E3 B4");
    assert_eq!(book.show(&scope.empty), "H9");
    assert_eq!((scope.needs, scope.obstacles), (vec![], vec![]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_the_host_must_provide_is_named_with_the_cells_that_ask() {
    let book = Book::with_names(&[("Asked", "=TODAY()")], &[
        ("A1", "2"),
        ("B1", "=CURVE(A1)"),
        ("B2", "=_xll.SPREAD(A1)"),
        ("B3", "=IF(A1>5,RAND(),NOW())"),
        ("B4", "=Asked+A1"),
        ("B5", "=NOSUCH(A1)"),
        ("B6", "=NOW()"), // not on the way to the result
        ("B7", "=LET(f,LAMBDA(x,x+1),f(A1))"),
        ("C1", "=SUM(B1:B5,B7)"),
    ]);
    let scope = book.scope(&["A1"], &["C1"]);
    assert_eq!(book.needs(&scope), [
        "Clock NOW B3", "Clock TODAY B4", "RandomNumbers RAND B3", "AddIn CURVE B1", "AddIn SPREAD B2",
        "UnknownFunction NOSUCH B5",
    ]);
    assert_eq!(scope.needs.iter().map(|need| need.available).collect::<Vec<_>>(), [true, true, true, true, false, false]);
    assert_eq!(book.show(&scope.fixed), "");
    // What a missing function would read is still listed, though its call is #NAME? without it.
    book.enter("B2", "=_xll.SPREAD(A1,D1:D2)");
    book.enter("D1", "7");
    let scope = book.scope(&["A1"], &["B2"]);
    assert_eq!((linked(&scope.outputs), book.show(&scope.fixed).as_str()), (vec![true], "D1"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_circle_is_named_by_its_cells_and_one_through_an_input_is_cut() {
    let cells = [
        ("A1", "1"),
        ("B1", "=A1+B3"), ("B2", "=SUM(B1,A1)"), ("B3", "=B2/2"), // a circle through a range
        ("C1", "=SUM(C1:C2)"), ("C2", "4"),                    // a cell that reads itself
        ("D1", "=ROW(D1)+COLUMNS(D1:D3)"),                     // asks only where it is
        ("E1", "=B3+C1+D1"),                                   // reads circles, is on none
    ];
    let book = Book::new(&cells);
    let scope = book.scope(&["A1"], &["E1"]);
    assert_eq!(book.obstacles(&scope), ["Circle B1:B3", "Circle C1"]);
    assert_eq!(book.show(&scope.fixed), "C2");
    assert_eq!(book.obstacles(&book.scope(&["B2", "C1"], &["E1"])), Vec::<String>::new());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_reference_an_input_chooses_is_an_obstacle_and_a_settled_one_is_not() {
    let book = Book::new(&[
        ("A1", "3"), ("A2", "C1"), ("C1", "10"), ("C3", "30"),
        ("B1", "=INDIRECT(\"C\"&A1)"),
        ("B2", "=INDIRECT(A2)"),
        ("B3", "=B1+B2"),
    ]);
    let scope = book.scope(&["A1"], &["B3"]);
    assert_eq!(book.obstacles(&scope), ["ChosenByInput B1"]);
    assert_eq!(book.show(&scope.fixed), "C1 A2 C3");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_spilled_cell_leads_to_its_formula_and_the_answer_follows_an_edit() {
    let book = Book::new(&[("A1", "3"), ("A2", "5"), ("B1", "=SEQUENCE(A1)*A2"), ("D1", "=B3")]);
    let inputs = vec![book.bind("A1")];
    let outputs = vec![book.bind("D1")];
    let scope = book.ask(inputs.clone(), outputs.clone());
    assert_eq!((scope.formulas, book.show(&scope.fixed).as_str(), linked(&scope.inputs)), (2, "A2", vec![true]));
    book.enter("B1", "=SEQUENCE(4)");
    let scope = book.ask(inputs, outputs);
    assert_eq!((scope.formulas, scope.fixed.len(), linked(&scope.inputs)), (2, 0, vec![false]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binding_whose_cells_are_gone_is_reported_and_the_rest_is_answered() {
    let book = Book::new(&[("A1", "3"), ("B1", "=A1")]);
    let lost = Bound { anchor: AnchorId(NonZeroU128::new(999).unwrap()), address: "Sheet1!C1".into() };
    let scope = book.ask(vec![book.bind("A1"), lost.clone()], vec![lost, book.bind("B1")]);
    assert_eq!(scope.inputs.iter().map(|port| port.source.is_some()).collect::<Vec<_>>(), [true, false]);
    assert_eq!(scope.outputs.iter().map(|port| port.source.is_some()).collect::<Vec<_>>(), [false, true]);
    assert_eq!((linked(&scope.inputs), linked(&scope.outputs)), (vec![true, false], vec![false, true]));
}
