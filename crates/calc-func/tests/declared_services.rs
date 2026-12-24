//! Every entry calc-func runs declares the services its kernel may use, and uses no other: a build
//! with debug assertions ends a call that asks for a service its declaration leaves out
//! (`crates/calc-func/src/declared.rs`). Every test holds the entries it calls to that; this one calls
//! every entry, over arguments chosen to reach the services. The arguments are samples, so an ask that
//! no test reaches is not seen.

use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
use calc_func::value::{
    ArrayShape, CalcArray, CalcValue, CallableArityShape, CallableValue, CellKey, ExcelText, GridArea, IdAllocator,
    NumericMode, OpaqueCallable, ReferenceLike, SheetId, WorksheetErrorCode,
};
use calc_func::{
    CallAbandoned, CallableInvoker, CellReader, EvalServices, FunctionCallScratch, FunctionCallTarget, HostFacts,
    ParameterClass, PivotLookup, PreparedArguments, RandomSource, ReferenceText, SubtotalExclusions, TextReference,
    Unreadable, WeekState, WorkbookFacts, area_cells, catalogue, invoke,
};
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// The most cells read of an area.
const CELLS_READ: usize = 8;

/// The services, each with an answer; the host's are of a one-sheet workbook.
#[derive(Clone, Copy)]
struct Answers {
    /// Whether the cells hold a list with labels, texts and a criterion, or numbers alone.
    texts: bool,
    caller: CellKey,
}

fn text(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

impl CellReader for Answers {
    fn read_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        for (at, cell) in area_cells(area).take(CELLS_READ).enumerate() {
            let value = match at / 2 {
                0 if self.texts => text("Label"),
                1 if self.texts => text("1/2"),
                2 if self.texts => text(">1.5"),
                _ => CalcValue::number(at as f64 + 1.0),
            };
            if visit(cell, &value).is_break() {
                break;
            }
        }
        Ok(())
    }
    fn subtotal_exclusions(&mut self, _: GridArea) -> Option<SubtotalExclusions> {
        Some(SubtotalExclusions::default())
    }
}

impl RandomSource for Answers {
    fn next_unit(&mut self) -> f64 {
        0.3
    }
}

impl ReferenceText for Answers {
    fn resolve(&mut self, _: &[u16], _: bool) -> TextReference {
        TextReference::Invalid
    }
}

impl WeekState for Answers {
    fn week_start(&self) -> Option<Option<u8>> {
        Some(Some(1))
    }
    fn set_week_start(&mut self, _: Option<Option<u8>>) {}
}

impl CallableInvoker for Answers {
    fn call(&mut self, _: &CalcValue, _: &[CalcValue]) -> Result<CalcValue, CallAbandoned> {
        Ok(CalcValue::number(1.0))
    }
}

impl HostFacts for Answers {
    fn pivot_data_cell(&mut self, _: &str, _: &[GridArea], _: &[(String, CalcValue)]) -> PivotLookup {
        PivotLookup::NotModelled
    }
    fn is_external_sheet(&mut self, _: SheetId) -> bool {
        false
    }
    fn caller(&mut self) -> Option<CellKey> {
        Some(self.caller)
    }
    fn is_formula(&mut self, _: CellKey) -> Option<bool> {
        Some(false)
    }
    fn formula_text(&mut self, _: CellKey) -> Option<Option<String>> {
        Some(None)
    }
    fn sheet_index(&mut self, _: SheetId) -> Option<u32> {
        Some(1)
    }
    fn sheet_named(&mut self, _: &str) -> Option<SheetId> {
        None
    }
    fn sheet_name(&mut self, _: SheetId) -> Option<String> {
        Some("Sheet1".to_owned())
    }
    fn sheet_count(&mut self) -> Option<u32> {
        Some(1)
    }
    fn workbook_facts(&mut self) -> Option<Arc<dyn WorkbookFacts>> {
        None
    }
}

#[derive(Debug)]
struct Lambda;

impl OpaqueCallable for Lambda {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

struct Arguments<'a>(&'a [CalcValue]);

impl PreparedArguments for Arguments<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        self.0[index].clone()
    }
}

/// The arguments tried at every position.
struct Samples {
    values: Vec<CalcValue>,
    references: Vec<CalcValue>,
    caller: CellKey,
}

impl Samples {
    fn new() -> Self {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let cell = |row, column| CellKey::new(sheet, row, column).unwrap();
        let area = |from, to| CalcValue::reference(ReferenceLike::area(GridArea::new(from, to).unwrap()));
        let lambda =
            |arity| CalcValue::callable(CallableValue::new(CallableArityShape::range(1, arity), "", Arc::new(Lambda)));
        let numbers: Vec<_> = (1..=4).map(|n| CalcValue::number(f64::from(n))).collect();
        let mixed = vec![text("1/2"), CalcValue::logical(true), text("a"), CalcValue::empty()];
        let held = vec![
            CalcValue::reference(ReferenceLike::cell(cell(1, 1))),
            CalcValue::reference(ReferenceLike::cell(cell(2, 1))),
            CalcValue::number(1.0),
            CalcValue::number(1.0),
        ];
        let square = |cells| CalcValue::array(CalcArray::new(ArrayShape { rows: 2, cols: 2 }, cells).unwrap());
        Samples {
            values: vec![
                CalcValue::number(1.0),
                CalcValue::number(2.0),
                CalcValue::number(0.5),
                CalcValue::number(0.0),
                CalcValue::number(-1.0),
                // A date, and small enough to be a count of rows.
                CalcValue::number(300.0),
                CalcValue::number(45_000.0),
                CalcValue::logical(true),
                CalcValue::logical(false),
                CalcValue::empty(),
                CalcValue::missing(),
                CalcValue::error(WorksheetErrorCode::NA),
                text("A1"),
                text("3"),
                text("1.5"),
                text("row"),
                text("numfile"),
                text(">0"),
                text("1/2/2020"),
                text("0.00"),
                square(numbers),
                square(mixed),
                square(held),
                lambda(1),
                lambda(255),
            ],
            references: vec![
                area(cell(1, 1), cell(4, 2)),
                CalcValue::reference(ReferenceLike::cell(cell(1, 1))),
                area(cell(1, 1), cell(500, 2)),
            ],
            caller: cell(9, 9),
        }
    }

    /// The values argument `index` of `target` may be.
    fn at(&self, target: FunctionCallTarget<'_>, index: usize) -> Vec<&CalcValue> {
        match target.parameter_class(index) {
            Some(ParameterClass::Reference) => self.references.iter().collect(),
            Some(ParameterClass::Value) => self.values.iter().collect(),
            _ => self.values.iter().chain(&self.references).collect(),
        }
    }
}

fn call(
    target: FunctionCallTarget<'_>,
    arguments: &[CalcValue],
    environment: &CalcEnvironment,
    answers: Answers,
    lotus: bool,
) {
    let (mut cells, mut random, mut text) = (answers, answers, answers);
    let (mut week, mut callables, mut host) = (answers, answers, answers);
    let mut services = EvalServices::with_cells(&NumericMode::Fast, &mut cells)
        .with_random(&mut random)
        .with_reference_text(&mut text)
        .with_week_state(&mut week)
        .with_callables(&mut callables)
        .with_host(&mut host)
        .with_environment(environment);
    if lotus {
        services = services.with_lotus_evaluation();
    }
    // The answer does not matter, a refusal included.
    let _ = invoke(target, &mut Arguments(arguments), &mut services, &mut FunctionCallScratch::new());
}

/// Calls `target` with each count of arguments up to four past the fewest: over 200 random choices, and
/// over each value in each place beside arguments that are otherwise all alike.
fn exercise(target: FunctionCallTarget<'_>, samples: &Samples, environment: &CalcEnvironment) {
    let mut state = 1u64;
    let mut pick = |below: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    let arity = target.arity();
    for count in arity.min..=arity.max.min(arity.min + 4) {
        let choices: Vec<_> = (0..count).map(|index| samples.at(target, index)).collect();
        for turn in 0..if count == 0 { 1 } else { 200 } {
            let arguments: Vec<_> = choices.iter().map(|choice| choice[pick(choice.len())].clone()).collect();
            let answers = Answers { texts: turn % 2 == 0, caller: samples.caller };
            call(target, &arguments, environment, answers, turn % 4 == 0);
        }
        for (alike, texts) in [(0, false), (0, true), (1, false), (2, false), (2, true)] {
            let base: Vec<_> = choices.iter().map(|choice| choice[alike].clone()).collect();
            for (index, choice) in choices.iter().enumerate() {
                for &value in choice {
                    let mut arguments = base.clone();
                    arguments[index] = value.clone();
                    let answers = Answers { texts, caller: samples.caller };
                    call(target, &arguments, environment, answers, false);
                }
            }
        }
    }
}

/// Native-only: it catches the panic of each failing entry, and WebAssembly ends at the first one.
#[test]
#[cfg(debug_assertions)]
fn every_entry_declares_the_services_it_asks_for() {
    let environment = CalcEnvironment {
        profile: Some(FormatProfile::for_culture("en-US").unwrap()),
        now: Some(46_000.5),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let samples = Samples::new();
    let failed: Vec<_> = catalogue()
        .targets()
        .filter(|&target| catch_unwind(AssertUnwindSafe(|| exercise(target, &samples, &environment))).is_err())
        .map(FunctionCallTarget::spelling)
        .collect();
    assert!(failed.is_empty(), "each says above which service it asked for: {}", failed.join(", "));
}
