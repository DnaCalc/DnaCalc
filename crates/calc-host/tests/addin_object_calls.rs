//! Excel's object model as an add-in without COM calls it: worksheet values in and out (dc-4oxcr).

use calc_host::automation::{HostRuntime, WorkbookAutomation};
use calc_host::value::{ArrayShape, CalcArray, CalcValue, ExcelText};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_object_model::addin_calls::AddinObjects;
use std::rc::Rc;
use std::sync::Arc;

struct Application;

impl calc_object_model::profile::ApplicationHost for Application {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, _: &str, _: &[calc_object_model::AutoValue]) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        unreachable!()
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}

impl calc_host::automation::AutomationHost for Application {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError>,
    ) -> Option<Result<calc_object_model::AutoValue, calc_object_model::AutoError>> {
        None
    }
    fn with_session(
        &self,
        _: &mut dyn FnMut(&HostSession) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError>,
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        Err(calc_object_model::AutoError::Disconnected)
    }
}

fn text(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

/// The answer's type, and its cells after the first row or, of one value, that value.
fn read(answer: &CalcValue) -> (String, Vec<CalcValue>) {
    let answer = answer.as_array().expect("an answer is an array");
    let cells: Vec<_> = answer.iter_row_major().cloned().collect();
    let kind = cells[0].as_text().unwrap().to_string_lossy();
    let start = if answer.shape().rows == 1 || kind == "x" { 1 } else { answer.shape().cols };
    (kind, cells[start..].to_vec())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_add_in_without_com_edits_and_reads_cells() {
    let source = Arc::new(MemorySource::new(blank_package()));
    let options = HostOptions { calc_mode: Some(calc_host::CalcMode::Automatic), ..HostOptions::default() };
    let mut session = HostSession::open(source, &OpenPolicy::default(), options).unwrap();
    let runtime = HostRuntime::new();
    let model = Rc::new(WorkbookAutomation::with_runtime(Rc::new(Application), &runtime));
    let objects = AddinObjects::default();
    let number = CalcValue::number;
    model.with_event_session(&mut session, false, || {
        let call = |target: f64, member: &str, how: &str, kinds: &str, args: &[CalcValue]| {
            let operands = [&[number(target), text(member), text(how), text(kinds)], args].concat();
            read(&objects.call(model.as_ref(), &operands))
        };
        let range = |address: &str| {
            let (kind, value) = call(0., "Range", "get", "", &[text(address)]);
            assert_eq!(kind, "o:Range");
            value[0].as_number().unwrap()
        };
        let cells = |rows, cols, cells: Vec<CalcValue>| CalcValue::array(CalcArray::new(ArrayShape { rows, cols }, cells).unwrap());

        let all = range("A1:B3");
        let given = cells(3, 2, vec![number(2.), text("two"), number(45_000.), CalcValue::logical(true), number(7.), number(25.)]);
        // The third is a date.
        assert_eq!(call(all, "value", "put", "a1,1:v2dv3", &[given]), ("v".into(), vec![CalcValue::empty()]));
        assert_eq!(call(range("C1"), "Formula", "put", "", &[text("=SUM(A1:B3)")]).0, "v");
        assert_eq!(call(range("C1"), "Value2", "get", "", &[]), ("v".into(), vec![number(45_034.)]));
        // Value keeps the types that the cells' formats show, Value2 has numbers alone.
        let (kind, values) = call(all, "Value", "get", "", &[]);
        assert_eq!((kind.as_str(), &values[2]), ("a1,1:v2dv3", &number(45_000.)));
        let (kind, values) = call(all, "Value2", "get", "", &[]);
        assert_eq!((kind.as_str(), &values[2], &values[5]), ("a1,1", &number(45_000.), &number(25.)));

        // A whole number comes back as one, an object by its class, and an argument can be an object.
        assert_eq!(call(all, "Count", "get", "", &[]), ("i".into(), vec![number(6.)]));
        assert_eq!(call(0., "ActiveWorkbook", "get", "", &[]).0, "o:Workbook");
        let both = call(0., "Union", "call", "o o", &[number(range("A1")), number(range("C1"))]);
        assert_eq!(both.0, "o:Range");

        // `Cells(1, 10)`: Cells takes no argument, and what it answers does. Count answers no object.
        let sheet = call(0., "ActiveSheet", "get", "", &[]).1[0].as_number().unwrap();
        let (kind, cell) = call(sheet, "Cells", "call", "i i", &[number(1.), number(10.)]);
        assert_eq!(kind, "o:Range");
        let address = call(cell[0].as_number().unwrap(), "Address", "get", "", &[]);
        assert_eq!(address.1, [text("$J$1")]);
        assert_eq!(call(all, "Count", "call", "i", &[number(1.)]).0, "x");

        // Errors carry Automation's number and words, and leave the add-in running.
        let (kind, error) = call(all, "Values", "get", "", &[]);
        assert_eq!((kind.as_str(), &error[0]), ("x", &number(438.)));
        assert!(error[2].as_text().unwrap().to_string_lossy().contains("Range.Values"), "{error:?}");
        assert_eq!(call(0., "Range", "get", "", &[text("no such name")]).0, "x");

        // A released object is gone, and the others stay.
        let held = objects.held();
        // A language without the type library asks what a member is, and for a constant's value.
        assert_eq!(call(all, "Offset", "describe", "", &[]), ("v".into(), vec![text("property RowOffset? ColumnOffset?")]));
        assert_eq!(call(all, "value2", "describe", "", &[]), ("v".into(), vec![text("property")]));
        assert_eq!(call(all, "Clear", "describe", "", &[]), ("v".into(), vec![text("method")]));
        assert_eq!(call(all, "Nothing", "describe", "", &[]).0, "x");
        assert_eq!(call(0., "xlUp", "constant", "", &[]), ("i".into(), vec![number(-4162.)]));
        assert_eq!(call(0., "xlNoSuchName", "constant", "", &[]).0, "x");
        call(0., "", "release", "", &[number(all), number(9_999.)]);
        assert_eq!(objects.held(), held - 1);
        assert_eq!(call(all, "Count", "get", "", &[]).0, "x");
    });
    objects.release_all(model.as_ref());
    assert_eq!(objects.held(), 0);
}
