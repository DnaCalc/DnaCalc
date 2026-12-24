//! What an entry declares it may use (`ContextFacility`) against what its kernel uses: every entry
//! runs on a spread of arguments with services that note each use. An entry with a declaration that
//! uses anything it does not name fails. The arguments are samples, so a use they do not reach is not
//! seen; an entry with no declaration is unclassified and is not judged. The numeric mode and
//! separators supplied without a locale leave no trace here and are not judged.

use calc_catalogue::ContextFacility as Facility;
use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
use calc_func::value::{
    ArrayShape, CalcArray, CalcValue, CallableArityShape, CallableValue, CellKey, ExcelText,
    GridArea, IdAllocator, NumericMode, OpaqueCallable, ReferenceLike, SheetId,
};
use calc_func::{
    CallAbandoned, CallableInvoker, CellReader, EvalServices, FunctionCallScratch,
    FunctionCallTarget, HostFacts, ParameterClass, PivotLookup, PreparedArguments, RandomSource,
    ReferenceText, SubtotalExclusions, TextReference, Unreadable, WeekState, WorkbookFacts,
    area_cells, catalogue, invoke,
};
use std::cell::RefCell;
use std::ops::ControlFlow;
use std::sync::Arc;

/// The facilities used so far.
#[derive(Default)]
struct Uses(RefCell<Vec<Facility>>);

impl Uses {
    fn note(&self, facility: Facility) {
        let mut seen = self.0.borrow_mut();
        if !seen.contains(&facility) {
            seen.push(facility);
        }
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

struct Cells<'a>(&'a Uses);

impl CellReader for Cells<'_> {
    fn read_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        self.0.note(Facility::Cells);
        for (at, cell) in area_cells(area).enumerate() {
            if visit(cell, &CalcValue::number(at as f64 + 1.0)).is_break() {
                break;
            }
        }
        Ok(())
    }
    fn rows_hold_a_cell(&mut self, _: SheetId, _: u32, _: u32) -> Option<bool> {
        self.0.note(Facility::Cells);
        Some(true)
    }
    fn subtotal_exclusions(&mut self, _: GridArea) -> Option<SubtotalExclusions> {
        self.0.note(Facility::Cells);
        Some(SubtotalExclusions::default())
    }
}

struct Random<'a>(&'a Uses);

impl RandomSource for Random<'_> {
    fn next_unit(&mut self) -> f64 {
        self.0.note(Facility::Random);
        0.3
    }
}

struct Text<'a>(&'a Uses);

impl ReferenceText for Text<'_> {
    fn resolve(&mut self, _: &[u16], _: bool) -> TextReference {
        self.0.note(Facility::ReferenceText);
        TextReference::Invalid
    }
}

struct Week<'a>(&'a Uses);

impl WeekState for Week<'_> {
    fn week_start(&self) -> Option<Option<u8>> {
        self.0.note(Facility::WeekState);
        Some(Some(1))
    }
    fn set_week_start(&mut self, start: Option<Option<u8>>) {
        self.0.note(if start == Some(None) {
            Facility::WeekReset
        } else {
            Facility::WeekState
        });
    }
}

#[derive(Debug)]
struct Lambda;

impl OpaqueCallable for Lambda {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

struct Callables<'a>(&'a Uses);

impl CallableInvoker for Callables<'_> {
    fn call(&mut self, _: &CalcValue, _: &[CalcValue]) -> Result<CalcValue, CallAbandoned> {
        self.0.note(Facility::Callables);
        Ok(CalcValue::number(1.0))
    }
}

struct Host<'a>(&'a Uses, SheetId);

impl Host<'_> {
    fn answer<T>(&self, answer: T) -> T {
        self.0.note(Facility::Host);
        answer
    }
}

impl HostFacts for Host<'_> {
    fn pivot_data_cell(
        &mut self,
        _: &str,
        _: &[GridArea],
        _: &[(String, CalcValue)],
    ) -> PivotLookup {
        self.answer(PivotLookup::NotModelled)
    }
    fn pivot_table_at(&mut self, _: &[GridArea]) -> Option<bool> {
        self.answer(Some(false))
    }
    fn is_external_sheet(&mut self, _: SheetId) -> bool {
        self.answer(false)
    }
    fn caller(&mut self) -> Option<CellKey> {
        self.answer(CellKey::new(self.1, 9, 9).ok())
    }
    fn is_formula(&mut self, _: CellKey) -> Option<bool> {
        self.answer(Some(false))
    }
    fn formula_text(&mut self, _: CellKey) -> Option<Option<String>> {
        self.answer(Some(None))
    }
    fn sheet_index(&mut self, _: SheetId) -> Option<u32> {
        self.answer(Some(1))
    }
    fn sheet_named(&mut self, _: &str) -> Option<SheetId> {
        self.answer(Some(self.1))
    }
    fn sheet_name(&mut self, _: SheetId) -> Option<String> {
        self.answer(Some("Sheet1".to_owned()))
    }
    fn sheet_count(&mut self) -> Option<u32> {
        self.answer(Some(1))
    }
    fn last_used_row(&mut self, _: SheetId) -> Option<u32> {
        self.answer(Some(20))
    }
    fn workbook_facts(&mut self) -> Option<Arc<dyn WorkbookFacts>> {
        self.answer(None)
    }
}

/// Calls `target` and gives its outcome as text, noting the services it used.
fn call(
    target: FunctionCallTarget<'_>,
    arguments: &[CalcValue],
    sheet: SheetId,
    environment: Option<&CalcEnvironment>,
    uses: &Uses,
) -> String {
    let (mut cells, mut random, mut text) = (Cells(uses), Random(uses), Text(uses));
    let (mut week, mut callables, mut host) = (Week(uses), Callables(uses), Host(uses, sheet));
    let mut services = EvalServices::with_cells(&NumericMode::Fast, &mut cells)
        .with_random(&mut random)
        .with_reference_text(&mut text)
        .with_week_state(&mut week)
        .with_callables(&mut callables)
        .with_host(&mut host);
    if let Some(environment) = environment {
        services = services.with_environment(environment);
    }
    format!(
        "{:?}",
        invoke(
            target,
            &mut Arguments(arguments),
            &mut services,
            &mut FunctionCallScratch::new()
        )
    )
}

/// The facilities `target` used over the sample arguments.
fn used(
    target: FunctionCallTarget<'_>,
    sheet: SheetId,
    environment: &CalcEnvironment,
) -> Vec<Facility> {
    let cell = CellKey::new(sheet, 1, 1).unwrap();
    let area = GridArea::new(cell, CellKey::new(sheet, 4, 2).unwrap()).unwrap();
    let references = [
        CalcValue::reference(ReferenceLike::area(area)),
        CalcValue::reference(ReferenceLike::cell(cell)),
    ];
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    let numbers: Vec<_> = (1..=4).map(|n| CalcValue::number(f64::from(n))).collect();
    let mut values = vec![
        CalcValue::number(1.0),
        CalcValue::number(2.0),
        CalcValue::number(0.5),
        // A date, and small enough to be a count of rows.
        CalcValue::number(300.0),
        CalcValue::logical(true),
        text("A1"),
        text("3"),
        text("row"),
        text(">0"),
        text("1/2/2020"),
        CalcValue::array(CalcArray::new(ArrayShape { rows: 2, cols: 2 }, numbers).unwrap()),
    ];
    let lambda = |arity| {
        CalcValue::callable(CallableValue::new(
            CallableArityShape::range(1, arity),
            "",
            Arc::new(Lambda),
        ))
    };
    values.extend([lambda(1), lambda(255)]);
    let plain = values.len();
    values.extend(references.clone());

    let uses = Uses::default();
    let mut state = 1u64;
    let mut pick = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    let arity = target.arity();
    for count in arity.min..=arity.max.min(arity.min + 4) {
        for _ in 0..if count == 0 { 1 } else { 200 } {
            let arguments: Vec<_> = (0..count)
                .map(|index| match target.parameter_class(index) {
                    Some(ParameterClass::Reference) => references[pick(references.len())].clone(),
                    Some(ParameterClass::Value) => values[pick(plain)].clone(),
                    _ => values[pick(values.len())].clone(),
                })
                .collect();
            // A call reads the environment when it answers otherwise without one.
            let with = call(target, &arguments, sheet, Some(environment), &uses);
            if with != call(target, &arguments, sheet, None, &uses) {
                uses.note(Facility::Environment);
            }
        }
    }
    uses.0.into_inner()
}

#[test]
fn a_declared_entry_uses_only_the_services_it_declares() {
    let environment = CalcEnvironment {
        profile: Some(FormatProfile::for_culture("en-US").unwrap()),
        now: Some(46_000.5),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
    let mut undeclared = Vec::new();
    let mut seen = Vec::new();
    for target in catalogue().targets() {
        let Some(declared) =
            calc_catalogue::declaration(target.id()).and_then(|entry| entry.context_facilities())
        else {
            continue;
        };
        for facility in used(target, sheet, &environment) {
            if !seen.contains(&facility) {
                seen.push(facility);
            }
            // An entry that may leave a week start may end one too.
            let covered = declared.contains(&facility)
                || facility == Facility::WeekReset && declared.contains(&Facility::WeekState);
            if !covered {
                undeclared.push(format!(
                    "{} uses {facility:?}, which its declaration leaves out",
                    target.spelling()
                ));
            }
        }
    }
    assert!(undeclared.is_empty(), "{}", undeclared.join("\n"));
    // Each service that leaves a trace was used by some entry, so none of the samples went dead.
    for facility in [
        Facility::Cells,
        Facility::Random,
        Facility::ReferenceText,
        Facility::Environment,
        Facility::Host,
        Facility::Callables,
        Facility::WeekState,
        Facility::WeekReset,
    ] {
        assert!(seen.contains(&facility), "no entry used {facility:?}");
    }
}
