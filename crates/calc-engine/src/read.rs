//! What a recalculation's evaluations read: the sheets of the input snapshot for CalcFml's
//! binding, and the cells of the workbook for its evaluation.
//!
//! A literal cell's value is its authored input, read from the snapshot's page. A formula cell's
//! value is the result this recalculation staged for it, or else the published result when that
//! was calculated. Scoped scalar boundary reads use an admission-time pin and retain cache
//! qualifications; all other file-cache reads, refused results and unfinished in-scope formulas
//! are withheld. The engine's reader is the only source of what an
//! evaluation reads: a caller's [`ReadObserver`] sees the runs it reports and cannot change them,
//! and is shown what CalcFml's evaluator reports of each evaluation it ran.

use crate::result::{Calculation, FormulaResult};
use crate::spill::{Spill, SpillIndex};
use crate::state::{ArrayRole, Binding, EngineState};
use calc_doc_model::{ArrayFormula, ArrayKind, CellInput, ExternalSheet, FormulaText, ModelRoot, NameScope, RowHidden};
use calc_fml::reference::{
    CellRead, CellRun, ExternalBookRef, NameDefinition, NameScope as FmlNameScope,
    ReadContractError, ReferenceReader, SpillExtent, TableInfo, TableLookup,
};
use calc_fml::{
    EvalFault, EvaluationReport, ExecutedCall, HostFacts, ReferenceCatalog, ResolvedReference,
    SubtotalExclusions,
};
use calc_value::{CalcValue, CellKey, GridArea, NodeId, SheetId, WorksheetErrorCode};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

#[cfg(test)]
thread_local! {
    static OBSERVATION_SNAPSHOTS: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
mod provider_tests {
    use super::*;

    /// dc-ac1r6: while each worksheet call is suspended it owns its captured
    /// workbook. Published read evidence keeps the frontier and source lineage.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn completed_worksheet_calls_release_their_captured_workbooks() {
        use calc_doc_model::{
            AuthoredRevision, CachedValue, FileCached, FiniteNumber, FormulaText, SheetEntry,
            SheetKey, SheetName, SheetVisibility, SourcePart,
        };
        use calc_fml::{
            CallableTable, UserFunction, UserFunctionContext, UserFunctionInvocation,
            UserFunctionStep, UserInvocationFrame,
        };
        use calc_value::{ExcelText, NumericMode, ReferenceLike};
        use std::{
            rc::Rc,
            sync::{Arc, Weak},
        };

        #[derive(Debug)]
        struct Peek {
            at: CellKey,
            views: RefCell<Vec<Weak<CachedReadView>>>,
        }

        #[derive(Debug)]
        struct PausedPeek {
            at: CellKey,
            first: Option<CalcValue>,
        }

        impl UserFunction for Peek {
            fn cached_reads(&self) -> bool {
                true
            }

            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                panic!("this call uses the resumable worksheet route")
            }

            fn begin_call(
                &self,
                _: &[CalcValue],
                frame: UserInvocationFrame,
                _: &mut dyn UserFunctionContext,
            ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
                let view = frame
                    .read_view
                    .downcast_ref::<crate::contract::InvocationReadView>()
                    .unwrap();
                self.views.borrow_mut().push(Arc::downgrade(&view.view.0));
                Ok(Some(Box::new(PausedPeek {
                    at: self.at,
                    first: None,
                })))
            }
        }

        impl UserFunctionInvocation for PausedPeek {
            fn resume(
                &mut self,
                context: &mut dyn UserFunctionContext,
                _: u64,
            ) -> Result<UserFunctionStep, String> {
                let value = context.values_of(&ReferenceLike::cell(self.at))?;
                if let Some(first) = self.first.take() {
                    assert_eq!(first, value);
                    Ok(UserFunctionStep::Complete(value))
                } else {
                    self.first = Some(value);
                    Ok(UserFunctionStep::Suspended)
                }
            }
        }

        let sheet = SheetId::from_parts(0, 0);
        let at = |row, col| CellKey::new(sheet, row, col).unwrap();
        let formula = |text| {
            CellInput::Formula(FormulaText::new(ExcelText::from_interop_assignment(text)).unwrap())
        };
        let root = ModelRoot::with_cells(
            AuthoredRevision::new(0),
            vec![SheetEntry::new(
                sheet,
                SheetKey::new(1),
                SheetName::new(ExcelText::from_interop_assignment("Sheet1")).unwrap(),
                SheetVisibility::Visible,
            )],
            [(at(1, 1), formula("1+2"))]
                .into_iter()
                .chain((1..=16).map(|row| (at(row, 2), formula("Peek()")))),
        )
        .unwrap();
        let source = Arc::new(SourcePart::new("xl/worksheets/sheet1.xml".into(), 1, 2));
        let cache = FileCached::new(
            CachedValue::Number(FiniteNumber::new(77.0).unwrap()),
            source.clone(),
        );
        let mut state = EngineState::with_file_caches(&root, [(at(1, 1), cache)]).unwrap();
        let peek = Rc::new(Peek {
            at: at(1, 1),
            views: RefCell::default(),
        });
        let mut functions = CallableTable::new();
        functions.register("Peek", peek.clone()).unwrap();
        state.set_callable_bindings(&root, functions.bindings());
        let scope = crate::CalcScope::Range(vec![GridArea::new(at(1, 2), at(16, 2)).unwrap()]);
        let mut work = crate::begin_recalc_scoped(
            &mut state,
            &root,
            NumericMode::Fast,
            scope,
            crate::EvalSelection::ForceAll,
        )
        .unwrap()
        .with_functions(&functions);
        let view = state.result_view();
        OBSERVATION_SNAPSHOTS.with(|count| count.set(0));
        let advance = |work: &mut _| {
            crate::step(
                &state,
                &root,
                work,
                crate::WorkBudget::evaluations(1),
                &mut Unobserved,
            )
        };
        advance(&mut work);
        assert_eq!(peek.views.borrow().len(), 1);
        assert!(
            peek.views.borrow()[0].upgrade().is_some(),
            "suspended call keeps its view"
        );
        while let crate::RecalcProgress::Pending { .. } = advance(&mut work) {}
        crate::finish(&mut state, &root, work).unwrap();
        for row in 1..=16 {
            let result = state.result(at(row, 2)).unwrap();
            assert_eq!(result.calculated().unwrap().0, &CalcValue::number(77.0));
            let reads = &result.stamp().unwrap().reads;
            assert!(reads.uses_imported_cache);
            assert_eq!(reads.observations.len(), 1);
            let observation = &reads.observations[0];
            assert_eq!(observation.view.frontier().model, root.revision());
            assert_eq!(observation.view.frontier().results, view);
            assert_eq!(
                observation.lineage.as_ref().unwrap().imported_sources,
                [source.clone()]
            );
        }
        assert_eq!(peek.views.borrow().len(), 16);
        let retained = peek
            .views
            .borrow()
            .iter()
            .filter(|view| view.strong_count() != 0)
            .count();
        assert_eq!(
            retained, 0,
            "completed worksheet calls retaining a workbook snapshot"
        );
        assert_eq!(OBSERVATION_SNAPSHOTS.with(Cell::get), 1);

        // A producer can acquire a new requirement while its published result stays visible.
        // A new callback sees the dirty lineage while an existing pin keeps its original cut.
        let progress = Progress::new(0);
        let spills = SpillIndex::default();
        let capture = |state: &EngineState| {
            CachedReadLease::capture(
                state,
                &root,
                state.linked_workbooks.clone(),
                &progress,
                &spills,
                state.volatile_input_version,
                None,
                None,
                &BTreeSet::new(),
            )
        };
        let observed = at(1, 2);
        let previous = capture(&state);
        let producer = state.node_at(observed).unwrap();
        state.contract.invalidate([producer]);
        let current = capture(&state);
        assert_eq!(previous.frontier().results, current.frontier().results);
        assert!(!previous.0.cache.entries[&observed].dirty);
        assert!(current.0.cache.entries[&observed].dirty);
        assert_eq!(current.0.cache.entries[&observed].value, CalcValue::number(77.0));
    }

    /// DNA provenance control: shape access keeps external ancestry without granting value access.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn refused_scalar_shape_keeps_external_provenance_and_denies_its_value() {
        use calc_doc_model::{
            AuthoredRevision, CellInput, FormulaText, SheetEntry, SheetKey, SheetName,
            SheetVisibility,
        };
        use calc_value::ExcelText;
        let sheet = SheetId::from_parts(0, 0);
        let at = CellKey::new(sheet, 1, 1).unwrap();
        let root = ModelRoot::with_cells(
            AuthoredRevision::new(0),
            vec![SheetEntry::new(
                sheet,
                SheetKey::new(1),
                SheetName::new(ExcelText::from_utf16_code_units(
                    "Sheet1".encode_utf16().collect(),
                ))
                .unwrap(),
                SheetVisibility::Visible,
            )],
            [(
                at,
                CellInput::Formula(
                    FormulaText::new(ExcelText::from_utf16_code_units(
                        "A1+1".encode_utf16().collect(),
                    ))
                    .unwrap(),
                ),
            )],
        )
        .unwrap();
        let state = EngineState::new(&root);
        let node = state.node_at(at).unwrap();
        let pin = BoundarySnapshot {
            view: state.result_view(),
            asked: None,
            entries: BTreeMap::from([(
                at,
                BoundaryValue {
                    node,
                    value: CalcValue::number(77.),
                    dirty: true,
                    imported: false,
                    external: true,
                    source: None,
                    extent: None,
                },
            )]),
            spills: SpillIndex::default(),
            empty: CalcValue::empty(),
            refused: BTreeSet::new(),
            provisional: BTreeSet::new(),
            external_entries: BTreeSet::new(),
        };
        let progress = Progress::new(1);
        let spills = SpillIndex::default();
        let refused = BTreeSet::from([node]);
        let scope = crate::CalcScope::Range(vec![GridArea::cell(at)]);
        let denial = Cell::new(None);
        let used = Cell::new(false);
        let uncomputed = Cell::new(None);
        let mut reader = WorkbookReader::new(
            RecalcView {
                linked_workbooks: &state.linked_workbooks,
                cached_observation: false,
                displayed_values: false,
                caller: None,
                scope: Some(&scope),
                range_refused: Some(&refused),
                boundary: Some(&denial),
                boundary_caches: Some(&pin),
                boundary_used: Some(&used),
                workbook_facts: None,
                inputs: &root,
                state: &state,
                progress: &progress,
                spills: &spills,
                iterates: None,
                sought: None,
                kept: None,
                own_cells: None,
            },
            &uncomputed,
        );
        assert!(
            matches!(reader.spill_extent(at), SpillExtent::Area(area) if area == GridArea::cell(at))
        );
        assert!(used.get() && reader.read_external_links());
        assert!(matches!(reader.formula_lookup(at), Ok(None)));
        assert_eq!(denial.get(), Some(iterative_range_denial()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn provider_targets_are_not_rebound_by_ambiguous_file_name() {
        let book = |folder: &str| calc_doc_model::ExternalBook {
            target: Some("probe.xlam".into()),
            absolute_target: Some(format!("file:///C:/{folder}/probe.xlam")),
            file_name: Some("probe.xlam".into()),
            sheets: Vec::new(),
            defined_names: Vec::new(),
            ..Default::default()
        };
        let definitions = calc_doc_model::Definitions::default()
            .with_external_books(vec![Some(book("original")), Some(book("other"))]);
        let root = ModelRoot::with_definitions(
            calc_doc_model::AuthoredRevision::new(0),
            Vec::new(),
            [],
            calc_doc_model::SkinLayout::default(),
            definitions,
        )
        .unwrap();
        let catalog = SnapshotCatalog::new(&root);
        assert_eq!(
            catalog.external_function_target(&ExternalBookRef::Number(1)),
            Some("file:///C:/original/probe.xlam".into())
        );
        assert_eq!(
            catalog.external_function_target(&ExternalBookRef::Number(2)),
            Some("file:///C:/other/probe.xlam".into())
        );
        assert_eq!(
            catalog.external_function_target(&ExternalBookRef::File("probe.xlam".into())),
            None
        );
        assert_eq!(
            catalog.external_function_target(&ExternalBookRef::File(
                "file:///C:/original/probe.xlam".into()
            )),
            Some("file:///C:/original/probe.xlam".into())
        );
        assert_eq!(
            catalog.external_function_target(&ExternalBookRef::File(
                "file:///C:/missing/probe.xlam".into()
            )),
            None
        );
    }
}
use std::ops::ControlFlow;

/// Observes a recalculation's evaluations on the evaluation route, apart from what the
/// recalculation publishes (plan 6.5 and 10.1). [`crate::step`] shows it:
///
/// - [`ReadObserver::observe`]: each run the engine's reader reports for an area that the
///   evaluation of the formula at `formula` asks for, before the evaluation receives that run, so
///   it sees exactly the runs the evaluation receives. `offset` is the index of the run's first
///   cell within `area`, in row-major order from 0: a run at offset 0 begins a read.
/// - [`ReadObserver::called`]: each catalogue call the evaluation ran, as CalcFml's evaluator
///   reports it ([`calc_fml::EvaluationObserver`]), with the near-zero check's inserted negations
///   marked synthetic.
/// - [`ReadObserver::evaluated`]: the outcome of each evaluation, in the report CalcFml's
///   evaluator makes before returning it ([`calc_fml::EvaluationReport`], which only the evaluator
///   can make), forwarded unchanged with the recalculation's revision, tick and numeric mode
///   ([`ObservedEvaluation`]). It is shown before the formula activation returns its terminal outcome, so it
///   is not the engine's account of the value it then stages; [`crate::finish`], which publishes,
///   is given no observer. A formula CalcFml refused to compile is not evaluated and is not shown.
///
/// An observer cannot change what an evaluation reads or returns: it is given no reader, sink or
/// result, only what it is shown, borrowed. Its one effect is to stop the recalculation: returning
/// [`ControlFlow::Break`] from `observe` withholds the run, the evaluation receives the rest of
/// the area as cells the reader cannot supply, and the recalculation fails with
/// [`crate::RecalcFailure::ReadFailed`] and publishes nothing. `called` and `evaluated` record
/// nothing unless an observer implements them.
pub trait ReadObserver {
    /// Whether one completed observation suffices for identical reads within a call.
    /// Observers that count reads or may stop on a repeated visit keep the default.
    fn can_reuse_reads(&self) -> bool {
        false
    }

    /// Whether the observer observes nothing at all (dc-2m0): none of its methods records or
    /// stops anything, so a recalculation may evaluate formulas on several threads and show it
    /// nothing in order. The default is `false`.
    fn is_silent(&self) -> bool {
        false
    }

    /// Observe a calculation read with the supplied provenance.
    fn observe(
        &mut self,
        formula: CellKey,
        area: GridArea,
        offset: u64,
        run: CellRun<'_>,
    ) -> ControlFlow<()>;

    /// A catalogue call the evaluation of the formula at `formula` ran.
    fn called(&mut self, formula: CellKey, call: ExecutedCall) {
        let _ = (formula, call);
    }

    /// Whether the observer wants [`ReadObserver::node`] (dc-dnbcq.1). Nodes are shown only for
    /// formulas bound while [`crate::EngineState::set_node_tracing`] was on. The default is false.
    fn wants_nodes(&self) -> bool {
        false
    }

    /// A node of the formula at `formula` ran and produced `node.value()`, in the order the
    /// evaluator ran it (operands before the operation), as CalcFml's evaluator reports it
    /// ([`calc_fml::EvaluationObserver::evaluated`]). Shown before the evaluation's outcome, and
    /// forgotten with the calls and reads when the evaluation is deferred ([`ReadObserver::deferred`]).
    fn node(&mut self, formula: CellKey, node: calc_fml::EvaluatedNode<'_>) {
        let _ = (formula, node);
    }

    /// One evaluation's outcome, as the evaluator reported it.
    fn evaluated(&mut self, evaluation: ObservedEvaluation<'_>) {
        let _ = evaluation;
    }

    /// The evaluation of the formula at `formula` resolved reference text to an area as it ran
    /// (INDIRECT's), as CalcFml's evaluator reported it ([`calc_fml::EvaluationObserver::resolved`]).
    /// The engine files the area as one of the formula's dynamic prerequisites.
    fn resolved(&mut self, formula: CellKey, reference: ResolvedReference) {
        let _ = (formula, reference);
    }

    /// The evaluation of the formula at `formula` read `cell`, which this recalculation has yet
    /// to calculate, so its result was discarded and the formula waits to be evaluated again once
    /// `cell` is. The calls and reads shown for that evaluation since it began were of the
    /// discarded attempt, and [`ReadObserver::evaluated`] was not shown its outcome.
    fn deferred(&mut self, formula: CellKey, cell: CellKey) {
        let _ = (formula, cell);
    }
}

/// One evaluation as [`ReadObserver::evaluated`] is shown it: the report CalcFml's evaluator made
/// of it ([`EvaluationReport`]: the formula cell evaluated, the numeric mode and the outcome, a
/// value or a typed refusal), and the calculation the recalculation ran it in (the authored
/// revision its inputs came from, the recalculation's tick and the numeric mode).
///
/// The engine adds only the calculation. It cannot make a report, which only CalcFml's evaluator
/// can, nor change one, and it passes on each report it is shown at most once (a report is not
/// `Clone`): an evaluation the evaluator did not report cannot reach an observer. The value is
/// the evaluator's, whether or not the engine then publishes it as calculated (a value no cell
/// holds here is published as not modelled).
#[derive(Debug)]
pub struct ObservedEvaluation<'a> {
    calculation: &'a Calculation,
    report: EvaluationReport<'a>,
    /// The cell of a what-if data table whose value the evaluation gave, when it was one.
    table_cell: Option<CellKey>,
}

impl<'a> ObservedEvaluation<'a> {
    pub(crate) fn new(calculation: &'a Calculation, report: EvaluationReport<'a>) -> Self {
        ObservedEvaluation {
            calculation,
            report,
            table_cell: None,
        }
    }

    /// The evaluation of a data table's formula under the substitution of the table cell `cell`
    /// (dc-10y): the cell's value is the value it returned.
    pub(crate) fn for_table_cell(
        calculation: &'a Calculation,
        report: EvaluationReport<'a>,
        cell: CellKey,
    ) -> Self {
        ObservedEvaluation {
            calculation,
            report,
            table_cell: Some(cell),
        }
    }

    /// The formula cell evaluated: the anchor of the instance CalcFml's evaluator ran, or for a
    /// data table's cell, that cell, whose value the evaluation of the table's formula under its
    /// substitution gave.
    pub fn formula(&self) -> CellKey {
        self.table_cell
            .unwrap_or_else(|| self.report.anchor().cell())
    }

    /// Return the calculation evidence associated with the value.
    pub fn calculation(&self) -> &'a Calculation {
        self.calculation
    }

    /// The value CalcFml's evaluator returned, or the fault that stopped it.
    pub fn outcome(&self) -> Result<&'a CalcValue, &'a EvalFault> {
        self.report.outcome()
    }

    /// The report as CalcFml's evaluator made it.
    pub fn report(&self) -> &EvaluationReport<'a> {
        &self.report
    }
}

/// The observer that records nothing and never stops a recalculation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unobserved;

impl ReadObserver for Unobserved {
    fn is_silent(&self) -> bool {
        true
    }

    fn observe(&mut self, _: CellKey, _: GridArea, _: u64, _: CellRun<'_>) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

/// The sheets of a snapshot by name, for CalcFml's binding. A name matches a sheet whose name has
/// the same UTF-16 code units, or, when both decode, the same characters once each is mapped to
/// its Unicode uppercase. Excel compares sheet names without case; which characters its
/// comparison folds is not measured: bead dc-m3u measures Excel's sheet-name rules, case-blind
/// matching included.
pub(crate) struct SnapshotCatalog<'r> {
    root: &'r ModelRoot,
    trace: Option<&'r RefCell<Vec<calc_fml::reference::NameBindingProof>>>,
    /// Sheet names this catalogue does not hold for one formula, whatever the workbook holds: the
    /// formula's qualifiers that were unbound when it was entered (dc-s2nf4).
    unbound: &'r [String],
    /// The sheet names asked for that the catalogue did not hold, when recorded.
    missed: Option<&'r RefCell<Vec<String>>>,
    tables: Cell<CatalogTables>,
}
/// Which tables a catalogue gave.
#[derive(Clone, Copy, Default)]
pub(crate) struct CatalogTables {
    pub(crate) named: bool,
    /// The table around the formula.
    pub(crate) own: bool,
}
impl<'r> SnapshotCatalog<'r> {
    pub(crate) fn new(root: &'r ModelRoot) -> Self {
        Self { root, trace: None, unbound: &[], missed: None, tables: Cell::default() }
    }
    pub(crate) fn tables_used(&self) -> CatalogTables {
        self.tables.get()
    }
    pub(crate) fn traced(
        root: &'r ModelRoot,
        trace: &'r RefCell<Vec<calc_fml::reference::NameBindingProof>>,
    ) -> Self {
        Self {
            root,
            trace: Some(trace),
            unbound: &[],
            missed: None,
            tables: Cell::default(),
        }
    }
    /// This catalogue as `formula` sees the workbook: without the sheets its qualifiers named
    /// before the workbook held them (dc-s2nf4).
    pub(crate) fn for_formula(mut self, formula: &'r FormulaText) -> Self {
        self.unbound = formula.unbound_sheets();
        self
    }
    fn name_proof(
        &self,
        name: &str,
        scope: FmlNameScope,
        parent: Option<calc_value::NameId>,
    ) -> calc_fml::reference::NameBindingProof {
        use calc_fml::reference::{BoundName, NameBindingProof, NameProbe};
        let table = self.root.definitions().name_table();
        let sheet = match scope {
            FmlNameScope::Formula(sheet) | FmlNameScope::Sheet(sheet) => sheet,
        };
        let local = calc_value::NameKey::new(NameScope::Sheet(sheet), name);
        let found = table.lookup_key(&local);
        let mut probes = vec![NameProbe {
            key: local,
            found: found.map(|node| node.id()),
        }];
        let resolved = if let Some(node) = found {
            Some(node)
        } else {
            let global = calc_value::NameKey::new(NameScope::Workbook, name);
            let node = table.lookup_key(&global);
            probes.push(NameProbe {
                key: global,
                found: node.map(|node| node.id()),
            });
            // A name qualified by a sheet that holds no such name is the workbook's (Excel
            // 16.0.20625, dc-1nbp.23: `=Sheet1!Box.Input` reads the workbook's Box.Input from
            // either sheet when only Sheet2 holds its own).
            node
        }
        .map(|node| BoundName {
            id: node.id(),
            version: node.binding_version(),
            scope: node.definition().scope,
        });
        let proof = NameBindingProof {
            resolved,
            probes,
            parent,
        };
        if let Some(trace) = self.trace {
            let mut trace = trace.borrow_mut();
            // defined_name also records lookups for callers which do not request a proof.
            // Prefer the parent-qualified witness when the binder supplies one for that query.
            let same_query = |held: &calc_fml::reference::NameBindingProof| {
                held.resolved == proof.resolved && held.probes == proof.probes
            };
            if !trace.iter().any(|held| {
                same_query(held) && (proof.parent.is_none() || held.parent == proof.parent)
            }) {
                if proof.parent.is_some() {
                    trace.retain(|held| held.parent.is_some() || !same_query(held));
                }
                trace.push(proof.clone());
            }
        }
        proof
    }
}

/// The sheet names `formula`, entered in the cell `at`, spells in its qualifiers that `root` does
/// not hold (dc-s2nf4): Excel reads such a qualifier as a reference to another workbook, which a
/// sheet of that name added later does not bind. Empty when the text names no sheet or does not
/// compile.
pub fn unbound_sheet_names(root: &ModelRoot, at: CellKey, formula: &FormulaText) -> Vec<String> {
    let text = formula.text().to_string_lossy();
    if !text.contains('!') {
        return Vec::new();
    }
    let missed = RefCell::new(Vec::new());
    let catalog = SnapshotCatalog {
        missed: Some(&missed),
        ..SnapshotCatalog::new(root).for_formula(formula)
    };
    let mut plans = calc_fml::PlanCache::default();
    let _ = calc_fml::compile_loaded_with(
        &calc_fml::parse_formula(&text),
        calc_fml::reference::ReferenceNotation::A1,
        calc_fml::reference::FormulaAnchor::new(at),
        &catalog,
        &mut plans,
        formula.form(),
    );
    let mut names = missed.into_inner();
    names.dedup();
    names
}

/// Resolve reference text with the catalogue and binder that INDIRECT uses.
/// This reads no values and performs no evaluation; computed names retain the binder's refusal.
pub fn resolve_reference_text(
    inputs: &ModelRoot,
    at: CellKey,
    text: &str,
) -> calc_fml::reference::TextReference {
    calc_fml::reference::bind_text(
        &text.encode_utf16().collect::<Vec<_>>(),
        calc_fml::reference::ReferenceNotation::A1,
        calc_fml::reference::FormulaAnchor::new(at),
        &SnapshotCatalog::new(inputs),
    )
}

impl ReferenceCatalog for SnapshotCatalog<'_> {
    /// The text, anchor and form the cell itself is bound with (recalc's `bind`).
    fn cell_formula(&self, cell: CellKey) -> Option<calc_fml::reference::CellFormula<'_>> {
        let Some(CellInput::Formula(formula)) = self.root.cell(cell) else {
            return None;
        };
        let (text, anchor) = match formula.block() {
            Some(block) if formula.member_at() == Some(cell) => {
                (block.source().source(), block.source().anchor())
            }
            _ => (formula.text(), cell),
        };
        Some(calc_fml::reference::CellFormula {
            text: String::from_utf16(text.utf16_code_units()).ok()?,
            anchor: calc_fml::reference::FormulaAnchor::new(anchor),
            form: match self.root.definitions().array(cell) {
                Some(_) => calc_fml::FormulaForm::Dynamic,
                None => formula.form(),
            },
            catalog: Box::new(SnapshotCatalog::new(self.root).for_formula(formula)),
        })
    }

    fn external_function_target(&self, book: &ExternalBookRef) -> Option<String> {
        let definitions = self.root.definitions();
        let target = |held: &calc_doc_model::ExternalBook| {
            held.absolute_target
                .as_ref()
                .or(held.target.as_ref())
                .cloned()
        };
        match book {
            ExternalBookRef::Number(number) => target(definitions.external_book(*number)?),
            ExternalBookRef::File(name) => {
                let file_only = !name.contains(['/', '\\', ':']);
                let mut matches =
                    definitions
                        .external_books()
                        .map(|(_, held)| held)
                        .filter(|held| {
                            held.target.as_deref() == Some(name)
                                || held.absolute_target.as_deref() == Some(name)
                                || (file_only
                                    && held.file_name.as_ref().is_some_and(|file| {
                                        calc_value::workbook_names_equal(file, name)
                                    }))
                        });
                let first = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                target(first)
            }
        }
    }

    fn workbook_name(&self) -> Option<&str> {
        self.root.definitions().workbook_name()
    }

    fn sheet_named(&self, name: &str) -> Option<SheetId> {
        let same = |held: &str| {
            held.chars()
                .flat_map(char::to_uppercase)
                .eq(name.chars().flat_map(char::to_uppercase))
        };
        if self.unbound.iter().any(|held| same(held)) {
            return None;
        }
        let wanted: Vec<u16> = name.encode_utf16().collect();
        let found = self
            .root
            .sheets()
            .iter()
            .find(|sheet| {
                let units = sheet.name().text().utf16_code_units();
                units == wanted.as_slice() || String::from_utf16(units).is_ok_and(|held| same(&held))
            })
            .map(|sheet| sheet.id());
        if found.is_none()
            && let Some(missed) = self.missed
        {
            missed.borrow_mut().push(name.to_owned());
        }
        found
    }

    /// The snapshot's defined name `name`, matched as Excel matches names (dc-cpr), from `scope`:
    /// the sheet's own name first (the formula's sheet, or the sheet a qualified name names), then
    /// the workbook's. A name the snapshot does not hold is unknown (#NAME?). A macro or VBA name
    /// is not modelled.
    fn defined_name(&self, name: &str, scope: FmlNameScope) -> NameDefinition {
        let proof = self.name_proof(name, scope, None);
        let Some(bound) = proof.resolved else {
            return NameDefinition::Unknown;
        };
        let defined = self
            .root
            .definitions()
            .name_table()
            .get(bound.id)
            .expect("resolved name is in the pinned table")
            .definition();
        if defined.function || defined.vb_procedure || defined.xlm {
            NameDefinition::NotModelled
        } else {
            NameDefinition::Formula(defined.formula.clone())
        }
    }

    fn name_binding(
        &self,
        name: &str,
        scope: FmlNameScope,
        parent: Option<calc_value::NameId>,
    ) -> Option<calc_fml::reference::NameBindingProof> {
        Some(self.name_proof(name, scope, parent))
    }

    /// The snapshot's table whose display name is `name`, matched as Excel matches names (L3,
    /// dc-cpr).
    fn table(&self, name: &str) -> TableLookup {
        let found = self.root.definitions().tables().iter().find(|table| {
            table.display_name == name
                || calc_value::workbook_names_equal(&table.display_name, name)
        });
        match found {
            Some(table) => {
                self.tables.set(CatalogTables { named: true, ..self.tables.get() });
                TableLookup::Found(table_info(table))
            }
            None => TableLookup::Unknown,
        }
    }

    /// The snapshot's table whose area holds `cell` (L3).
    fn table_containing(&self, cell: CellKey) -> TableLookup {
        self.tables.set(CatalogTables { own: true, ..self.tables.get() });
        match self
            .root
            .definitions()
            .tables()
            .iter()
            .find(|table| table.area.contains(cell))
        {
            Some(table) => TableLookup::Found(table_info(table)),
            None => TableLookup::Unknown,
        }
    }

    /// The sheets from `first` to `last` in the snapshot's sheet order, both included (L3).
    fn sheet_span(&self, first: SheetId, last: SheetId) -> Option<Vec<SheetId>> {
        let sheets = self.root.sheets();
        let at = |id: SheetId| sheets.iter().position(|sheet| sheet.id() == id);
        let (a, b) = (at(first)?, at(last)?);
        let (from, to) = (a.min(b), a.max(b));
        Some(sheets[from..=to].iter().map(|sheet| sheet.id()).collect())
    }

    /// A call of a name no function or defined name holds is #NAME? unless the workbook is
    /// macro-enabled, whose VBA project may define the function.
    fn unknown_calls_are_names(&self) -> bool {
        !self.root.definitions().macro_enabled()
    }

    /// The name the link lists for the book (dc-9cyc): the sheet's own name of that spelling when
    /// the qualifier names a sheet, else the workbook-level one; names match without regard to case.
    fn external_name(
        &self,
        book: &ExternalBookRef,
        sheet: Option<&str>,
        name: &str,
    ) -> Option<String> {
        let definitions = self.root.definitions();
        let number = match book {
            ExternalBookRef::Number(number) => *number,
            ExternalBookRef::File(file) => definitions.external_book_named(file)?,
        };
        let book = definitions.external_book(number)?;
        let upper = |text: &str| {
            text.chars()
                .flat_map(char::to_uppercase)
                .collect::<String>()
        };
        let wanted = upper(name);
        let index = sheet.and_then(|sheet| {
            let sheet = upper(sheet);
            book.sheets
                .iter()
                .position(|held| upper(&held.name) == sheet)
        });
        let find = |local: Option<usize>| {
            book.defined_names
                .iter()
                .find(|held| held.sheet == local && upper(&held.name) == wanted)
        };
        index
            .and_then(|index| find(Some(index)))
            .or_else(|| find(None))?
            .refers_to
            .clone()
    }

    /// The sheet of another workbook the snapshot's link to it caches (dc-ylr): the ID the load
    /// issued it. The book is the link `[N]` numbers or, named by file name, the first link whose
    /// target has that name; the sheet name is matched without regard to case, as a sheet name of
    /// the workbook is.
    fn external_sheet(&self, book: &ExternalBookRef, sheet: &str) -> Option<SheetId> {
        let definitions = self.root.definitions();
        let number = match book {
            ExternalBookRef::Number(number) => *number,
            ExternalBookRef::File(name) => definitions.external_book_named(name)?,
        };
        let book = definitions.external_book(number)?;
        let wanted: Vec<char> = sheet.chars().flat_map(char::to_uppercase).collect();
        book.sheets
            .iter()
            .find(|held| {
                held.name
                    .chars()
                    .flat_map(char::to_uppercase)
                    .eq(wanted.iter().copied())
            })?
            .id
    }
}

/// A document table as CalcFml's binding reads it.
/// Whether formulas bind to the tables `a` as they bind to `b`: the facts binding reads
/// ([`table_info`]) are the same, whatever the style, filter or labels.
/// Whether formulas read the same of the tables `a` and `b`: their names, places and columns.
pub fn same_table_bindings(a: &[calc_doc_model::Table], b: &[calc_doc_model::Table]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| table_info(a) == table_info(b))
}

fn table_info(table: &calc_doc_model::Table) -> TableInfo {
    TableInfo {
        name: table.display_name.clone(),
        sheet: table.sheet,
        area: table.area,
        header_rows: table.header_rows,
        totals_rows: table.totals_rows,
        columns: table.columns.clone(),
    }
}

/// An admission-time cache pin, including the ownership and values of calculated arrays.
/// Imported images join it only when every child cache and the owning anchor are present.
#[derive(Clone, Debug)]
pub(crate) struct BoundarySnapshot {
    view: crate::contract::ReadViewId,
    /// The values held, unless [`Self::asked`] has them.
    entries: BTreeMap<CellKey, BoundaryValue>,
    asked: Option<AskedValues>,
    spills: SpillIndex,
    empty: CalcValue,
    refused: BTreeSet<CellKey>,
    provisional: BTreeSet<CellKey>,
    external_entries: BTreeSet<CellKey>,
}
#[derive(Clone, Debug, PartialEq)]
struct BoundaryValue {
    node: NodeId,
    value: CalcValue,
    dirty: bool,
    imported: bool,
    external: bool,
    source: Option<std::sync::Arc<calc_doc_model::SourcePart>>,
    extent: Option<GridArea>,
}
/// The values a command or a diagnostic can read outside its scope, each taken when it is first asked
/// for. Taking all of them at the start made each formula that is entered under manual calculation, a
/// command of its own, cost what the whole workbook does (dc-f4ueu.10). No value outside the scope
/// changes while it runs; a debug build takes them all at the start too and compares.
#[derive(Clone, Debug)]
struct AskedValues {
    scope: crate::CalcScope,
    /// The formulas inside the scope that are refused and lend the shape of their last value.
    refused: BTreeSet<NodeId>,
    /// By the slots of the formulas, [`ASKED_PAGE`] to a page.
    pages: Box<[std::sync::OnceLock<Box<[std::sync::OnceLock<Option<BoundaryValue>>]>>]>,
    #[cfg(debug_assertions)]
    all: BTreeMap<CellKey, BoundaryValue>,
}

const ASKED_PAGE: usize = 64;

impl AskedValues {
    fn new(state: &EngineState, scope: crate::CalcScope, refused: BTreeSet<NodeId>) -> Self {
        let pages = state.nodes.len().div_ceil(ASKED_PAGE);
        AskedValues {
            scope,
            refused,
            pages: std::iter::repeat_with(Default::default).take(pages).collect(),
            #[cfg(debug_assertions)]
            all: BTreeMap::new(),
        }
    }

    fn get(&self, state: &EngineState, inputs: &ModelRoot, node: NodeId, at: CellKey) -> Option<&BoundaryValue> {
        let slot = node.slot() as usize;
        let page = self.pages.get(slot / ASKED_PAGE)?;
        let page = page.get_or_init(|| std::iter::repeat_with(Default::default).take(ASKED_PAGE).collect());
        let value = page[slot % ASKED_PAGE].get_or_init(|| {
            (self.lends(state, inputs, node, at)).then(|| BoundaryValue::published(state, inputs, node, at)).flatten()
        });
        #[cfg(debug_assertions)]
        debug_assert_eq!(value.as_ref(), self.all.get(&at), "the value {at:?} held when the command began");
        value.as_ref()
    }

    /// Whether the result of `node`, at `at`, can be read as one the command does not calculate.
    fn lends(&self, state: &EngineState, inputs: &ModelRoot, node: NodeId, at: CellKey) -> bool {
        let selected = self.scope.contains(at);
        if selected && !self.refused.contains(&node)
            // A data table's cell has a node and no formula of its own; a formula outside reads what it shows.
            || !matches!(inputs.cell(at), Some(CellInput::Formula(_)))
                && (selected || inputs.definitions().data_table_containing(at).is_none())
        {
            return false;
        }
        // Selected cyclic targets may lend only an actual scalar cache's
        // shape, never its value. Fixed/held array images stay unmeasured.
        !selected
            || inputs.definitions().array(at).is_none()
                && state.spills.get(at).is_none()
                && state.cached_arrays.get(at).is_none()
    }
}

impl BoundaryValue {
    /// What the last result of `node`, at `at`, lends a reader that may not calculate it.
    fn published(state: &EngineState, inputs: &ModelRoot, node: NodeId, at: CellKey) -> Option<Self> {
        let result = state.permitted_cache(at)?;
        let (value, imported, external) = match result {
            FormulaResult::Calculated { value, calculation } => (
                value.clone(),
                result
                    .stamp()
                    .is_some_and(|stamp| stamp.reads.uses_imported_cache),
                calculation.reads_external_links(),
            ),
            FormulaResult::FileCached(cache)
                if inputs.definitions().array(at).is_none()
                    || state.cached_arrays.get(at).is_some() =>
            {
                (cache.value().to_value(), true, false)
            }
            FormulaResult::FileCached(_) | FormulaResult::NotModeled { .. } => return None,
        };
        let requirement = state.contract.requirement(node);
        Some(BoundaryValue {
            source: match result {
                FormulaResult::FileCached(cache) => Some(cache.source().clone()),
                _ => None,
            },
            node,
            extent: held_array(state, at).map(Spill::area),
            value,
            imported,
            external,
            dirty: state.range_redemand.contains(&node)
                || state.pending.contains(&node)
                || requirement.required != requirement.satisfied,
        })
    }
}

/// The array whose anchor is `at`, calculated or as the file stored it.
fn held_array(state: &EngineState, at: CellKey) -> Option<&Spill> {
    state.spills.get(at).or_else(|| state.cached_arrays.get(at))
}

impl BoundarySnapshot {
    pub(crate) fn view(&self) -> crate::contract::ReadViewId {
        self.view
    }
    /// What `scope`'s command, which refuses `refused` of its own formulas, can read of formulas it
    /// does not calculate.
    pub(crate) fn capture(
        state: &EngineState,
        inputs: &ModelRoot,
        scope: &crate::CalcScope,
        refused: &BTreeSet<NodeId>,
    ) -> Self {
        let mut snapshot = Self {
            view: state.result_view(),
            entries: BTreeMap::new(),
            asked: None,
            spills: SpillIndex::default(),
            empty: CalcValue::empty(),
            refused: BTreeSet::new(),
            provisional: BTreeSet::new(),
            external_entries: BTreeSet::new(),
        };
        // A workbook command has no out-of-scope cache.
        if matches!(scope, crate::CalcScope::Workbook) {
            return snapshot;
        }
        #[allow(unused_mut)]
        let mut asked = AskedValues::new(state, scope.clone(), refused.clone());
        for spill in state.spills.iter().chain(state.cached_arrays.iter()) {
            let at = spill.anchor();
            if let Some(node) = state.node_at(at)
                && asked.lends(state, inputs, node, at)
                && BoundaryValue::published(state, inputs, node, at).is_some()
                && let Some(held) = held_array(state, at)
            {
                snapshot.spills.insert(held.clone());
            }
        }
        #[cfg(debug_assertions)]
        {
            asked.all = (state.nodes())
                .filter(|node| asked.lends(state, inputs, node.id(), node.anchor()))
                .filter_map(|node| {
                    let at = node.anchor();
                    Some((at, BoundaryValue::published(state, inputs, node.id(), at)?))
                })
                .collect();
        }
        snapshot.asked = Some(asked);
        snapshot
    }

    /// The last results of all formulas, taken now: what a callback keeps while the calculation goes on.
    fn capture_all(state: &EngineState, inputs: &ModelRoot) -> Self {
        let mut snapshot = Self::capture(state, inputs, &crate::CalcScope::Range(Vec::new()), &BTreeSet::new());
        if let Some(asked) = snapshot.asked.take() {
            for node in state.nodes() {
                if asked.lends(state, inputs, node.id(), node.anchor()) {
                    snapshot.add_published(state, inputs, node.id(), node.anchor());
                }
            }
        }
        snapshot
    }

    fn add_published(
        &mut self,
        state: &EngineState,
        inputs: &ModelRoot,
        node: NodeId,
        at: CellKey,
    ) {
        let Some(value) = BoundaryValue::published(state, inputs, node, at) else {
            return;
        };
        if let Some(spill) = held_array(state, at) {
            self.spills.insert(spill.clone());
        }
        self.entries.insert(at, value);
    }

    /// The value held for the formula at `at`.
    fn held(&self, state: &EngineState, inputs: &ModelRoot, at: CellKey) -> Option<&BoundaryValue> {
        match &self.asked {
            Some(asked) => asked.get(state, inputs, state.node_at(at)?, at),
            None => self.entries.get(&at),
        }
    }

    fn add_staged(
        &mut self,
        inputs: &ModelRoot,
        spills: &SpillIndex,
        node: NodeId,
        at: CellKey,
        result: &FormulaResult,
    ) {
        self.spills.remove(at);
        match result {
            FormulaResult::Calculated { value, calculation }
                if matches!(inputs.cell(at), Some(CellInput::Formula(_))) =>
            {
                let spill = spills.get(at);
                if let Some(spill) = spill {
                    self.spills.insert(spill.clone());
                }
                self.entries.insert(
                    at,
                    BoundaryValue {
                        node,
                        value: value.clone(),
                        dirty: false,
                        imported: result
                            .stamp()
                            .is_some_and(|stamp| stamp.reads.uses_imported_cache),
                        external: calculation.reads_external_links(),
                        source: None,
                        extent: spill.map(Spill::area),
                    },
                );
            }
            FormulaResult::NotModeled { .. } => {
                self.entries.remove(&at);
                self.refused.insert(at);
            }
            FormulaResult::FileCached(_) => {}
            FormulaResult::Calculated { .. } => {
                self.entries.remove(&at);
                self.refused.insert(at);
            }
        }
    }

    pub(crate) fn span(
        &self,
        state: &EngineState,
        inputs: &ModelRoot,
        region: GridArea,
    ) -> Option<crate::contract::BoundaryReadSpan> {
        if self.asked.is_none() {
            return self.taken_span(region);
        }
        let nodes = state.nodes_anchored_in(region).into_iter();
        let anchors = nodes.filter_map(|node| Some(state.node(node)?.anchor()));
        self.span_of(region, anchors, |at| self.held(state, inputs, at))
    }

    /// [`Self::span`] of a snapshot that took all values at its start.
    fn taken_span(&self, region: GridArea) -> Option<crate::contract::BoundaryReadSpan> {
        let entries = self.entries.range(region.first()..=region.last());
        let anchors = entries.map(|(at, _)| *at).filter(|at| region.contains(*at));
        self.span_of(region, anchors, |at| self.entries.get(&at))
    }

    fn span_of<'s>(
        &'s self,
        region: GridArea,
        anchors: impl Iterator<Item = CellKey>,
        held: impl Fn(CellKey) -> Option<&'s BoundaryValue>,
    ) -> Option<crate::contract::BoundaryReadSpan> {
        let mut span = crate::contract::BoundaryReadSpan {
            region,
            view: self.view,
            values: 0,
            dirty: 0,
            imported: 0,
            imported_sources: Vec::new(),
        };
        let spilled = self.spills.meeting(region).into_iter().map(Spill::anchor);
        for at in anchors.chain(spilled).collect::<BTreeSet<_>>() {
            let Some(value) = held(at) else {
                continue;
            };
            let cells = value
                .extent
                .and_then(|area| area.intersection(region))
                .map_or_else(|| u64::from(region.contains(at)), |area| area.cell_count());
            if cells != 0 {
                if let Some(source) = &value.source {
                    if !span.imported_sources.contains(source) {
                        span.imported_sources.push(source.clone());
                    }
                }
                span.values += cells;
                span.dirty += cells * u64::from(value.dirty);
                span.imported += cells * u64::from(value.imported);
            }
        }
        (span.values != 0).then_some(span)
    }
}

/// What one recalculation knows of the workbook's formula results while it runs: the results and
/// spills it has staged, the nodes it calculates and those it has evaluated, over the published
/// generation.
#[derive(Clone, Copy)]
pub(crate) struct RecalcView<'a> {
    pub(crate) linked_workbooks: &'a std::sync::Arc<crate::linked::LinkedWorkbooks>,
    pub(crate) cached_observation: bool,
    /// A detached observation can offer held values from `boundary_caches` at any cell.
    pub(crate) displayed_values: bool,
    pub(crate) caller: Option<NodeId>,
    pub(crate) scope: Option<&'a crate::contract::CalcScope>,
    pub(crate) range_refused: Option<&'a BTreeSet<NodeId>>,
    pub(crate) boundary: Option<&'a Cell<Option<calc_fml::ReadDenial>>>,
    pub(crate) boundary_caches: Option<&'a BoundarySnapshot>,
    pub(crate) boundary_used: Option<&'a Cell<bool>>,
    pub(crate) workbook_facts: Option<&'a std::sync::Arc<dyn calc_fml::WorkbookFacts>>,
    pub(crate) inputs: &'a ModelRoot,
    pub(crate) state: &'a EngineState,
    /// Which nodes this recalculation calculates and has evaluated, and what it staged.
    pub(crate) progress: &'a Progress,
    /// The spills of the anchors this recalculation evaluated whose results fill cells.
    pub(crate) spills: &'a SpillIndex,
    /// With iteration on, the formulas of the sweep (L3, dc-m3u): the caller reads one after it in
    /// cell order, or itself, as the sweep began, and never waits for it.
    pub(crate) iterates: Option<&'a crate::recalc::Sweep>,
    /// With iteration on, the formulas that may be on a circle, while the recalculation finds out which are.
    pub(crate) sought: Option<&'a BTreeSet<NodeId>>,
    /// With iteration off, the formulas a circular reference left uncalculated, and the flag a
    /// read of one sets (dc-10y): such a formula's staged value is what its cell holds, not a
    /// value this recalculation calculated, so a read of it gives no value and marks the reading
    /// formula as reading a circular reference.
    pub(crate) kept: Option<(&'a BTreeSet<NodeId>, &'a Cell<bool>)>,
    /// What the cells of the caller's own old array formula read as while it is worked out cell by cell.
    pub(crate) own_cells: Option<&'a Spill>,
}

/// Where each node stands in one recalculation, by its ID's slot, which no node of the state
/// shares while the recalculation runs: not calculated by it, calculated and not yet evaluated,
/// or evaluated, with its staged result. A node evaluated in one wave and scheduled again in the
/// next keeps its staged result until it is evaluated again.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    status: crate::slots::Slots<u8>,
    staged: crate::slots::Slots<(NodeId, FormulaResult)>,
    scheduled: usize,
    footprints: crate::spill::Footprints,
    /// The versions of areas already walked, which every change below keeps true.
    pub(crate) spans: crate::span_memo::SpanMemo,
    /// Under what every step so far ran, while no staged result has been replaced, taken back or
    /// scheduled again and none fills cells beside its own ([`Progress::settled`]).
    settled: Settled,
    /// The staged results that read more than cells, or read one before it was calculated: while
    /// [`Self::settled`], only their proofs are looked at again.
    unproved: Vec<NodeId>,
    observations: Mutex<ObservationSnapshots>,
    /// The lines its exact lookups have searched.
    pub(crate) lines: crate::lines::Lines,
    /// What happened to each node since [`Progress::keep_journal`], for the segment index.
    journal: Option<Vec<(NodeId, Standing)>>,
}

/// Whether what the staged results read still stands as they read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Settled {
    /// No step has run and nothing is staged yet.
    #[default]
    Unread,
    Under(crate::span_memo::SpanView),
    /// Something happened after which each read is looked at again.
    No,
}

/// One change the journal of a [`Progress`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    /// The node is to be calculated (again), or is excluded.
    Open,
    /// The node's result was staged.
    Staged,
}

const SCHEDULED: u8 = 1;
const EVALUATED: u8 = 2;

impl Progress {
    pub(crate) fn new(slots: usize) -> Self {
        Self::with_capacity(slots, 0)
    }
    pub(crate) fn with_capacity(slots: usize, expected: usize) -> Self {
        Progress {
            status: crate::slots::Slots::new(slots, expected),
            staged: crate::slots::Slots::new(slots, expected),
            scheduled: 0,
            footprints: crate::spill::Footprints::default(),
            spans: crate::span_memo::SpanMemo::default(),
            settled: Settled::Unread,
            unproved: Vec::new(),
            observations: Mutex::default(),
            lines: Default::default(),
            journal: None,
        }
    }
    pub(crate) fn keep_journal(&mut self) {
        self.journal.get_or_insert_default();
    }
    /// The changes since [`Progress::keep_journal`], oldest first; `None` before it.
    pub(crate) fn journal(&self) -> Option<&[(NodeId, Standing)]> {
        self.journal.as_deref()
    }
    fn note(&mut self, node: NodeId, standing: Standing) {
        if let Some(journal) = &mut self.journal {
            journal.push((node, standing));
        }
    }
    pub(crate) fn reserve_slots(&mut self, slots: usize) {
        self.staged.reserve_dense(slots);
    }
    /// A value an evaluation read may be another from now on: a spill's area changed.
    pub(crate) fn forget_lines(&mut self) {
        self.lines.forget();
    }
    pub(crate) fn schedule(&mut self, node: NodeId) {
        self.lines.forget();
        if !self.is_scheduled(node) {
            self.scheduled += 1;
        }
        if self.status(node) != SCHEDULED {
            self.spans.clear();
            self.unsettle();
        }
        self.status.insert(node.slot(), SCHEDULED);
        self.note(node, Standing::Open);
    }
    pub(crate) fn is_scheduled(&self, node: NodeId) -> bool {
        self.status(node) != 0
    }
    fn status(&self, node: NodeId) -> u8 {
        self.status.get(node.slot()).copied().unwrap_or(0)
    }
    pub(crate) fn is_evaluated(&self, node: NodeId) -> bool {
        self.status(node) == EVALUATED
    }
    /// The area each formula's staged result fills, where it fills more than its own cell.
    pub(crate) fn footprints(&self) -> &crate::spill::Footprints {
        &self.footprints
    }

    /// Records what the result about to be staged for `node` fills.
    pub(crate) fn set_footprint(&mut self, node: NodeId, filled: Option<GridArea>) {
        if self.footprints.remove(node).is_some() {
            self.spans.clear();
            self.unsettle();
        }
        if let Some(area) = filled {
            self.settled = Settled::No;
            self.spans.drop_meeting(area);
            self.footprints.insert(node, area);
        }
    }

    /// Whether each area a staged result read without waiting still has the versions it read. By the
    /// rules that keep an area walked once ([`crate::span_memo`]) a scheduled formula's first result
    /// touches no such area, so nothing did as long as nothing else happened; `view` tells that the
    /// state and the requirements are those every step ran under.
    pub(crate) fn settled(&self, view: crate::span_memo::SpanView) -> bool {
        self.settled == Settled::Under(view)
    }
    /// The staged results whose proofs may have failed since they were staged, in slot order: all of
    /// them unless [`Self::settled`] under `view`.
    pub(crate) fn unproved(&self, view: crate::span_memo::SpanView) -> Vec<NodeId> {
        if !self.settled(view) {
            return self.staged_results().map(|(node, _)| node).collect();
        }
        let mut nodes = self.unproved.clone();
        nodes.sort_unstable_by_key(|node| node.slot());
        nodes
    }
    /// Each step says under what it reads: the state may change between two.
    pub(crate) fn settle_under(&mut self, view: crate::span_memo::SpanView) {
        self.settled = match self.settled {
            Settled::Unread => Settled::Under(view),
            Settled::Under(held) if held == view => self.settled,
            _ => Settled::No,
        };
    }
    /// A formula is scheduled or taken out, which nothing could have read before the first step.
    fn unsettle(&mut self) {
        if self.settled != Settled::Unread {
            self.settled = Settled::No;
        }
    }

    pub(crate) fn stage(&mut self, node: NodeId, result: FormulaResult) {
        // The first result of a scheduled node replaces none: until now no read of it had a value.
        if self.status(node) != SCHEDULED {
            self.lines.forget();
        }
        // A waiting formula's first result changes no area held: none holds a waiting formula.
        if self.status(node) != SCHEDULED {
            self.spans.clear();
            self.settled = Settled::No;
        }
        // A result staged before the first step was read under something else.
        if self.settled == Settled::Unread {
            self.settled = Settled::No;
        }
        if result.stamp().is_some_and(|stamp| !stamp.reads.stands_while_settled()) {
            self.unproved.push(node);
        }
        self.staged.insert(node.slot(), (node, result));
        self.status.insert(node.slot(), EVALUATED);
        self.note(node, Standing::Staged);
        self.observation_changes([node]);
    }
    /// Exclusion retains the published seed and its unmet requirement; it stages nothing.
    pub(crate) fn exclude(&mut self, node: NodeId) {
        self.lines.forget();
        if self.is_scheduled(node) {
            self.scheduled -= 1;
        }
        self.spans.clear();
        self.unsettle();
        self.status.remove(node.slot());
        self.staged.remove(node.slot());
        self.footprints.remove(node);
        self.note(node, Standing::Open);
    }
    pub(crate) fn observation_changes(&mut self, nodes: impl IntoIterator<Item = NodeId>) {
        let observations = self.observations.get_mut().unwrap();
        if observations.snapshot.is_some() {
            observations.changed.extend(nodes);
        }
    }

    pub(crate) fn advance_observation_view(
        &mut self,
        before: ObservationVersion,
        after: ObservationVersion,
    ) {
        let observations = self.observations.get_mut().unwrap();
        if observations.view == Some(before) {
            observations.view = Some(after);
        }
    }

    pub(crate) fn staged(&self, node: NodeId) -> Option<&FormulaResult> {
        self.staged
            .get(node.slot())
            .filter(|(held, _)| *held == node)
            .map(|(_, result)| result)
    }

    /// How many nodes are scheduled.
    pub(crate) fn scheduled(&self) -> usize {
        self.scheduled
    }

    pub(crate) fn staged_results(&self) -> impl Iterator<Item = (NodeId, &FormulaResult)> {
        self.staged.iter().map(|(node, result)| (*node, result))
    }

    /// Every staged result, with its node, in slot order.
    pub(crate) fn into_staged(self) -> impl Iterator<Item = (NodeId, FormulaResult)> {
        self.staged.into_values()
    }
}

/// Where a formula node's result stands for a recalculation in progress.
pub(crate) enum NodeStanding<'a> {
    /// The recalculation calculates the node and has not evaluated it yet.
    Pending,
    /// The recalculation evaluated the node: its staged result.
    Staged(&'a FormulaResult),
    /// The recalculation does not calculate the node: its published result, if any.
    Published(Option<&'a FormulaResult>),
}

impl<'a> RecalcView<'a> {
    pub(crate) fn standing(&self, node: NodeId) -> NodeStanding<'a> {
        match self.state.node(node) {
            Some(record) => self.standing_at(node, record.anchor()),
            None => self.standing_at_unknown(node),
        }
    }

    /// [`RecalcView::standing`] of `node`, whose anchor is `at` (dc-dxm: a read of a formula cell
    /// knows the cell already).
    pub(crate) fn standing_at(&self, node: NodeId, at: CellKey) -> NodeStanding<'a> {
        // The node's status read once (dc-dxm), then its staged result only when it has one.
        match self.progress.status(node) {
            0 => NodeStanding::Published(self.state.result_of(node, at)),
            EVALUATED => match self.progress.staged(node) {
                Some(result) => NodeStanding::Staged(result),
                None => NodeStanding::Pending,
            },
            _ => NodeStanding::Pending,
        }
    }

    /// The number the cell `at` holds, written there or calculated by the formula given with it, when it is there to be read and
    /// reading it does nothing else; `None` for any other cell, which [`WorkbookReader`] reads. Not
    /// asked in an iterating sweep, for refused ranges or beside a pivot table.
    pub(crate) fn plain_number(&self, at: CellKey) -> Option<(f64, Option<(NodeId, &'a FormulaResult)>)> {
        let written = |input: &CellInput| match input {
            CellInput::Number(number) => Some(number.get()),
            _ => None,
        };
        self.plain(at, written, |value| value.as_number().filter(|_| value.is_plain()))
    }

    /// As [`Self::plain_number`], the plain value of a cell that is not blank.
    pub(crate) fn plain_value(&self, at: CellKey) -> Option<(CalcValue, Option<(NodeId, &'a FormulaResult)>)> {
        self.plain(at, literal_value, |value| (value.is_plain() && !value.is_empty()).then(|| value.clone()))
    }

    fn plain<T>(
        &self,
        at: CellKey,
        written: impl Fn(&CellInput) -> Option<T>,
        calculated: impl Fn(&CalcValue) -> Option<T>,
    ) -> Option<(T, Option<(NodeId, &'a FormulaResult)>)> {
        let Some(node) = self.state.node_at(at) else {
            return Some((written(self.inputs.cell(at)?)?, None));
        };
        if self.scope.is_some_and(|scope| !scope.contains(at)) {
            return None;
        }
        let result = match self.standing_at(node, at) {
            NodeStanding::Pending => return None,
            NodeStanding::Staged(_) if self.kept.is_some_and(|(kept, _)| kept.contains(&node)) => return None,
            NodeStanding::Staged(result) => result,
            NodeStanding::Published(result) => result?,
        };
        let (value, calculation) = result.calculated()?;
        if calculation.reads_external_links() {
            return None;
        }
        Some((calculated(value)?, Some((node, result))))
    }

    /// [`RecalcView::standing_at`] for a reader of the extent of `node`'s result. A formula of the
    /// iterating sweep that is still to be calculated in it holds the extent of the last sweep for a
    /// reader before it in cell order, as it holds its value ([`crate::recalc::Sweep::reads_start`]):
    /// a wait would close a circle that is in the sweep already, and never end (dc-v3ikr.52).
    pub(crate) fn shape_standing(&self, node: NodeId, at: CellKey) -> NodeStanding<'a> {
        let standing = self.standing_at(node, at);
        if matches!(standing, NodeStanding::Pending) && self.reads_last_sweep(node, at) {
            return match self.progress.staged(node) {
                Some(result) => NodeStanding::Staged(result),
                None => NodeStanding::Published(self.state.result_of(node, at)),
            };
        }
        standing
    }

    /// Whether the formula reading reads `node`, at `at`, as the iterating sweep began.
    fn reads_last_sweep(&self, node: NodeId, at: CellKey) -> bool {
        self.iterates.is_some_and(|sweep| {
            sweep.contains(node)
                && self.caller.is_some_and(|reader| {
                    sweep.reads_start(at, crate::recalc::live_anchor(self.state, reader))
                })
        })
    }

    /// The standing of a node that is not live: its staged result, or no published one.
    fn standing_at_unknown(&self, node: NodeId) -> NodeStanding<'a> {
        if self.progress.is_scheduled(node) {
            match self.progress.staged(node) {
                Some(result) if self.progress.is_evaluated(node) => NodeStanding::Staged(result),
                _ => NodeStanding::Pending,
            }
        } else {
            NodeStanding::Published(None)
        }
    }

    /// The spill whose filled cells hold `at` as the recalculation stands, with its anchor's node:
    /// a staged spill, or a published spill of an anchor the recalculation does not calculate.
    /// `Err` with the anchor's node and cell when the cell may lie in the spill of an anchor the
    /// recalculation calculates and has not evaluated yet. Both `Ok(None)` when no spill holds
    /// the cell.
    ///
    /// The spill of the formula reading ([`Self::caller`]) is none: a formula reads the cells its
    /// own spill occupies as blank, and its spill does not feed back (Excel P05, 16.0.20527
    /// through Touchstone sheet cases, 2026-11-16/17, cell-context family spill-placement: in A1
    /// `=SEQUENCE(3)+A3` spills 1|2|3 when entered and when calculated again with its spill in
    /// place, and `=ISBLANK(A2:A4)` stays TRUE).
    pub(crate) fn spill_at(&self, at: CellKey) -> Result<Option<&'a Spill>, (NodeId, CellKey)> {
        let own = |anchor: CellKey| {
            self.caller
                .is_some_and(|caller| self.state.node_at(anchor) == Some(caller))
        };
        // On a circle that is iterated it reads what it filled in the pass before (Excel 16.0.20729, engine cases
        // ms-dotorder-add and -two).
        if !self.cached_observation
            && let Some(sweep) = self.iterates
            && let Some(caller) = self.caller
            && sweep.contains(caller)
            && let Some(spill) = self.spills.covering(at).or_else(|| {
                // A formula entered now has filled nothing, and one evaluated in an earlier pass what it filled there.
                (!self.state.entered.contains(&caller) && self.progress.staged(caller).is_none())
                    .then(|| self.state.spills.covering(at).or_else(|| self.file_spill(at)))?
            })
            && own(spill.anchor())
        {
            return Ok(Some(spill));
        }
        // It waits for itself until it is known to be on that circle.
        if !self.cached_observation
            && let Some(caller) = self.caller
            && self.sought.is_some_and(|sought| sought.contains(&caller))
            && !self.state.entered.contains(&caller)
            && let Some(spill) = self.state.spills.covering(at)
            && own(spill.anchor())
        {
            return Err((caller, spill.anchor()));
        }
        match self.spill_at_any(at) {
            Ok(Some(spill)) if !self.cached_observation && own(spill.anchor()) => Ok(None),
            Err((node, _)) if !self.cached_observation && self.caller == Some(node) => Ok(None),
            other => other,
        }
    }

    fn spill_at_any(&self, at: CellKey) -> Result<Option<&'a Spill>, (NodeId, CellKey)> {
        if self.cached_observation {
            return Ok(self.boundary_caches.and_then(|pin| pin.spills.covering(at)));
        }
        if let Some(spill) = self.spills.covering(at) {
            return Ok(Some(spill));
        }
        if let Some(spill) = self.boundary_caches.and_then(|pin| pin.spills.covering(at)) {
            if let Some(used) = self.boundary_used {
                used.set(true);
            }
            return Ok(Some(spill));
        }
        if let Some(spill) = self.state.spills.covering(at) {
            let anchor = spill.anchor();
            if let Some(node) = self.state.node_at(anchor)
                && self
                    .range_refused
                    .is_some_and(|nodes| nodes.contains(&node))
            {
                if let Some(boundary) = self.boundary {
                    boundary.set(Some(iterative_range_denial()));
                }
                return Err((node, anchor));
            }
            if self.scope.is_some_and(|scope| !scope.contains(anchor)) {
                if let Some(spill) = self.boundary_caches.and_then(|pin| pin.spills.covering(at)) {
                    if let Some(used) = self.boundary_used {
                        used.set(true);
                    }
                    return Ok(Some(spill));
                }
                if let Some(boundary) = self.boundary {
                    boundary.set(Some(scope_denial()));
                }
                if let Some(node) = self.state.node_at(anchor) {
                    return Err((node, anchor));
                }
            }
            if let Some(node) = self.state.node_at(anchor) {
                match self.shape_standing(node, anchor) {
                    NodeStanding::Pending => return Err((node, anchor)),
                    NodeStanding::Staged(_) => {}
                    NodeStanding::Published(_) => return Ok(Some(spill)),
                }
            }
        }
        // An iterating circle starts from what the file stores, of the cells of a spill too.
        if let Some(spill) = self.file_spill(at)
            && let Some(node) = self.state.node_at(spill.anchor())
            && self.iterates.is_some_and(|sweep| sweep.contains(node))
        {
            return Ok(Some(spill));
        }
        Ok(None)
    }

    /// The array over the cell `at` as the opened file stores it, while its formula has not been calculated since.
    fn file_spill(&self, at: CellKey) -> Option<&'a Spill> {
        let spill = self.state.cached_arrays.covering(at)?;
        let node = self.state.node_at(spill.anchor())?;
        let stored = matches!(
            self.shape_standing(node, spill.anchor()),
            NodeStanding::Published(Some(FormulaResult::FileCached(_)))
        );
        stored.then_some(spill)
    }
}

/// Whether two areas share a cell.
pub(crate) fn areas_meet(a: GridArea, b: GridArea) -> bool {
    a.sheet() == b.sheet()
        && a.first().row() <= b.last().row()
        && b.first().row() <= a.last().row()
        && a.first().column() <= b.last().column()
        && b.first().column() <= a.last().column()
}

/// Why [`WorkbookReader::formula_lookup`] gives no value for a formula cell, where reading it has
/// an effect: the evaluation waits for the node, or (iteration off) it reads a formula a circular
/// reference left uncalculated.
#[derive(Clone, Copy)]
enum Unread {
    Waits(NodeId),
    Kept,
}

/// What the reader reports for a cell that holds no input.
enum Overlay<'a> {
    /// A value an array formula's result fills the cell with.
    Value(&'a CalcValue),
    /// A cell the reader cannot supply: an unloaded cell, a cell an array formula fills whose
    /// result is not calculated, or one a formula not yet evaluated may fill.
    Missing,
    /// A blank cell.
    Blank,
}

/// The engine's reader of the workbook's cells during one recalculation.
pub(crate) struct WorkbookReader<'a> {
    pub(crate) view: RecalcView<'a>,
    /// The first cell read that this recalculation has yet to calculate, with the node that
    /// calculates it: a formula cell, or a cell the spill of a formula not yet evaluated may fill.
    uncomputed: &'a Cell<Option<(CellKey, NodeId)>>,
    /// The storage a read of several cells gathers their values in (dc-dxm: handed from one
    /// evaluation to the next by [`WorkbookReader::with_batch`] and [`WorkbookReader::into_batch`]).
    batch: Vec<CalcValue>,
    /// A formula result read was calculated from values another workbook's link caches
    /// ([`Calculation::reads_external_links`], dc-ylr).
    external: Cell<bool>,
    denial: Cell<Option<calc_fml::ReadDenial>>,
    pub(crate) spill_anchor_read: Option<&'a Cell<bool>>,
    /// A read of several cells leaves the spill's own anchor unread rather than reading it as
    /// zero (dc-n15y2): set where reading it makes the formula wait on itself, so that only an
    /// element that uses it does ([`ReferenceReader::read_area_lazily`]).
    pub(crate) lazy_anchor: bool,
    pub(crate) prior_blank_read: Option<&'a Cell<bool>>,
    pub(crate) manual_entry: bool,
    iterative: Option<&'a RefCell<crate::recalc::IterativeReads>>,
    /// The recalculation's searched lines, for the reader of a formula's own evaluation, and
    /// whether that formula may read a cell otherwise than others do (its own spill's cells are
    /// blank to it, its anchor 0), so that its lines are its own.
    pub(crate) lines: Option<(&'a crate::lines::Lines, bool)>,
    /// The input cells of a what-if table while it tries its values: each holds its value then, and no formula.
    /// ISFORMULA is FALSE, FORMULATEXT #N/A, and SUBTOTAL counts a subtotal that stood there (Excel 16.0.20729,
    /// engine cases ms-trialinput-* and cw-trialinput-*).
    pub(crate) tried: Option<&'a BTreeMap<CellKey, CalcValue>>,
    /// The values of `tried` count as entered: the sheet's cells and its last row take them in (fast-calc).
    pub(crate) entered: bool,
}

/// What reading a cell leaves beside its value, each as it was before a read that an index makes.
#[derive(Default, PartialEq)]
struct ReadEffects {
    uncomputed: Option<(CellKey, NodeId)>,
    external: bool,
    denial: Option<calc_fml::ReadDenial>,
    boundary: Option<calc_fml::ReadDenial>,
    boundary_used: bool,
    kept: bool,
    spill_anchor: bool,
    prior_blank: bool,
}

impl<'a> WorkbookReader<'a> {
    pub(crate) fn new(
        view: RecalcView<'a>,
        uncomputed: &'a Cell<Option<(CellKey, NodeId)>>,
    ) -> Self {
        WorkbookReader {
            view,
            uncomputed,
            batch: Vec::new(),
            external: Cell::new(false),
            denial: Cell::new(None),
            spill_anchor_read: None,
            lazy_anchor: false,
            prior_blank_read: None,
            manual_entry: false,
            iterative: None,
            lines: None,
            tried: None,
            entered: false,
        }
    }

    pub(crate) fn with_iterative_reads(
        mut self,
        evidence: Option<&'a RefCell<crate::recalc::IterativeReads>>,
    ) -> Self {
        self.iterative = evidence;
        self
    }

    /// Whether this evaluation's reads did nothing more than give values, without which none is kept.
    fn only_gave_values(&self) -> bool {
        let effects = self.swap_effects(ReadEffects::default());
        let clean = effects == ReadEffects::default();
        self.swap_effects(effects);
        clean
    }

    /// Where the sums and the cells of whole ranges are kept, for a reader that reads them as every other does: not
    /// one that reads its own spill's cells its own way, nor in an iterating cycle, whose values change as it
    /// goes, nor over a link's cells, which are read with their own effects.
    fn sums(&self, area: GridArea) -> Option<&'a crate::lines::Lines> {
        let (lines, own) = self.lines?;
        (!own && self.view.own_cells.is_none() && self.view.iterates.is_none() && self.external_sheet(area.sheet()).is_none())
            .then_some(lines)
    }

    /// Puts `effects` in the place of those the reads so far left, which it returns.
    fn swap_effects(&self, effects: ReadEffects) -> ReadEffects {
        fn swap<T: Default>(cell: Option<&Cell<T>>, value: T) -> T {
            cell.map(|cell| cell.replace(value)).unwrap_or_default()
        }
        ReadEffects {
            uncomputed: self.uncomputed.replace(effects.uncomputed),
            external: self.external.replace(effects.external),
            denial: self.denial.replace(effects.denial),
            boundary: swap(self.view.boundary, effects.boundary),
            boundary_used: swap(self.view.boundary_used, effects.boundary_used),
            kept: swap(self.view.kept.map(|(_, read)| read), effects.kept),
            spill_anchor: swap(self.spill_anchor_read, effects.spill_anchor),
            prior_blank: swap(self.prior_blank_read, effects.prior_blank),
        }
    }

    /// Reads the cells of `area`, one row or one column, that `line` has not read, until `key` is
    /// found in a search from the start, adding them to it. `false` when the line cannot answer:
    /// a cell's value is not there yet or cannot be indexed, or reading it did more than give a
    /// value. The caller then reads the area itself, and that read has those effects.
    fn read_on(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        lines: &crate::lines::Lines,
        line: &mut crate::lines::Line,
        key: &calc_fml::ExactKey<'_>,
    ) -> bool {
        let (first, from) = (area.first(), line.covered() as u32);
        let next = if area.row_count() == 1 {
            CellKey::new(area.sheet(), first.row(), first.column() + from)
        } else {
            CellKey::new(area.sheet(), first.row() + from, first.column())
        };
        let rest = GridArea::new(next.expect("a cell of the area"), area.last())
            .expect("the rest of the area");
        let before = self.swap_effects(ReadEffects::default());
        let mut answers = true;
        self.read_area(request, rest, &mut |run| {
            let met = match run {
                CellRun::Values(values) if lines.admit(values.len()) => line.values(values, key),
                CellRun::Blank(len) => {
                    line.blank(len);
                    calc_fml::Indexed::Absent
                }
                CellRun::Values(_) | CellRun::Missing(_) => calc_fml::Indexed::Undecided,
            };
            match met {
                calc_fml::Indexed::Undecided => {
                    answers = false;
                    ControlFlow::Break(())
                }
                calc_fml::Indexed::At(_) if !key.from_end() => ControlFlow::Break(()),
                _ => ControlFlow::Continue(()),
            }
        });
        let left = self.swap_effects(before);
        // The cells a link's cache holds stay as they are, and reading each has the same effect.
        let external = self.external_sheet(area.sheet()).is_some();
        if answers && left == (ReadEffects { external, ..ReadEffects::default() }) {
            return true;
        }
        if left.uncomputed.is_some() {
            // A formula not calculated yet: the line starts again once it is.
            *line = Default::default();
        } else {
            line.close();
        }
        false
    }

    fn iterative_read(&self, source: CellKey, kind: crate::contract::IterationReadKind) {
        if let Some(evidence) = self.iterative
            && let Some(reader) = self.view.caller.and_then(|id| self.view.state.node(id))
        {
            evidence
                .borrow_mut()
                .record(crate::contract::IterationRead {
                    reader: reader.anchor(),
                    source,
                    kind,
                });
        }
    }

    fn provisional_pending(
        &self,
        reference: &calc_fml::value::ReferenceLike,
        observation_only: bool,
    ) -> bool {
        if self.view.cached_observation {
            return false;
        }
        let excluded = std::cell::OnceCell::new();
        let pending = |node| {
            self.view.progress.is_scheduled(node)
                && !self.view.progress.is_evaluated(node)
                && !self
                    .view
                    .iterates
                    .is_some_and(|sweep| sweep.contains(node))
                && !matches!(
                    self.view.state.bindings.get(&node),
                    Some(crate::state::Binding::Refused(_)) | None
                )
                && (!observation_only
                    || self.view.caller.is_some_and(|caller| {
                        // A cached observation never waits on itself or a known consumer. Such
                        // a wait would turn an observation into a new dependency cycle.
                        let closure = excluded.get_or_init(|| {
                            crate::recalc::dirty_closure(
                                self.view.state,
                                self.view.inputs,
                                [caller].into(),
                                &|node| {
                                    crate::recalc::published_areas(
                                        self.view.state,
                                        self.view.inputs,
                                        node,
                                    )
                                },
                            )
                        });
                        closure.members().binary_search(&node).is_err()
                    }))
        };
        let mut found = None;
        for &area in reference.areas() {
            found = self.view.state.anchors_in(area).find_map(|at| {
                let node = self.view.state.node_at(at)?;
                pending(node).then_some((at, node))
            });
            if found.is_none() {
                // Before its first stage a dirty producer still owns its retained published
                // or complete imported footprint. A child has no anchor of its own.
                found = self
                    .view
                    .state
                    .spills
                    .meeting(area)
                    .into_iter()
                    .chain(self.view.spills.meeting(area))
                    .chain(
                        self.view
                            .boundary_caches
                            .into_iter()
                            .flat_map(|pin| pin.spills.meeting(area)),
                    )
                    .find_map(|spill| {
                        let node = self.view.state.node_at(spill.anchor())?;
                        pending(node)
                            .then(|| {
                                area.intersection(spill.area())
                                    .map(|part| (part.first(), node))
                            })
                            .flatten()
                    });
            }
            if found.is_none() {
                found = self
                    .view
                    .state
                    .cached_arrays
                    .meeting(area)
                    .into_iter()
                    .find_map(|spill| {
                        let part = area.intersection(spill.area())?;
                        let node = self.view.state.node_at(spill.anchor())?;
                        pending(node).then_some((part.first(), node))
                    });
            }
            if found.is_none() {
                found = self
                    .view
                    .progress
                    .footprints()
                    .meeting(area)
                    .find_map(|(node, footprint)| {
                        pending(node)
                            .then(|| {
                                area.intersection(footprint)
                                    .map(|part| (part.first(), node))
                            })
                            .flatten()
                    });
            }
            if found.is_some() {
                break;
            }
        }
        if let Some(producer) = found {
            if self.uncomputed.get().is_none() {
                self.uncomputed.set(Some(producer));
            }
            return self
                .uncomputed
                .get()
                .is_some_and(|(at, _)| self.pending_producer(at));
        }
        false
    }

    /// Whether a formula result this reader handed out was calculated from values another
    /// workbook's link caches (dc-ylr).
    pub(crate) fn read_external_links(&self) -> bool {
        self.external.get()
    }

    /// The reader, gathering values in `batch`'s storage.
    pub(crate) fn with_batch(mut self, batch: Vec<CalcValue>) -> Self {
        self.batch = batch;
        self
    }

    /// The storage the reader gathered values in, empty.
    pub(crate) fn into_batch(mut self) -> Vec<CalcValue> {
        self.batch.clear();
        self.batch
    }

    /// The runs of `occupied`, the occupied cells of an area of `total` cells in row-major
    /// order, with `overlays` for the cells between them, values gathered in `batch`.
    fn read_occupied(
        &mut self,
        occupied: impl Iterator<Item = (CellKey, &'a CellInput)>,
        overlays: &BTreeMap<u64, Overlay<'a>>,
        index_of: impl Fn(CellKey) -> u64,
        total: u64,
        batch: &mut Vec<CalcValue>,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        const BATCH: usize = 256;
        let flush = |batch: &mut Vec<CalcValue>,
                     sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>| {
            if batch.is_empty() {
                return ControlFlow::Continue(());
            }
            let flow = sink(CellRun::Values(batch));
            batch.clear();
            flow
        };
        let mut covered = 0u64;
        for (at, input) in occupied {
            let index = index_of(at);
            if index > covered
                && (flush(batch, sink).is_break() || gap(covered, index, overlays, sink).is_break())
            {
                return;
            }
            covered = index + 1;
            if let Some((value, _)) = self.view.state.pivot_results.cells.get(&at) {
                batch.push(value.clone());
                if batch.len() >= BATCH && flush(batch, sink).is_break() {
                    return;
                }
                continue;
            }
            let flow = match literal_value(input) {
                Some(value) => {
                    batch.push(value);
                    ControlFlow::Continue(())
                }
                None => match self.formula_lookup(at) {
                    Ok(Some(value)) => {
                        batch.push(value.clone());
                        ControlFlow::Continue(())
                    }
                    Ok(None) => match flush(batch, sink) {
                        ControlFlow::Continue(()) => sink(CellRun::Missing(1)),
                        stop => stop,
                    },
                    Err(Unread::Waits(node)) if self.read_spill_anchor(node, at) => {
                        batch.push(CalcValue::number(0.0));
                        ControlFlow::Continue(())
                    }
                    Err(unread) => match flush(batch, sink) {
                        ControlFlow::Continue(()) => {
                            self.unread(at, unread);
                            sink(CellRun::Missing(1))
                        }
                        stop => stop,
                    },
                },
            };
            if flow.is_break() || (batch.len() >= BATCH && flush(batch, sink).is_break()) {
                return;
            }
        }
        if flush(batch, sink).is_break() {
            return;
        }
        if total > covered {
            let _ = gap(covered, total, overlays, sink);
        }
    }

    fn wait(&mut self, at: CellKey, node: NodeId) {
        if self.uncomputed.get().is_none() {
            self.uncomputed.set(Some((at, node)));
        }
    }

    /// The value of the formula cell `at`, or `None` when it has none to hand out. A published
    /// value it hands out was calculated under this recalculation's numeric mode: when the mode
    /// differs from the published generation's, [`crate::begin_recalc`] schedules every formula
    /// node, and no published value is handed out at all.
    fn formula_value(&mut self, at: CellKey) -> Option<&'a CalcValue> {
        match self.formula_lookup(at) {
            Ok(value) => value,
            Err(unread) => {
                self.unread(at, unread);
                None
            }
        }
    }

    /// Excel 20625 (dc-mlhgn, Touchstone). A spill can read its own anchor as
    /// numeric zero, distinct from its blank children. Only try this on entry
    /// or for a known spill. Manual entry can also retain a scalar result.
    fn read_spill_anchor(&self, node: NodeId, at: CellKey) -> bool {
        let Some(read) = self.spill_anchor_read else {
            return false;
        };
        let state = self.view.state;
        if self.view.caller == Some(node)
            && (state.entered.contains(&node)
                || state.spills.get(at).is_some()
                || state.blocked_spill_area(at).is_some())
        {
            read.set(true);
            crate::work_count::add(|work| work.anchor_reads += 1);
            return true;
        }
        false
    }

    /// The effect of reading a cell [`WorkbookReader::formula_lookup`] gives no value for.
    fn unread(&mut self, at: CellKey, unread: Unread) {
        match unread {
            Unread::Waits(node) => self.wait(at, node),
            Unread::Kept => {
                if let Some((_, read)) = self.view.kept {
                    read.set(true);
                }
            }
        }
    }

    /// [`WorkbookReader::formula_value`] without its effects: `Err` where reading the cell has
    /// one ([`WorkbookReader::unread`]).
    fn formula_lookup(&self, at: CellKey) -> Result<Option<&'a CalcValue>, Unread> {
        let Some(node) = self.view.state.node_at(at) else {
            return Ok(None);
        };
        self.node_lookup(node, at)
    }

    /// [`WorkbookReader::formula_lookup`] of the formula cell `at`, whose node is `node`.
    fn node_lookup(&self, node: NodeId, at: CellKey) -> Result<Option<&'a CalcValue>, Unread> {
        if let Some(own) = self.view.own_cells
            && own.anchor() == at
        {
            return Ok(Some(own.value_at(at)));
        }
        if self.view.cached_observation {
            let Some(pin) = self.view.boundary_caches else {
                return Ok(None);
            };
            // P01: a cached macro observation of its own executing cell is Empty, even
            // if the cell has dynamic-array metadata or a prior published result.
            if self.view.caller == Some(node) {
                return Ok(Some(&pin.empty));
            }
            if pin.refused.contains(&at)
                || (pin.held(self.view.state, self.view.inputs, at).is_none()
                    && self.view.inputs.definitions().array(at).is_some())
            {
                self.denial.set(Some(calc_fml::ReadDenial {
                    construct: "a cached VBA observation without a permitted value",
                    owner: "dc-hsa5.4",
                }));
                return Ok(None);
            }
            let held = pin.held(self.view.state, self.view.inputs, at);
            if held.is_some_and(|value| value.external) {
                self.external.set(true);
            }
            return Ok(held.map(|value| &value.value).or_else(|| {
                self.view
                    .inputs
                    .definitions()
                    .array(at)
                    .is_none()
                    .then_some(&pin.empty)
            }));
        }

        if self
            .view
            .range_refused
            .is_some_and(|nodes| nodes.contains(&node))
        {
            self.denial.set(Some(iterative_range_denial()));
            if let Some(boundary) = self.view.boundary {
                boundary.set(Some(iterative_range_denial()));
            }
            return Ok(None);
        }
        let outside_scope = self.view.scope.is_some_and(|scope| !scope.contains(at));
        if outside_scope || self.view.displayed_values {
            if let Some(value) = self
                .view
                .boundary_caches
                .and_then(|pin| pin.held(self.view.state, self.view.inputs, at))
                .filter(|value| value.node == node)
            {
                if let Some(used) = self.view.boundary_used {
                    used.set(true);
                }
                if value.external {
                    self.external.set(true);
                }
                return Ok(Some(&value.value));
            }
            if outside_scope {
                if let Some(boundary) = self.view.boundary {
                    boundary.set(Some(scope_denial()));
                }
                return Ok(None);
            }
        }
        let standing = if self.view.displayed_values {
            NodeStanding::Published(self.view.state.permitted_cache(at))
        } else {
            self.view.standing_at(node, at)
        };
        let swept = match (&standing, self.view.iterates) {
            (NodeStanding::Pending | NodeStanding::Staged(_), Some(sweep)) => {
                sweep.get(node).map(|value| (sweep, value))
            }
            _ => None,
        };
        if let Some((sweep, value)) = swept {
            let reader = self
                .view
                .caller
                .map(|reader| crate::recalc::live_anchor(self.view.state, reader));
            if reader.is_none_or(|reader| sweep.reads_start(at, reader)) {
                if value.start.is_some() {
                    self.iterative_read(at, crate::contract::IterationReadKind::PriorPass);
                }
                return Ok(value.start.as_ref());
            }
            if matches!(standing, NodeStanding::Pending) {
                // The reader is in the sweep whether or not this value has come.
                self.iterative_read(at, crate::contract::IterationReadKind::CurrentPass);
            }
        }
        let result = match standing {
            NodeStanding::Pending => {
                return Err(Unread::Waits(node));
            }
            NodeStanding::Staged(result) => {
                if let Some((kept, _)) = self.view.kept
                    && kept.contains(&node)
                {
                    return Err(Unread::Kept);
                }
                if result.calculated().is_some() && swept.is_some()
                {
                    self.iterative_read(at, crate::contract::IterationReadKind::CurrentPass);
                }
                result
            }
            NodeStanding::Published(None) => return Ok(None),
            NodeStanding::Published(Some(result)) => result,
        };
        Ok(result.calculated().map(|(value, calculation)| {
            if calculation.reads_external_links() {
                self.external.set(true);
            }
            value
        }))
    }

    /// What the cell `at`, which holds no input, reads as.
    fn overlay(&mut self, at: CellKey) -> Overlay<'a> {
        let view = self.view;
        if let Some(own) = view.own_cells
            && own.area().contains(at)
        {
            return Overlay::Value(own.value_at(at));
        }
        let definitions = view.inputs.definitions();
        if let Some((value, _)) = view.state.pivot_results.cells.get(&at) {
            return Overlay::Value(value);
        }
        if !view.state.pivot_results.issues.is_empty() && definitions.pivots().contains(at) {
            self.denial.set(Some(calc_fml::ReadDenial {
                construct: "pivot refresh",
                owner: "dc-8wp",
            }));
            return Overlay::Missing;
        }
        // L3 (dc-m3u): a data table's cell reads as its node's result.
        if definitions.data_table_containing(at).is_some() && view.state.node_at(at).is_some() {
            return match self.formula_value(at) {
                Some(value) => Overlay::Value(value),
                None => Overlay::Missing,
            };
        }
        match definitions.unloaded(at) {
            // A formula Excel's entry refuses holds nothing (dc-mx3x), as Excel's repaired cell
            // does when the file cached nothing for it.
            Some(calc_doc_model::UnloadedCell::RejectedFormula { cached: false, .. }) => {
                return Overlay::Blank;
            }
            Some(_) => return Overlay::Missing,
            None => {}
        }
        match view.spill_at(at) {
            Ok(Some(spill)) => {
                // Excel 20625 (dc-mlhgn). When expansion first creates a
                // circular spill, a reader of a newly covered cell can
                // still evaluate against the blank before placement. This
                // display cannot certify a read of the new spill.
                if let Some(read) = self.prior_blank_read
                    && let Some((kept, _)) = view.kept
                    && let Some(node) = view.state.node_at(spill.anchor())
                    && kept.contains(&node)
                    && !view.state.entered.contains(&node)
                    && view.state.spills.covering(at).is_none()
                    && view.state.cached_arrays.covering(at).is_none()
                {
                    read.set(true);
                    crate::work_count::add(|work| work.prior_blank_reads += 1);
                    return Overlay::Blank;
                }
                // A child carries its producer's qualifications just like an anchor read.
                let _ = self.formula_value(spill.anchor());
                return Overlay::Value(spill.value_at(at));
            }
            Err((node, _)) => {
                self.wait(at, node);
                return Overlay::Missing;
            }
            Ok(None) => {}
        }
        let Some(array) = definitions
            .array_containing(at)
            .filter(|array| array.anchor() != at)
        else {
            return Overlay::Blank;
        };
        let Some(node) = view.state.node_at(array.anchor()) else {
            return Overlay::Missing;
        };
        // The file's area of an array formula: a calculated result's own spill, which the engine
        // tracks, has decided the cell is blank; any other result leaves it unknown.
        match view.shape_standing(node, array.anchor()) {
            NodeStanding::Pending => {
                self.wait(at, node);
                Overlay::Missing
            }
            NodeStanding::Staged(result) | NodeStanding::Published(Some(result))
                if result.calculated().is_some() =>
            {
                if result
                    .calculated()
                    .is_some_and(|(_, c)| c.reads_external_links())
                {
                    self.external.set(true);
                }
                Overlay::Blank
            }
            NodeStanding::Staged(_) | NodeStanding::Published(_) => Overlay::Missing,
        }
    }

    /// The cells of `area` that hold no input and that an array formula, a spill or an unloaded
    /// cell may give something other than blank, by their index in `area` in row-major order.
    fn overlays(&mut self, area: GridArea) -> BTreeMap<u64, Overlay<'a>> {
        let view = self.view;
        let inputs = view.inputs;
        let definitions = inputs.definitions();
        if view.state.pivot_results.cells.is_empty()
            && view.state.pivot_results.issues.is_empty()
            && view.spills.is_empty()
            && view.state.spills.is_empty()
            && view.boundary_caches.is_none_or(|pin| pin.spills.is_empty())
            && definitions.arrays_meeting(area).next().is_none()
            && definitions.unloaded_in(area).next().is_none()
            && !definitions
                .data_tables()
                .iter()
                .any(|table| areas_meet(table.area(), area))
        {
            return BTreeMap::new();
        }
        let (first, width) = (area.first(), u64::from(area.column_count()));
        let mut candidates: BTreeSet<CellKey> = BTreeSet::new();
        let mut add = |spilled: GridArea| {
            let (a, b) = (spilled.first(), spilled.last());
            let (top, bottom) = (a.row().max(first.row()), b.row().min(area.last().row()));
            let (left, right) = (
                a.column().max(first.column()),
                b.column().min(area.last().column()),
            );
            for row in top..=bottom {
                for column in left..=right {
                    let at = CellKey::new(area.sheet(), row, column).expect("a cell of the area");
                    if at != spilled.first() {
                        candidates.insert(at);
                    }
                }
            }
        };
        for spill in view.spills.meeting(area) {
            add(spill.area());
        }
        for spill in view.state.spills.meeting(area) {
            add(spill.area());
        }
        if let Some(pin) = view.boundary_caches {
            for spill in pin.spills.meeting(area) {
                add(spill.area());
            }
        }
        for array in definitions.arrays_meeting(area) {
            add(array.area());
        }
        candidates.extend(definitions.unloaded_in(area).map(|(at, _)| at));
        for table in definitions.data_tables() {
            let held = table.area();
            if !areas_meet(held, area) {
                continue;
            }
            let (a, b) = (held.first(), held.last());
            for row in a.row().max(first.row())..=b.row().min(area.last().row()) {
                for column in a.column().max(first.column())..=b.column().min(area.last().column())
                {
                    candidates.insert(
                        CellKey::new(area.sheet(), row, column).expect("a cell of the area"),
                    );
                }
            }
        }
        candidates.extend(
            view.state
                .pivot_results
                .cells
                .range(area.first()..=area.last())
                .filter(|(at, _)| area.contains(**at))
                .map(|(at, _)| *at),
        );
        let mut out = BTreeMap::new();
        for at in candidates {
            if inputs.cell(at).is_some() {
                continue;
            }
            let index =
                u64::from(at.row() - first.row()) * width + u64::from(at.column() - first.column());
            match self.overlay(at) {
                Overlay::Blank => {}
                overlay => {
                    out.insert(index, overlay);
                }
            }
        }
        out
    }
}

/// The first cell of the legacy array formula (Ctrl+Shift+Enter) that fills `cell`.
fn legacy_array(definitions: &calc_doc_model::Definitions, cell: CellKey) -> Option<CellKey> {
    let array = definitions.array_containing(cell)?;
    (array.kind() == ArrayKind::Legacy).then(|| array.anchor())
}

/// One cell that holds an input or a formula node, as [`WorkbookReader::single`] reads it.
enum Single<'a> {
    Formula(&'a CalcValue),
    Literal(CalcValue),
    Missing,
}

impl<'a> WorkbookReader<'a> {
    /// One cell that holds an input or has a formula node, read straight from the engine's index
    /// and its page without the walk of an area (most reads; dc-10d9, dc-dxm), as the walk would
    /// give it, the cell of a what-if table's node included; `None` for an empty cell, which an
    /// overlay may fill and the walk reads.
    fn single(&mut self, at: CellKey) -> Option<Single<'a>> {
        if let Some((value, _)) = self.view.state.pivot_results.cells.get(&at) {
            return Some(Single::Formula(value));
        }
        if !self.view.state.pivot_results.issues.is_empty()
            && self.view.inputs.definitions().pivots().contains(at)
        {
            self.denial.set(Some(calc_fml::ReadDenial {
                construct: "pivot refresh",
                owner: "dc-8wp",
            }));
            return Some(Single::Missing);
        }

        if let Some(node) = self.view.state.node_at(at) {
            return Some(match self.node_lookup(node, at) {
                Ok(Some(value)) => Single::Formula(value),
                Ok(None) => Single::Missing,
                Err(Unread::Waits(node)) if self.read_spill_anchor(node, at) => {
                    Single::Literal(CalcValue::number(0.0))
                }
                Err(unread) => {
                    self.unread(at, unread);
                    Single::Missing
                }
            });
        }
        let input = self.view.inputs.cell(at)?;
        Some(match literal_value(input) {
            Some(value) => Single::Literal(value),
            None => match self.formula_value(at) {
                Some(value) => Single::Formula(value),
                None => Single::Missing,
            },
        })
    }
}

impl<'a> WorkbookReader<'a> {
    /// The sheet of another workbook that `sheet` names, when it names one (dc-ylr).
    fn external_sheet(&self, sheet: SheetId) -> Option<&'a ExternalSheet> {
        let view = self.view;
        view.inputs.definitions().external_sheet(sheet)
    }

    /// Reports the cells of `area` on the sheet of another workbook `held` (dc-ylr), as the
    /// link's cache gives them: a cached cell's value; a cell it does not hold is blank where the
    /// cache holds the sheet's data, #REF! where that data is marked as not refreshed, and
    /// unsupplied where the cache holds no data for the sheet. The read marks the result as
    /// reading link caches.
    fn read_external(
        &mut self,
        held: &ExternalSheet,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        let source = self
            .view
            .inputs
            .definitions()
            .external_books()
            .find_map(|(number, book)| {
                book.sheets
                    .iter()
                    .any(|s| s.id == held.id)
                    .then(|| self.view.linked_workbooks.get(&number))
                    .flatten()
            });
        if let Some(source) = source {
            let Some(sheet) = source.sheet(&held.name) else {
                let error = [CalcValue::error(WorksheetErrorCode::Ref)];
                for _ in 0..area.cell_count() {
                    if sink(CellRun::Values(&error)).is_break() {
                        break;
                    }
                }
                return;
            };
            let first = area.first();
            let width = u64::from(area.column_count());
            let mut next = 0;
            for (&(row, column), value) in sheet
                .cells
                .range((first.row(), first.column())..=(area.last().row(), area.last().column()))
            {
                if column < first.column() || column > area.last().column() {
                    continue;
                }
                let index =
                    u64::from(row - first.row()) * width + u64::from(column - first.column());
                let gap = if sheet.blank_proven {
                    if index == next {
                        ControlFlow::Continue(())
                    } else {
                        sink(CellRun::Blank(index - next))
                    }
                } else {
                    self.read_cached_external(held, area, next, index - next, sink)
                };
                if gap.is_break() {
                    return;
                }
                let emitted = match value {
                    Some(value) => sink(CellRun::Values(std::slice::from_ref(&value.value))),
                    None => self.read_cached_external(held, area, index, 1, sink),
                };
                if emitted.is_break() {
                    return;
                }
                next = index + 1;
            }
            if next < area.cell_count() {
                if sheet.blank_proven {
                    let _ = sink(CellRun::Blank(area.cell_count() - next));
                } else {
                    let _ =
                        self.read_cached_external(held, area, next, area.cell_count() - next, sink);
                }
            }
            return;
        }
        let _ = self.read_cached_external(held, area, 0, area.cell_count(), sink);
    }

    fn read_cached_external(
        &self,
        held: &ExternalSheet,
        area: GridArea,
        offset: u64,
        count: u64,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        if count == 0 {
            return ControlFlow::Continue(());
        }
        self.external.set(true);
        let (first, last) = (area.first(), area.last());
        let width = u64::from(area.column_count());
        let ref_error = [CalcValue::error(WorksheetErrorCode::Ref)];
        let gap = |from: u64, count: u64, sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>| {
            if count == 0 {
                return ControlFlow::Continue(());
            }
            if !held.cached {
                return sink(CellRun::Missing(count));
            }
            if !held.refresh_error && held.unsupported.is_empty() {
                return sink(CellRun::Blank(count));
            }
            for index in from..from + count {
                let at = (first.row() + (index / width) as u32, first.column() + (index % width) as u32);
                if held.unsupported.contains(&at) {
                    sink(CellRun::Missing(1))?;
                } else if !held.refresh_error || held.blanks.contains(&at) {
                    sink(CellRun::Blank(1))?;
                } else {
                    sink(CellRun::Values(&ref_error))?;
                }
            }
            ControlFlow::Continue(())
        };
        let mut next = offset;
        let end = offset + count;
        let start_key = (
            first.row() + (offset / width) as u32,
            first.column() + (offset % width) as u32,
        );
        let end_key = (
            first.row() + ((end - 1) / width) as u32,
            first.column() + ((end - 1) % width) as u32,
        );
        for (&(row, column), cached) in held.cells.range(start_key..=end_key) {
            if column < first.column() || column > last.column() {
                continue;
            }
            let index = u64::from(row - first.row()) * width + u64::from(column - first.column());
            gap(next, index - next, sink)?;
            sink(CellRun::Values(&[cached.to_value()]))?;
            next = index + 1;
        }
        gap(next, end - next, sink)
    }
}

pub(crate) fn iterative_range_denial() -> calc_fml::ReadDenial {
    calc_fml::ReadDenial {
        construct: "a dependency on an unresolved cyclic Manual range target",
        owner: "dc-y2o",
    }
}

fn scope_denial() -> calc_fml::ReadDenial {
    calc_fml::ReadDenial {
        construct: "an out-of-scope formula without a complete permitted cache (dc-hsa5.4)",
        owner: "dc-hsa5.4",
    }
}

/// The refusal of a formula that reads a cell [`scope_denial`] keeps from it.
pub(crate) fn not_calculated_yet() -> calc_fml::EvalFault {
    let calc_fml::ReadDenial { construct, owner } = scope_denial();
    calc_fml::EvalFault::NotModelled { construct, owner }
}

/// The Ctrl+Shift+Enter arrays that meet `area`. A dynamic array's area in the definitions is the one its file had: its
/// spill says what it fills now (Excel 16.0.20729, engine case ms-dbedit-frommany).
fn legacy_arrays(definitions: &calc_doc_model::Definitions, area: GridArea) -> impl Iterator<Item = &ArrayFormula> {
    definitions.arrays_meeting(area).filter(|array| array.kind() == ArrayKind::Legacy)
}

impl WorkbookReader<'_> {
    /// The input cells of what-if tables that a formula reads: they count as cells while the table is there, blank or not
    /// (Excel 16.0.20729, engine cases ms-fitpaths-buildend, -buildin and -buildside; without a reader, -buildnocall and
    /// -dplace, they don't).
    fn tried_input_cells(&self) -> impl Iterator<Item = CellKey> + '_ {
        let tables = self.view.inputs.definitions().data_tables().iter();
        let state = self.view.state;
        tables.flat_map(|table| table.input_cells()).filter(|at| state.readers_of_area(self.view.inputs, GridArea::cell(*at)).next().is_some())
    }
}

impl ReferenceReader for WorkbookReader<'_> {
    // dc-n15y2: a cell met but not used leaves no wait and no read of a kept formula.
    fn read_area_lazily(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        let uncomputed = self.uncomputed.get();
        let kept = self.view.kept.map(|(_, read)| read.get());
        // Where reading a spill's own anchor makes the formula wait on itself, the anchor is not
        // read as zero here: it stays a cell not read yet, read alone if an element that holds it
        // is used (`=INDEX(B2:E3*1,1,0)` in E3 spills B2:E2's values on a Manual calculation,
        // batch c11 of 2026-12-17). On entry too: a SUMIF copied into a row that its criteria leave out does not
        // use its own cell.
        let anchor = self.spill_anchor_read.take();
        self.read_area(request, area, sink);
        if anchor.is_some() {
            crate::work_count::add(|work| work.lazy_anchor_reads += 1);
            self.spill_anchor_read = anchor;
        }
        self.uncomputed.set(uncomputed);
        if let (Some((_, read)), Some(kept)) = (self.view.kept, kept) {
            read.set(kept);
        }
    }

    fn can_reuse_reads(&self) -> bool {
        true
    }

    fn pending_producer(&self, at: CellKey) -> bool {
        self.uncomputed.get().is_some_and(|(cell, node)| {
            cell == at
                && !matches!(
                    self.view.state.bindings.get(&node),
                    Some(crate::state::Binding::Refused(_)) | None
                )
                && self.view.progress.is_scheduled(node)
                && !self.view.progress.is_evaluated(node)
        })
    }

    fn provisional_argument_pending(&self, reference: &calc_fml::value::ReferenceLike) -> bool {
        self.provisional_pending(reference, false)
    }
    fn provisional_observation_pending(&self, reference: &calc_fml::value::ReferenceLike) -> bool {
        self.provisional_pending(reference, true)
    }

    fn read_denial(&self) -> Option<calc_fml::ReadDenial> {
        self.denial
            .get()
            .or_else(|| self.view.boundary.and_then(Cell::get))
    }

    fn read_fact(&mut self, _fact: calc_fml::FactRead) {}

    /// Whether the workbook holds a cell in `area`: a constant, a formula or what an array fills, and over whole rows a
    /// hidden row too (dc-nvvb9: COUNTBLANK's 16-row blocks). It reads no value and records no dependency, as Excel's
    /// own count comes from its sheet storage, not from the formula's references (Excel 16.0.20729, engine cases
    /// ms-fitpaths-minimal for what an array fills and -last for hidden rows).
    fn holds_a_cell(&mut self, area: GridArea) -> Option<bool> {
        if self.external_sheet(area.sheet()).is_some() {
            return None;
        }
        let mut cells = self.view.inputs.cells(area)?;
        let (first, last) = (area.first(), area.last());
        let whole_rows = area.column_count() == calc_value::MAX_COLUMNS;
        let definitions = self.view.inputs.definitions();
        if whole_rows && definitions.hidden_rows(area.sheet(), first.row(), last.row()).next().is_some()
            || !self.view.spills.meeting(area).is_empty()
            || !self.view.state.spills.meeting(area).is_empty()
            || !self.view.state.cached_arrays.meeting(area).is_empty()
            || legacy_arrays(definitions, area).next().is_some()
            || self.tried_input_cells().any(|at| area.contains(at))
            || whole_rows && self.view.workbook_facts.is_some_and(|facts| facts.rows_were_hidden(area.sheet(), first.row(), last.row()))
        {
            return Some(true);
        }
        let Some(tried) = self.tried.filter(|_| self.entered) else {
            return Some(cells.next().is_some());
        };
        Some(
            tried.iter().any(|(at, value)| area.contains(*at) && !value.is_empty())
                || cells.any(|(at, _)| !tried.contains_key(&at)),
        )
    }

    fn read_cell(
        &mut self,
        request: calc_fml::ReadRequest,
        at: CellKey,
    ) -> Result<CellRead, ReadContractError> {
        crate::work_count::add(|work| work.cell_reads += 1);
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        if self.external_sheet(at.sheet()).is_some() {
            return calc_fml::reference::read_cell_by_area(self, request, at);
        }
        Ok(match self.single(at) {
            Some(Single::Formula(value)) => CellRead::Value(value.clone()),
            Some(Single::Literal(value)) => CellRead::Value(value),
            Some(Single::Missing) => CellRead::Missing,
            None => return calc_fml::reference::read_cell_by_area(self, request, at),
        })
    }

    fn read_area(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        if let Some(held) = self.external_sheet(area.sheet()) {
            return self.read_external(held, area, sink);
        }
        let total = area.cell_count();
        let inputs = self.view.inputs;
        // One cell that holds an input (most reads; dc-10d9): its value, read straight from its
        // page, as the walk below would give it without building the walk. An empty cell, which
        // an overlay may fill, takes the walk.
        // A formula cell (dc-dxm: found in the engine's own index first, without the page walk):
        // its value as `formula_value` gives it, which is what the walk would give, the cell of a
        // what-if table's node included.
        if total == 1
            && let Some(single) = self.single(area.first())
        {
            #[cfg(feature = "growth-counts")]
            crate::work_count::visit(1);
            let _ = match single {
                Single::Formula(value) => sink(CellRun::Values(std::slice::from_ref(value))),
                Single::Literal(value) => sink(CellRun::Values(&[value])),
                Single::Missing => sink(CellRun::Missing(1)),
            };
            return;
        }
        let pending: Vec<(NodeId, CellKey, Option<calc_fml::ReadDenial>)> =
            if self.view.iterates.is_some() {
                Vec::new()
            } else {
                self.view
                    .state
                    .spills_reaching(area)
                    .into_iter()
                    .map(|(node, binding)| (node, Some(binding)))
                    .chain(
                        self.view
                            .state
                            .nodes()
                            .take(
                                if request.policy == calc_fml::ReadPolicy::DiagnosticSnapshot
                                    && self.view.progress.scheduled() > 0
                                {
                                    usize::MAX
                                } else {
                                    0
                                },
                            )
                            .filter(|record| {
                                self.view.progress.is_scheduled(record.id())
                                    && matches!(
                                        self.view.state.bindings.get(&record.id()),
                                        None | Some(crate::state::Binding::Refused(_))
                                    )
                            })
                            .map(|record| (record.id(), None)),
                    )
                    .filter_map(|(node, binding)| {
                        if Some(node) == self.view.caller
                            || !matches!(
                                binding,
                                Some(crate::state::Binding::Placed(
                                    _,
                                    crate::state::ArrayRole::Spill
                                )) | None
                            )
                        {
                            return None;
                        }
                        let anchor = self.view.state.node(node)?.anchor();
                        let outside = self.view.scope.is_some_and(|scope| !scope.contains(anchor));
                        let result = if self.view.progress.is_evaluated(node) {
                            self.view.progress.staged(node)
                        } else if self.view.progress.is_scheduled(node) {
                            None
                        } else {
                            self.view.state.results.of(node)
                        };
                        let unknown = matches!(result, Some(FormulaResult::NotModeled { .. }));
                        // Pure in-scope candidates may consume a provisional blank. Their absence
                        // proof remains invalid until all producers finish, and publication repairs
                        // the candidate if an actual footprint reaches it. This avoids inventing a
                        // circular dependency from a merely possible southeast footprint.
                        // Excluded producers use the admission-time cached absence. The
                        // certificate records that qualification and their unmet requirements.
                        let diagnostic_pending = request.policy
                            == calc_fml::ReadPolicy::DiagnosticSnapshot
                            && self.view.progress.is_scheduled(node)
                            && !self.view.progress.is_evaluated(node);
                        let unresolved = (unknown || diagnostic_pending) && !outside;
                        (unresolved
                            && anchor.sheet() == area.sheet()
                            && anchor.row() <= area.last().row()
                            && anchor.column() <= area.last().column())
                        .then_some((
                            node,
                            anchor,
                            if outside {
                                Some(scope_denial())
                            } else if unknown {
                                Some(calc_fml::ReadDenial {
                                    construct: "a blank beside an unmodelled spill producer",
                                    owner: "dc-hsa5",
                                })
                            } else {
                                None
                            },
                        ))
                    })
                    .collect()
            };
        let uncomputed = self.uncomputed;
        let boundary = self.view.boundary;
        let mut offset = 0;
        let mut guarded = |run: CellRun<'_>| {
            let len = run.len();
            #[cfg(feature = "growth-counts")]
            crate::work_count::visit(len);
            let waiting = if matches!(run, CellRun::Blank(_)) {
                pending.iter().find_map(|&(node, anchor, outside)| {
                    crate::contract::potential_blank(
                        inputs,
                        anchor,
                        area,
                        crate::contract::BlankRun { offset, len },
                    )
                    .map(|at| (node, at, outside))
                })
            } else {
                None
            };
            offset += len;
            match waiting {
                Some((_node, _at, Some(denial))) => {
                    if let Some(boundary) = boundary {
                        boundary.set(Some(denial));
                    }
                    sink(CellRun::Missing(len))
                }
                Some((node, at, None)) => {
                    if uncomputed.get().is_none() {
                        uncomputed.set(Some((at, node)));
                    }
                    sink(CellRun::Missing(len))
                }
                None => sink(run),
            }
        };
        let sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()> = &mut guarded;
        let Some(occupied) = inputs.cells(area) else {
            let _ = sink(CellRun::Missing(total));
            return;
        };
        let (first, width) = (area.first(), u64::from(area.column_count()));
        let index_of = |at: CellKey| {
            u64::from(at.row() - first.row()) * width + u64::from(at.column() - first.column())
        };
        let overlays = self.overlays(area);
        // Consecutive cells' values go to the sink as one run (dc-dxm), up to BATCH of them. A
        // cell this recalculation has yet to calculate ends the run before its wait is noted, so
        // a sink that stops reading earlier notes no wait for it, as with one run per cell.
        let mut batch = std::mem::take(&mut self.batch);
        batch.clear();
        self.read_occupied(occupied, &overlays, index_of, total, &mut batch, sink);
        batch.clear();
        self.batch = batch;
    }

    fn search_line(
        &mut self,
        request: calc_fml::ReadRequest,
        area: GridArea,
        key: &calc_fml::ExactKey<'_>,
    ) -> Option<calc_fml::reference::LineSearch> {
        let (lines, own) = self.lines?;
        // A pass of an iterating cycle changes values as it goes, and among the cells of a link whose
        // workbook is open some are read there and some from the link's cache, which marks a result.
        if self.view.iterates.is_some()
            || self.view.own_cells.is_some()
            || !self.view.linked_workbooks.is_empty() && self.external_sheet(area.sheet()).is_some()
        {
            return None;
        }
        let line = lines.searched(area, if own { Some(self.view.caller?) } else { None })?;
        let mut line = line.lock().expect("no search panics");
        if line.is_closed() {
            return None;
        }
        let mut found = line.find(key);
        if line.covered() < area.cell_count()
            && (key.from_end() || found == calc_fml::Indexed::Absent)
        {
            if !self.read_on(request, area, lines, &mut line, key) {
                return None;
            }
            found = line.find(key);
        }
        let at = match found {
            calc_fml::Indexed::At(at) => Some(at),
            calc_fml::Indexed::Absent => None,
            calc_fml::Indexed::Undecided => return None,
        };
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        crate::work_count::add(|work| work.indexed_searches += 1);
        // The one effect a line's reads may have had ([`Self::read_on`]).
        if self.external_sheet(area.sheet()).is_some() {
            self.external.set(true);
        }
        let (read, blanks) = line.read_to(at.filter(|_| !key.from_end()));
        Some(calc_fml::reference::LineSearch {
            at,
            read,
            blanks: blanks.iter().map(|run| (run.offset, run.len)).collect(),
        })
    }

    fn shared_sum(&mut self, _: calc_fml::ReadRequest, area: GridArea) -> Option<calc_fml::reference::AreaSum> {
        let kept = self.sums(area)?.sum(area)?;
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        crate::work_count::add(|work| work.shared_sums += 1);
        Some(kept)
    }

    fn keep_sum(&mut self, area: GridArea, sum: calc_fml::reference::AreaSum) {
        if let Some(lines) = self.sums(area).filter(|_| self.only_gave_values()) {
            lines.keep_sum(area, sum);
        }
    }

    fn shared_cells(&mut self, _: calc_fml::ReadRequest, area: GridArea, stops_at_error: bool) -> Option<calc_fml::reference::AreaCells> {
        let kept = self.sums(area)?.cells(area).filter(|kept| !stops_at_error || !kept.cells.holds_error())?;
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        crate::work_count::add(|work| work.shared_cells += 1);
        Some(kept)
    }

    fn wants_cells(&mut self, area: GridArea) -> bool {
        self.sums(area).is_some_and(|lines| lines.wants_cells(area))
    }

    fn keep_cells(&mut self, area: GridArea, cells: calc_fml::reference::AreaCells) {
        if let Some(lines) = self.sums(area).filter(|_| self.only_gave_values()) {
            lines.keep_cells(area, cells);
        }
    }

    /// What SUBTOTAL and AGGREGATE leave out of `area`: the cells whose bound formula calls
    /// SUBTOTAL or AGGREGATE and those it fills, and the rows the snapshot holds hidden, by hand or by a filter
    /// ([`calc_doc_model::Definitions::hidden_rows`]); a row the snapshot does not list is visible.
    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<SubtotalExclusions> {
        if let Some(held) = self.external_sheet(area.sheet()) {
            let (rows, columns) = (area.first().row()..=area.last().row(), area.first().column()..=area.last().column());
            let at = |&(row, column): &(u32, u32)| CellKey::new(area.sheet(), row, column).ok();
            return Some(SubtotalExclusions {
                nested_subtotals: held
                    .left_out
                    .subtotals
                    .range((*rows.start(), 0)..=(*rows.end(), u32::MAX))
                    .filter(|(_, column)| columns.contains(column))
                    .filter_map(at)
                    .collect(),
                hidden_rows: held.left_out.hidden.range(rows.clone()).copied().collect(),
                filtered_rows: held.left_out.filtered.range(rows).copied().collect(),
            });
        }
        let view = self.view;
        let mut exclusions = SubtotalExclusions {
            nested_subtotals: view
                .state
                .subtotal_cells
                .range(area.first()..=area.last())
                .copied()
                .filter(|at| area.contains(*at))
                .collect(),
            ..SubtotalExclusions::default()
        };
        // The cells that such a formula fills are left out as its own cell is: under `=BYROW(A2:A4,
        // LAMBDA(r,SUBTOTAL(9,r)))` in B1, `=SUBTOTAL(9,B2:B3)` is 0 (Excel 16.0.20729, engine case
        // creator-nest-spill).
        let filled = view.spills.meeting(area).into_iter().chain(view.state.spills.meeting(area));
        for spill in filled.filter(|spill| view.state.subtotal_cells.contains(&spill.anchor())) {
            let part = area.intersection(spill.area()).into_iter().flat_map(crate::data_table::cells_of);
            exclusions.nested_subtotals.extend(part.filter(|at| {
                matches!(view.spill_at_any(*at), Ok(Some(filling)) if filling.anchor() == spill.anchor())
            }));
        }
        if let Some(tried) = self.tried {
            exclusions.nested_subtotals.retain(|at| !tried.contains_key(at));
        }
        for (row, why) in view.inputs.definitions().hidden_rows(
            area.sheet(),
            area.first().row(),
            area.last().row(),
        ) {
            match why {
                RowHidden::Manual => exclusions.hidden_rows.push(row),
                RowHidden::Filtered => exclusions.filtered_rows.push(row),
            }
        }
        // On a sheet that hides the rows it does not list, only those with something to read matter: what a
        // spill filled there, or a cell the sheet's list has not caught up with.
        let definitions = view.inputs.definitions();
        if definitions.axis_layouts().rows_hidden_by_default(area.sheet()) {
            let width = u64::from(area.column_count());
            let mut rows: BTreeSet<u32> =
                view.inputs.cells(area).into_iter().flatten().map(|(at, _)| at.row()).collect();
            rows.extend(
                self.overlays(area).keys().map(|index| area.first().row() + (index / width) as u32),
            );
            rows.retain(|row| !definitions.axis_layouts().lists_row(area.sheet(), *row));
            exclusions.hidden_rows.extend(rows);
        }
        let filtering = definitions.hidden_rows_count_as_filtered(area.sheet()) || view.state.filter_left == Some((area.sheet(), true));
        if !exclusions.hidden_rows.is_empty() && filtering {
            exclusions.filtered_rows.append(&mut exclusions.hidden_rows);
            exclusions.filtered_rows.sort_unstable();
        }
        Some(exclusions)
    }

    fn is_dynamic_array(&self, anchor: CellKey) -> Option<bool> {
        let node = self.view.state.node_at(anchor)?;
        match self.view.state.bindings.get(&node)? {
            Binding::Placed(instance, ArrayRole::Cell | ArrayRole::Spill) => {
                Some(instance.plan().is_indirect_spill_anchor())
            }
            Binding::Placed(_, ArrayRole::LegacyCell | ArrayRole::LegacyFill(_)) => Some(false),
            _ => None,
        }
    }

    fn spill_extent(&mut self, anchor: CellKey) -> SpillExtent {
        let view = self.view;
        if !view.cached_observation
            && view.state.node_at(anchor).is_some_and(|node| {
                view.range_refused
                    .is_some_and(|nodes| nodes.contains(&node))
            })
        {
            if let Some(pin) = view.boundary_caches
                && let Some(value) = pin.held(view.state, view.inputs, anchor)
                && view.state.node_at(anchor) == Some(value.node)
                && value.extent.is_none()
            {
                if let Some(used) = view.boundary_used {
                    used.set(true);
                }
                if value.external {
                    self.external.set(true);
                }
                return SpillExtent::Area(GridArea::cell(anchor));
            }
            self.denial.set(Some(iterative_range_denial()));
            if let Some(boundary) = view.boundary {
                boundary.set(Some(iterative_range_denial()));
            }
            return SpillExtent::NotModelled;
        }
        // Excel 20625 (dc-mlhgn). A held spill supplies its old dimensions,
        // so its shape readers hold too. A scalar formula's one-cell
        // extent is independent of its held value. A later value read
        // through the reference still encounters the circular dependency.
        let scalar = |node| {
            matches!(
                view.state.bindings.get(&node),
                Some(Binding::Placed(_, ArrayRole::Cell))
            )
        };
        match self.formula_lookup(anchor) {
            Err(Unread::Kept) if view.state.node_at(anchor).is_some_and(scalar) => {}
            Err(Unread::Waits(node))
                if view.caller == Some(node)
                    && view.kept.is_some()
                    && (scalar(node) || self.manual_entry && self.read_spill_anchor(node, anchor)) =>
            {
                return SpillExtent::Area(GridArea::cell(anchor));
            }
            Err(unread) => self.unread(anchor, unread),
            Ok(_) => {}
        }
        if view.cached_observation {
            return view
                .boundary_caches
                .and_then(|pin| pin.spills.get(anchor))
                .map_or(SpillExtent::None, |spill| SpillExtent::Area(spill.area()));
        }
        let Some(node) = view.state.node_at(anchor) else {
            return SpillExtent::None;
        };
        if view.scope.is_some_and(|scope| !scope.contains(anchor)) {
            if let Some(pin) = view.boundary_caches
                && pin
                    .held(view.state, view.inputs, anchor)
                    .is_some_and(|value| value.node == node)
            {
                if let Some(used) = view.boundary_used {
                    used.set(true);
                }
                return match pin.spills.get(anchor) {
                    Some(spill) => SpillExtent::Area(spill.area()),
                    None => SpillExtent::Area(GridArea::cell(anchor)),
                };
            }
            if let Some(boundary) = view.boundary {
                boundary.set(Some(scope_denial()));
            }
            return SpillExtent::NotModelled;
        }
        let (result, spill) = match view.shape_standing(node, anchor) {
            NodeStanding::Pending => {
                self.wait(anchor, node);
                return SpillExtent::NotModelled;
            }
            NodeStanding::Staged(result) => (Some(result), view.spills.get(anchor)),
            NodeStanding::Published(result) => (result, view.state.spills.get(anchor)),
        };
        // Excel 16.0, measured through COM on 2026-10-23: `=A1#` where A1 holds `=1+1` is 2 and
        // where A1 holds `={5}` is 5 (the anchor alone); where A4 holds `={1;2;3}` blocked by a
        // value in A5 it is #SPILL! and `=ROWS(A4#)` is 1 (the anchor alone); where A10 holds a
        // number it is #REF!. For an array formula over several cells it is their area, which INDIRECT("A1#") does not
        // take (Excel 16.0.20729, engine cases ms-csefit-hash and -indirect).
        match result {
            Some(FormulaResult::Calculated { .. }) => match spill {
                Some(spill) => SpillExtent::Area(spill.area()),
                None => SpillExtent::Area(GridArea::cell(anchor)),
            },
            _ => SpillExtent::NotModelled,
        }
    }
}

/// The workbook's facts an evaluation may ask about (calc-func's HostFacts): which cells hold
/// formulas and their text, and the sheets. The formula being evaluated is the caller's to say.
impl HostFacts for WorkbookReader<'_> {
    fn pivot_data_cell(
        &mut self,
        data_field: &str,
        reference: &[GridArea],
        fields: &[(String, CalcValue)],
    ) -> calc_fml::PivotLookup {
        let definitions = self.view.inputs.definitions();
        if let Some(result) =
            crate::pivot::model_data_cell(definitions.pivots(), data_field, reference, fields)
        {
            return match result {
                calc_fml::PivotLookup::Cell(at)
                    if self.view.state.pivot_results.cells.get(&at).is_some_and(
                        |(value, _)| !matches!(value.core_ref(), calc_value::CoreRef::Empty),
                    ) =>
                {
                    result
                }
                calc_fml::PivotLookup::Cell(_) => calc_fml::PivotLookup::NotModelled,
                _ => result,
            };
        }
        if let (Some(data), Some(facts)) = (definitions.data_model(), self.view.workbook_facts)
            && let Some(connection) = data.model_connection.as_deref()
            && let calc_fml::CubeLookup::Model(model) = facts.cube_model(connection)
            && let Some(result) = crate::pivot::invalid_model_request(
                definitions.pivots(),
                data,
                &model,
                data_field,
                reference,
                fields,
            )
        {
            return result;
        }
        crate::pivot::data_cell(definitions.pivots(), data_field, reference, fields)
    }

    fn pivot_table_at(&mut self, areas: &[GridArea]) -> Option<bool> {
        let pivots = self.view.inputs.definitions().pivots();
        Some(
            pivots
                .tables()
                .any(|table| areas.iter().any(|area| area.intersection(table.area).is_some())),
        )
    }

    fn pivot_legacy_cell(&mut self, name: &str, pivot_table: &[GridArea]) -> calc_fml::PivotLookup {
        crate::pivot::legacy_cell(self.view.inputs.definitions().pivots(), name, pivot_table)
    }

    fn caller(&mut self) -> Option<CellKey> {
        None
    }
    fn is_external_sheet(&mut self, sheet: SheetId) -> bool {
        self.external_sheet(sheet).is_some()
    }

    /// Every cell of a legacy array formula holds it, and every cell that a what-if table fills holds its
    /// `=TABLE(..)`, where of a spill the first cell alone holds the formula (Excel 16.0.20729, engine cases
    /// creator-detect-*).
    fn is_formula(&mut self, cell: CellKey) -> Option<bool> {
        if self.tried.is_some_and(|tried| tried.contains_key(&cell)) {
            return Some(false);
        }
        let definitions = self.view.inputs.definitions();
        Some(
            matches!(self.view.inputs.cell(cell), Some(CellInput::Formula(_)))
                || legacy_array(definitions, cell).is_some()
                || definitions.data_table_containing(cell).is_some(),
        )
    }

    /// The worksheet spelling of the formula, in braces for a legacy array formula and a what-if table
    /// ([`Self::is_formula`]). FORMULATEXT returns #N/A for an absent formula
    /// or display text that exceeds the limit (dc-62krk). User-defined calls with `_xludf.`
    /// still require a model of their worksheet spelling.
    fn formula_text(&mut self, cell: CellKey) -> Option<Option<String>> {
        if self.tried.is_some_and(|tried| tried.contains_key(&cell)) {
            return Some(None);
        }
        let definitions = self.view.inputs.definitions();
        let array = legacy_array(definitions, cell);
        let Some(CellInput::Formula(text)) = self.view.inputs.cell(array.unwrap_or(cell)) else {
            let table = definitions.data_table_containing(cell);
            return Some(table.map(|table| format!("{{{}}}", crate::data_table::shown_call(table))));
        };
        let legacy = array.is_none() && text.form() == calc_doc_model::FormulaForm::Legacy;
        let entered = text;
        let text = String::from_utf16(text.text().utf16_code_units()).ok()?;
        if text.to_ascii_lowercase().contains(calc_catalogue::USER_DEFINED_FUNCTION_PREFIX) {
            return None;
        }
        let own = definitions.tables().iter().find(|table| table.area.contains(cell));
        let own = own.map(|table| table.display_name.as_str());
        let bindings = &self.view.state.callables;
        let loaded = |name: &str| bindings.bind(None, &format!("_xll.{name}")).is_some();
        let text = format!("={text}");
        let text = calc_fml::assist::shown_add_in_calls(&text, &loaded).unwrap_or(text);
        let names = definitions.name_table();
        let named = |name: &str| {
            if let settled @ Some(_) = entered.settled_name(name) {
                return settled;
            }
            let sheet = calc_doc_model::value::NameScope::Sheet(cell.sheet());
            let node = names.lookup(sheet, name).or_else(|| names.lookup(calc_doc_model::value::NameScope::Workbook, name))?;
            calc_fml::eval::name_shows_intersection(&node.definition().formula)
        };
        let shown = calc_fml::assist::worksheet_formula_display(&text, legacy.then_some(&named), own);
        Some(if array.is_some() { shown.map(|shown| format!("{{{shown}}}")) } else { shown })
    }

    fn sheet_index(&mut self, sheet: SheetId) -> Option<u32> {
        let at = self
            .view
            .inputs
            .sheets()
            .iter()
            .position(|entry| entry.id() == sheet)?;
        u32::try_from(at + 1).ok()
    }

    fn sheet_named(&mut self, name: &str) -> Option<SheetId> {
        // As a reference in a formula finds it: `=SHEET("MÄRZ")` is the sheet März.
        SnapshotCatalog::new(self.view.inputs).sheet_named(name)
    }

    fn sheet_name(&mut self, sheet: SheetId) -> Option<String> {
        let entry = self
            .view
            .inputs
            .sheets()
            .iter()
            .find(|entry| entry.id() == sheet)?;
        String::from_utf16(entry.name().text().utf16_code_units()).ok()
    }

    fn workbook_name(&mut self) -> Option<String> {
        self.view
            .inputs
            .definitions()
            .workbook_name()
            .map(str::to_owned)
    }

    fn sheet_count(&mut self) -> Option<u32> {
        u32::try_from(self.view.inputs.sheets().len()).ok()
    }

    /// The last row of `sheet` that holds an input, an array formula's or a spill's cell, an
    /// unloaded cell or a pivot table, or that the host's formatting reaches; 0 when none does.
    fn last_used_row(&mut self, sheet: SheetId) -> Option<u32> {
        let tried = self.tried.filter(|_| self.entered);
        let cleared = |row, column| {
            tried.is_some_and(|tried| {
                CellKey::new(sheet, row, column).is_ok_and(|at| tried.get(&at).is_some_and(CalcValue::is_empty))
            })
        };
        let filled = tried.into_iter().flatten().filter(|(at, value)| at.sheet() == sheet && !value.is_empty());
        let mut last = filled.map(|(at, _)| at.row()).max().unwrap_or(0);
        for page in self.view.inputs.pages(sheet)? {
            if page.last_row() > last
                && let Some((row, _, _)) = page.iter().filter(|(row, column, _)| !cleared(*row, *column)).last()
            {
                last = last.max(row);
            }
        }
        let full = GridArea::full_sheet(sheet);
        let definitions = self.view.inputs.definitions();
        let arrays = legacy_arrays(definitions, full).map(|array| array.area().last().row());
        let inputs = self.tried_input_cells().filter(|at| at.sheet() == sheet).map(CellKey::row);
        let unloaded = definitions.unloaded_in(full).map(|(at, _)| at.row());
        let spills = self
            .view
            .state
            .spills()
            .chain(self.view.state.cached_arrays())
            .filter(|spill| spill.anchor().sheet() == sheet)
            .map(|spill| spill.area().last().row());
        // A list this recalculation has filled counts already (Excel 16.0.20729, engine cases ms-dbedit-growing and
        // -last).
        let filled = self.view.spills.iter().filter(|spill| spill.anchor().sheet() == sheet).map(|spill| spill.area().last().row());
        let pivots = definitions
            .pivots()
            .tables()
            .filter(|table| table.area.sheet() == sheet)
            .map(|table| table.area.last().row());
        let formatted = self.view.workbook_facts.and_then(|facts| facts.last_formatted_row(sheet));
        arrays.chain(inputs).chain(unloaded).chain(spills).chain(filled).chain(pivots).chain(formatted).chain([last]).max()
    }

    fn workbook_facts(&mut self) -> Option<std::sync::Arc<dyn calc_fml::WorkbookFacts>> {
        self.view.workbook_facts.cloned()
    }
}

/// Reports the cells of indexes `from..to`, which hold no input: blank, except those `overlays`
/// holds.
fn gap(
    from: u64,
    to: u64,
    overlays: &BTreeMap<u64, Overlay<'_>>,
    sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let mut at = from;
    for (&index, overlay) in overlays.range(from..to) {
        if index > at {
            sink(CellRun::Blank(index - at))?;
        }
        match overlay {
            Overlay::Value(value) => sink(CellRun::Values(std::slice::from_ref(*value)))?,
            Overlay::Missing => sink(CellRun::Missing(1))?,
            Overlay::Blank => sink(CellRun::Blank(1))?,
        }
        at = index + 1;
    }
    if to > at {
        sink(CellRun::Blank(to - at))?;
    }
    ControlFlow::Continue(())
}

/// The value of a literal input; `None` for a formula, whose value is its result.
fn literal_value(input: &CellInput) -> Option<CalcValue> {
    match input {
        CellInput::Number(number) => Some(CalcValue::number(number.get())),
        CellInput::Text(text) => Some(CalcValue::text(text.text().clone())),
        CellInput::Logical(logical) => Some(CalcValue::logical(*logical)),
        CellInput::Error(code) => Some(CalcValue::error(*code)),
        CellInput::Formula(_) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ObservationVersion {
    view: crate::contract::ReadViewId,
    epoch: u64,
}

impl ObservationVersion {
    pub(crate) fn of(state: &EngineState) -> Self {
        Self {
            view: state.result_view(),
            epoch: state.contract.epoch(),
        }
    }
}

/// One materialized observation cut per recalculation. Staging and early publication track
/// the changed nodes. Running callbacks keep their own immutable cut across suspension.
#[derive(Debug, Default)]
struct ObservationSnapshots {
    snapshot: Option<Arc<BoundarySnapshot>>,
    view: Option<ObservationVersion>,
    changed: BTreeSet<NodeId>,
}

impl ObservationSnapshots {
    fn capture(
        &mut self,
        state: &EngineState,
        inputs: &ModelRoot,
        progress: &Progress,
        spills: &SpillIndex,
    ) -> Arc<BoundarySnapshot> {
        let version = ObservationVersion::of(state);
        if self.view != Some(version) {
            self.changed.clear();
            self.view = Some(version);
            let snapshot = Arc::new(CachedReadLease::snapshot(
                state,
                inputs,
                progress,
                spills,
                None,
                None,
                &BTreeSet::new(),
            ));
            self.snapshot = Some(snapshot.clone());
            return snapshot;
        }
        let snapshot = self.snapshot.as_mut().expect("a materialized observation cut");
        if !self.changed.is_empty() || snapshot.view != version.view {
            let snapshot = Arc::make_mut(snapshot);
            snapshot.view = version.view;
            for node in std::mem::take(&mut self.changed) {
                let Some(record) = state.node(node) else {
                    continue;
                };
                let at = record.anchor();
                snapshot.entries.remove(&at);
                snapshot.spills.remove(at);
                snapshot.refused.remove(&at);
                if matches!(inputs.cell(at), Some(CellInput::Formula(_))) {
                    snapshot.add_published(state, inputs, node, at);
                }
                if cache_refused(state, inputs, node, at) {
                    snapshot.refused.insert(at);
                }
                if let Some(result) = progress.staged(node) {
                    snapshot.add_staged(inputs, spills, node, at, result);
                }
                if snapshot.entries.contains_key(&at) || snapshot.refused.contains(&at) {
                    snapshot.provisional.remove(&at);
                } else {
                    snapshot.provisional.insert(at);
                }
                if snapshot.entries.get(&at).is_some_and(|entry| entry.external) {
                    snapshot.external_entries.insert(at);
                } else {
                    snapshot.external_entries.remove(&at);
                }
            }
        }
        snapshot.clone()
    }
}

fn cache_refused(state: &EngineState, inputs: &ModelRoot, node: NodeId, at: CellKey) -> bool {
    !matches!(inputs.cell(at), Some(CellInput::Formula(_)))
        || (!state.entered.contains(&node)
            && matches!(state.result(at), Some(FormulaResult::NotModeled { .. }))
            && state.permitted_cache(at).is_none())
}

/// The immutable model and result view owned by an active worksheet callback.
/// The read certificate records the frontier and lineage observed through this lease.
#[derive(Clone)]
pub struct CachedReadLease(std::sync::Arc<CachedReadView>);
#[derive(Debug)]
struct CachedReadView {
    linked_workbooks: std::sync::Arc<crate::linked::LinkedWorkbooks>,
    id: u64,
    model: std::sync::Arc<ModelRoot>,
    cache: Arc<BoundarySnapshot>,
    inputs: u64,
    progress: Progress,
    spills: SpillIndex,
}
impl std::fmt::Debug for CachedReadLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedReadLease")
            .field("id", &self.0.id)
            .field("model", &self.0.model.revision())
            .field("results", &self.0.cache.view)
            .finish()
    }
}
impl PartialEq for CachedReadLease {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}
impl Eq for CachedReadLease {}
impl std::hash::Hash for CachedReadLease {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.0.id, state)
    }
}
impl CachedReadLease {
    /// Return the identity of the cached view.
    pub fn id(&self) -> u64 {
        self.0.id
    }
    /// Return the model, results and input versions of the cached view.
    pub fn frontier(&self) -> crate::contract::ObservationFrontier {
        crate::contract::ObservationFrontier {
            model: self.0.model.revision(),
            results: self.0.cache.view,
            inputs: self.0.inputs,
        }
    }
    pub(crate) fn capture(
        state: &EngineState,
        inputs: &ModelRoot,
        linked_workbooks: std::sync::Arc<crate::linked::LinkedWorkbooks>,
        progress: &Progress,
        spills: &SpillIndex,
        inputs_cut: u64,
        range_caller: Option<NodeId>,
        iterates: Option<(&crate::recalc::Sweep, NodeId)>,
        excluded: &BTreeSet<NodeId>,
    ) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT
            .fetch_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |n| n.checked_add(1),
            )
            .expect("observation view identity exhausted");
        let cache = if range_caller.is_none() && iterates.is_none() && excluded.is_empty() {
            progress
                .observations
                .lock()
                .unwrap()
                .capture(state, inputs, progress, spills)
        } else {
            Arc::new(Self::snapshot(
                state,
                inputs,
                progress,
                spills,
                range_caller,
                iterates,
                excluded,
            ))
        };
        Self(Arc::new(CachedReadView {
            linked_workbooks,
            id,
            model: inputs.pin(),
            cache,
            inputs: inputs_cut,
            progress: Progress::new(0),
            spills: SpillIndex::default(),
        }))
    }

    fn snapshot(
        state: &EngineState,
        inputs: &ModelRoot,
        progress: &Progress,
        spills: &SpillIndex,
        range_caller: Option<NodeId>,
        iterates: Option<(&crate::recalc::Sweep, NodeId)>,
        excluded: &BTreeSet<NodeId>,
    ) -> BoundarySnapshot {
        #[cfg(test)]
        OBSERVATION_SNAPSHOTS.with(|count| count.set(count.get() + 1));
        let mut cache = BoundarySnapshot::capture_all(state, inputs);
        cache.refused = state
            .nodes()
            .filter_map(|node| {
                let at = node.anchor();
                cache_refused(state, inputs, node.id(), at).then_some(at)
            })
            .collect();
        // An iterative callback observes the current sweep's scalar values,
        // including its own seed before its first evaluation.
        let reads_start = |node| {
            iterates.is_some_and(|(sweep, reader)| {
                let at = |node| crate::recalc::live_anchor(state, node);
                sweep.contains(node) && sweep.reads_start(at(node), at(reader))
            })
        };
        for (node, value) in iterates.into_iter().flat_map(|(sweep, _)| sweep.iter()) {
            let value = if reads_start(node) { &value.start } else { &value.now };
            let Some(record) = state.node(node) else {
                continue;
            };
            let at = record.anchor();
            let nonscalar = value
                .as_ref()
                .is_some_and(|value| value.as_array().is_some())
                || inputs
                    .definitions()
                    .array(at)
                    .is_some_and(|array| array.area().cell_count() > 1)
                || state
                    .spills
                    .get(at)
                    .is_some_and(|spill| spill.area().cell_count() > 1)
                || state
                    .cached_arrays
                    .get(at)
                    .is_some_and(|spill| spill.area().cell_count() > 1);
            if nonscalar {
                cache.entries.remove(&at);
                cache.spills.remove(at);
                cache.refused.insert(at);
                continue;
            }
            let Some(value) = value else {
                cache.entries.remove(&at);
                cache.refused.insert(at);
                continue;
            };
            if let Some(entry) = cache.entries.get_mut(&at) {
                entry.value = value.clone();
                entry.dirty = false;
            } else {
                cache.entries.insert(
                    at,
                    BoundaryValue {
                        node,
                        value: value.clone(),
                        dirty: false,
                        imported: false,
                        external: false,
                        source: None,
                        extent: None,
                    },
                );
            }
        }
        for (node, result) in progress.staged_results() {
            if reads_start(node) {
                continue;
            }
            let Some(record) = state.node(node) else {
                continue;
            };
            let at = record.anchor();
            cache.add_staged(inputs, spills, node, at, result);
        }
        for node in excluded {
            if let Some(record) = state.node(*node) {
                cache.entries.remove(&record.anchor());
                cache.spills.remove(record.anchor());
                cache.refused.remove(&record.anchor());
            }
        }
        if let Some(caller) = range_caller {
            let excluded = crate::recalc::dirty_closure(state, inputs, [caller].into(), &|node| {
                crate::recalc::published_areas(state, inputs, node)
            });
            // P01's reversed scalar areas expose Empty even with a warm held cache.
            // Array images retain their measured child values (P05), and excluded
            // producers in a narrow command retain their ordinary boundary caches.
            cache.entries.retain(|at, value| {
                let pending =
                    progress.is_scheduled(value.node) && !progress.is_evaluated(value.node);
                let scalar = value.extent.is_none_or(|extent| extent.cell_count() == 1)
                    && inputs.definitions().array(*at).is_none();
                !pending || !scalar || excluded.members().binary_search(&value.node).is_ok()
            });
        }
        cache.provisional = state
            .nodes()
            .map(|node| node.anchor())
            .filter(|at| !cache.entries.contains_key(at) && !cache.refused.contains(at))
            .collect();
        cache.external_entries = cache
            .entries
            .iter()
            .filter_map(|(at, entry)| entry.external.then_some(*at))
            .collect();
        cache
    }

    pub(crate) fn view<'a>(
        &'a self,
        state: &'a EngineState,
        facts: Option<&'a std::sync::Arc<dyn calc_fml::WorkbookFacts>>,
    ) -> RecalcView<'a> {
        RecalcView {
            linked_workbooks: &self.0.linked_workbooks,
            cached_observation: true,
            displayed_values: false,
            caller: None,
            scope: None,
            range_refused: None,
            boundary: None,
            boundary_caches: Some(&self.0.cache),
            boundary_used: None,
            workbook_facts: facts,
            inputs: &self.0.model,
            state,
            progress: &self.0.progress,
            spills: &self.0.spills,
            iterates: None,
            sought: None,
            kept: None,
            own_cells: None,
        }
    }
    pub(crate) fn observation(
        &self,
        request: calc_fml::ReadRequest,
        region: GridArea,
    ) -> crate::contract::CachedObservation {
        crate::contract::CachedObservation {
            view: crate::contract::ObservationView {
                id: self.id(),
                frontier: self.frontier(),
            },
            request,
            region,
            external_cache: self
                .0
                .model
                .definitions()
                .external_sheet(region.sheet())
                .is_some_and(|held| {
                    let source =
                        self.0
                            .model
                            .definitions()
                            .external_books()
                            .find_map(|(number, book)| {
                                book.sheets
                                    .iter()
                                    .any(|sheet| sheet.id == held.id)
                                    .then(|| self.0.linked_workbooks.get(&number))
                                    .flatten()
                            });
                    source.is_none_or(|source| {
                        source.sheet(&held.name).is_some_and(|sheet| {
                            !sheet.blank_proven
                                || sheet
                                    .cells
                                    .range(
                                        (region.first().row(), region.first().column())
                                            ..=(region.last().row(), region.last().column()),
                                    )
                                    .any(|(&(row, column), value)| {
                                        value.is_none()
                                            && row >= region.first().row()
                                            && column >= region.first().column()
                                            && column <= region.last().column()
                                    })
                        })
                    })
                })
                || self.0.cache.external_entries.iter().any(|at| {
                    region.contains(*at)
                        || self.0.cache.entries[at]
                            .extent
                            .is_some_and(|extent| extent.intersection(region).is_some())
                }),
            lineage: self.0.cache.taken_span(region),
            provisional: self
                .0
                .cache
                .provisional
                .range(region.first()..=region.last())
                .any(|at| region.contains(*at)),
        }
    }
}
