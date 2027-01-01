//! The OneCalc application controller: a session of named sheets, typed inputs and one formula,
//! calculated through calc-fml and calc-func alone.

use crate::fixture::{Fixture, Read, SessionFacts, TracingReader};
use calc_fml::reference::{BindError, FormulaAnchor, ReferenceNotation, ReferenceShape};
use calc_fml::syntax::SyntaxDiagnostic;
use calc_fml::{
    CalcEnvironment, CompileError, EvalContinuation, EvalFault, EvalFrame, EvalScratch, EvalStep,
    FormulaEvaluationContext, FormulaForm, PlanCache, ReferenceCatalog, bind_references,
    compile_with_functions, evaluate, instantiate, parse_formula,
};
use calc_func::value::{
    CalcValue, CellKey, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, NumericMode, SheetId,
    WorksheetErrorCode,
};

/// A typed input: the value one cell holds. Only values a worksheet cell can hold are
/// constructed: a finite number, text within Excel's length limit, a logical, a worksheet error,
/// or a blank.
#[derive(Clone, Debug, PartialEq)]
pub struct InputValue {
    value: CalcValue,
}

impl InputValue {
    /// A number input. Excel's typed cell writes (Value2) flush `-0.0` and subnormal numbers of
    /// either sign to `+0.0` (`NUM.SUBNORMAL.CELL-WRITE`, `NUM.NEGZERO.CELL`, dc-0610x). Only
    /// non-finite IEEE values (`NaN`, `+inf`, `-inf`) are refused.
    pub fn number(value: f64) -> Result<InputValue, InputError> {
        if !value.is_finite() {
            return Err(InputError::NumberNotHeld { value });
        }
        let value = if value == 0.0 || value.is_subnormal() {
            0.0
        } else {
            value
        };
        Ok(InputValue {
            value: CalcValue::number(value),
        })
    }

    /// A text input, refused when it is longer than Excel's limit of 32,767 UTF-16 code units
    /// rather than cut to it.
    pub fn text(text: &str) -> Result<InputValue, InputError> {
        Self::text_units(text.encode_utf16().collect())
    }

    /// [`InputValue::text`] for text that may hold an unpaired surrogate.
    pub fn excel_text(text: ExcelText) -> Result<InputValue, InputError> {
        Self::text_units(text.utf16_code_units().to_vec())
    }

    pub(crate) fn text_units(units: Vec<u16>) -> Result<InputValue, InputError> {
        if units.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return Err(InputError::TextTooLong { units: units.len() });
        }
        Ok(InputValue {
            value: CalcValue::text(ExcelText::from_utf16_code_units(units)),
        })
    }

    pub fn logical(value: bool) -> InputValue {
        InputValue {
            value: CalcValue::logical(value),
        }
    }

    pub fn error(code: WorksheetErrorCode) -> InputValue {
        InputValue {
            value: CalcValue::error(code),
        }
    }

    /// A blank cell: one that exists and holds nothing, unlike a cell with no input, which the
    /// session cannot supply.
    pub fn blank() -> InputValue {
        InputValue {
            value: CalcValue::empty(),
        }
    }

    /// The value the cell holds.
    pub fn value(&self) -> &CalcValue {
        &self.value
    }
}

/// Why a sheet was not added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetError {
    /// The session already has a sheet of this name; names match regardless of case.
    Duplicate { name: String },
    /// Excel does not accept this sheet name: it is blank, longer than 31 characters, holds one
    /// of `: \ / ? * [ ]`, begins or ends with an apostrophe, or is `History` (Microsoft's
    /// documented rules for renaming a worksheet; counted in UTF-16 code units).
    InvalidName { name: String },
}

/// Why an input or the formula cell was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum InputError {
    /// The address is not one cell reference: a range, a name, a number, malformed text or a
    /// reference whose sheet was deleted (`#REF!A1`).
    NotACell { address: String },
    /// calc-fml's binder refused the address: a sheet the session does not have, or a cell
    /// outside the grid.
    Address { address: String, error: BindError },
    /// The cell is the formula's own cell, which holds the formula and so no input.
    FormulaCell { cell: CellKey },
    /// A number no worksheet cell holds: NaN or an infinity.
    NumberNotHeld { value: f64 },
    /// Text longer than Excel's 32,767 UTF-16 code units.
    TextTooLong { units: usize },
}

/// Why a calculation produced no value, or the first thing that stopped it.
#[derive(Clone, Debug, PartialEq)]
pub enum Diagnostic {
    /// A user function returned #VALUE! with this execution diagnostic.
    UserFunction(String),
    /// The parser refused the formula text; each diagnostic has its span in UTF-16 code units.
    Syntax(SyntaxDiagnostic),
    /// The formula parsed but did not compile: a reference binding refused (an unknown sheet, a
    /// cell outside the grid), syntax not compiled yet, an unknown function, an arity the entry
    /// does not admit, or a number literal whose value is not modelled. Each carries its span.
    Compile(CompileError),
    /// The evaluation stopped without a value: a cell with no input, a calc-func fault, or another
    /// typed refusal of calc-fml's evaluator.
    Eval(EvalFault),
}

/// What one calculation of the session's formula gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Calculation {
    /// The formula's value, which may be a worksheet error such as `#DIV/0!`; `None` when the
    /// diagnostics stopped the calculation.
    pub result: Option<CalcValue>,
    /// Every syntax diagnostic of a formula the parser refused, or the one compile error or
    /// evaluation fault that stopped it; empty when `result` holds the value.
    pub diagnostics: Vec<Diagnostic>,
    /// The areas the evaluation asked the session's reader for, in order, with what it returned.
    pub reads: Vec<Read>,
}

/// The options a session keeps beside its formula: what the file format has no place for.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SessionOptions {
    /// The locale profile's culture name (`en-US`).
    pub locale: String,
    /// The number format text the result is shown with, in the locale's separators.
    pub number_format: String,
    /// Whether serial dates count from 1904 rather than 1900 (the workbook's `date1904`).
    #[serde(default)]
    pub date_1904: bool,
}

impl Default for SessionOptions {
    fn default() -> Self {
        SessionOptions {
            locale: "en-US".to_owned(),
            number_format: "General".to_owned(),
            date_1904: false,
        }
    }
}

impl SessionOptions {
    /// The locales a session offers.
    pub const LOCALES: [&'static str; 5] = ["en-US", "en-GB", "en-ZA", "de-DE", "fr-FR"];
}

/// An add-in a session lists: its kind (`xll`, `xlam`, `bas`), its path as the person chose it and
/// the SHA-256 of its file when it was listed. A session file lists add-ins; it never loads one.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AddinRef {
    pub kind: String,
    pub path: String,
    pub hash: String,
}

/// Where an add-in's asynchronous returns arrive from, for a host that gives the session
/// continuations: a registered function that answers later (a native async call, a thread-safe call
/// on the host's pool) suspends the evaluation, and the owner of the session waits for the return.
/// The session keeps the evaluation as it was and resumes it with the value. A session with no such
/// owner (the browsers') calls every function to its end, as before.
pub trait ExternalReturns: std::fmt::Debug {
    /// A calculation starts: waits are counted from here.
    fn begin(&mut self) {}

    /// Waits for the return of `request`, giving the platform its turns meanwhile, or says why it
    /// did not come (the add-in never returned, its return failed).
    fn await_return(&mut self, request: u64) -> Result<CalcValue, String>;

    /// A call that runs on the add-ins' pool is not done: gives the platform a turn, then the
    /// evaluation tries it again. An error says the call took too long.
    fn idle(&mut self) -> Result<(), String>;
}

/// The OneCalc application controller: named sheets, typed inputs, one formula and the cell it
/// is entered in, and the caller-owned state calc-fml compiles and evaluates with (a plan cache
/// and evaluation scratch). It holds no dependency graph and no recalculation engine.
#[derive(Debug)]
pub struct Session {
    fixture: Fixture,
    functions: calc_fml::CallableTable,
    references: std::rc::Rc<calc_fml::reference::ReferenceTracker>,
    formula: String,
    formula_cell: CellKey,
    plans: PlanCache,
    /// The plans of the texts calculated before, with the cell each was written for. Whatever a text is
    /// bound against (sheets, names, functions, the form) clears it.
    compiled: std::collections::HashMap<String, (CellKey, std::sync::Arc<calc_fml::CompiledPlan>)>,
    scratch: EvalScratch,
    /// The calculation environment: the date system, the locale profile and the clock the date,
    /// time and number-format functions read. None until set, which refuses those functions.
    environment: Option<CalcEnvironment>,
    /// The mode every calculation runs under: the default, or a processor's model
    /// ([`Session::set_processor`]). calc-func has no Exact implementation.
    numeric: NumericMode,
    /// The form the formula is entered in: dynamic-array, as Excel 365 enters a formula, unless
    /// set otherwise.
    form: FormulaForm,
    /// Whether the legacy form is a plain formula read from a file (no `{=...}` array braces).
    plain: bool,
    options: SessionOptions,
    addins: Vec<AddinRef>,
    /// The Formatting panel's style and the Conditional Formatting panel's rules: the look of the
    /// result, kept in the session file as ordinary cell formats and conditional formats
    /// (dc-0f1k.20).
    look: (crate::cf::CellStyle, Vec<crate::cf::CfRuleSpec>),
    /// Source of the successfully loaded standard modules. Desktop publishes their
    /// functions with its add-ins, while a local session owns its callable table.
    module_sources: Vec<(String, String)>,
    /// The typed module owned by a local session.
    vba_module: Option<calc_fml::CallableTable>,
    /// The VBA project the session's file carries (an .xlsm session), compiled.
    pub(crate) project: Option<SessionProject>,
    /// The macro security level in force (dc-15dk): the host sets what the person stored, or Enable
    /// all pinned by `--trust-macros` or `DNACALC_TRUST_ALL_MACROS=1`; a replacement session keeps it.
    macro_policy: calc_macro_security::MacroPolicy,
    /// The table of functions the session's owner published. Local VBA functions are composed
    /// with this table in the session's callable registry.
    published: calc_fml::CallableTable,
    /// The owner that delivers asynchronous returns; with one, evaluation runs as a continuation.
    returns: Option<Box<dyn ExternalReturns>>,
    /// The RTD inputs the session admitted and the topics its formula reads (see `rtd.rs`).
    rtd: crate::rtd::SessionRtd,
    /// Changes whenever the table of registered functions is replaced (a counter shared by all
    /// sessions, so a replacement session never repeats a version a surface has seen).
    functions_version: u64,
    /// Set while [`Session::calculate_text_traced`] runs: the evaluation compiles a traced plan
    /// and records each node as it runs (dc-wupc4).
    tracing: bool,
    /// The nodes the last traced evaluation ran, and those it skipped.
    traced: Option<calc_fml::RecordedNodes>,
    /// The random stream RAND and related functions draw from; none in a default session, where
    /// they are typed not-modelled.
    random: Option<RandomStream>,
}

/// The session's random stream, held so the session can still be printed.
struct RandomStream(Box<dyn calc_fml::RandomSource>);

impl std::fmt::Debug for RandomStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RandomStream")
    }
}

/// The next version of a table of registered functions.
fn next_functions_version() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// How many texts a session keeps the plans of.
const COMPILED_TEXTS: usize = 256;

/// Sheet names Excel reserves; matched regardless of case.
const RESERVED_SHEET_NAMES: [&str; 1] = ["History"];

/// The longest sheet name Excel accepts, in UTF-16 code units.
const MAX_SHEET_NAME_UNITS: usize = 31;

/// Characters Excel does not accept in a sheet name.
const SHEET_NAME_FORBIDDEN: [char; 7] = [':', '\\', '/', '?', '*', '[', ']'];

impl Session {
    /// A session with one sheet, `first_sheet`, an empty formula entered in its cell A1, and no
    /// inputs.
    pub fn new(first_sheet: &str) -> Result<Session, SheetError> {
        let mut fixture = Fixture::default();
        check_sheet_name(&fixture, first_sheet)?;
        let sheet = fixture.add_sheet(first_sheet);
        Ok(Session {
            fixture,
            functions: calc_fml::CallableTable::new(),
            references: calc_fml::reference::ReferenceTracker::new(),
            formula: String::new(),
            formula_cell: CellKey::new(sheet, 1, 1).expect("A1 is on the grid"),
            plans: PlanCache::new(),
            compiled: Default::default(),
            scratch: EvalScratch::new(),
            environment: None,
            numeric: calc_func::Processor::Default.numeric_mode().expect("the default is there on every machine"),
            form: FormulaForm::Dynamic,
            plain: false,
            options: SessionOptions::default(),
            look: Default::default(),
            addins: Vec::new(),
            module_sources: Vec::new(),
            vba_module: None,
            project: None,
            macro_policy: calc_macro_security::MacroPolicy::default(),
            published: calc_fml::CallableTable::new(),
            returns: None,
            rtd: Default::default(),
            functions_version: next_functions_version(),
            tracing: false,
            traced: None,
            random: None,
        })
    }

    /// Calculates as `processor` from the next calculation on.
    pub fn set_processor(&mut self, processor: calc_func::Processor) -> Result<(), calc_func::ProcessorUnavailable> {
        self.numeric = processor.numeric_mode()?;
        Ok(())
    }

    /// The processor the session calculates as, never [`calc_func::Processor::Default`].
    pub fn processor(&self) -> calc_func::Processor {
        calc_func::Processor::in_use(&self.numeric)
    }

    /// Gives the session the owner's capability to join or start RTD topics, and registers the
    /// built-in `RTD`, which reads through it. Without one (the browsers'), `RTD` and an
    /// add-in's `xlfRtd` are typed refusals.
    pub fn set_rtd_connector(&mut self, connector: std::rc::Rc<dyn calc_fml::RtdConnector>) {
        self.rtd.set_connector(connector);
        self.published.register_rtd();
        self.republish();
    }

    /// The handle the session's live table binds `name` to (a workbook-level registration): what
    /// a call of that function carries, which the RTD client keys its declarations by.
    pub fn bind_function(&self, name: &str) -> Option<calc_fml::CallableHandle> {
        self.functions.bind(None, name)
    }

    /// The session comes from a file, which names what `RTD` starts: nothing is started before [`Session::allow_rtd`],
    /// while the file's own macros may not do as much either.
    pub(crate) fn hold_rtd(&mut self) {
        self.rtd.hold();
    }

    /// The person allows the servers that this session's formula names.
    pub fn allow_rtd(&mut self) {
        self.rtd.allow();
    }

    /// The servers that the formula asked for in the last evaluation and did not get.
    pub fn held_rtd(&self) -> Vec<String> {
        self.rtd.held()
    }

    /// Whether the person gave the file all that they may do themselves: the level Unguarded, or its macros enabled.
    fn file_trusted(&self) -> bool {
        self.macro_policy.level() == calc_macro_security::MacroSecurity::Unguarded
            || self.project.as_ref().is_some_and(|project| {
                project.macros == MacroState::Enabled && project.vba_context.policy() == Some(calc_vba::policy::PolicyMode::Full)
            })
    }

    /// Whether the session has an RTD connector.
    pub fn has_rtd_connector(&self) -> bool {
        self.rtd.has_connector()
    }

    /// Admits an RTD value the owner received (a `RefreshData`) as `sequence` of the lease's
    /// connection. When it is accepted and the formula read that topic, the owner calculates again.
    pub fn update_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
        value: CalcValue,
    ) -> calc_fml::rtd::RtdDisposition {
        self.rtd.admit(topic, lease, sequence, value)
    }

    /// The connection of `topic` at `lease` ends (disconnected): its input is retired.
    pub fn retire_rtd(
        &mut self,
        topic: calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
    ) -> calc_fml::rtd::RtdDisposition {
        self.rtd.retire(topic, lease)
    }

    /// The topics (with their leases) the formula read in its last calculation.
    pub fn rtd_reads(&self) -> &[calc_fml::RtdRead] {
        self.rtd.reads()
    }

    /// The ids of the registered-function calls the formula's last calculation made, which the RTD
    /// client reconciles the connections it holds for the formula against.
    pub fn rtd_invocations(&self) -> &std::collections::BTreeSet<u64> {
        self.rtd.invocations()
    }

    /// Whether the formula's last calculation read `topic` at `lease`.
    pub fn reads_rtd(&self, topic: &calc_fml::TopicKey, lease: calc_fml::RtdLease) -> bool {
        self.rtd
            .reads()
            .iter()
            .any(|read| &read.topic == topic && read.lease == lease)
    }

    /// The connections the formula held before its last calculation and does not read now:
    /// the owner disconnects them (and then [`Session::retire_rtd`]s each), after the new formula
    /// has been calculated, as Excel connects the next topic before it disconnects the old one.
    pub fn take_unread_rtd(&mut self) -> Vec<(calc_fml::TopicKey, calc_fml::RtdLease)> {
        self.rtd.take_unread()
    }

    /// The values admitted since the last call, in admission order (the connections' first values
    /// included, admitted as the sequence the connector gave them).
    pub fn take_rtd_admissions(&mut self) -> Vec<crate::rtd::RtdAdmission> {
        self.rtd.take_admissions()
    }

    /// Takes the RTD connector out, for the session that replaces this one.
    pub fn rtd_connector_for_replacement(&self) -> Option<std::rc::Rc<dyn calc_fml::RtdConnector>> {
        self.rtd.connector()
    }

    /// Gives the session an owner of asynchronous returns, which makes every evaluation a
    /// continuation that waits on it (or takes it away again).
    pub fn set_external_returns(&mut self, returns: Option<Box<dyn ExternalReturns>>) {
        self.returns = returns;
    }

    /// Takes the owner of asynchronous returns out of the session, for the one that replaces it.
    pub fn take_external_returns(&mut self) -> Option<Box<dyn ExternalReturns>> {
        self.returns.take()
    }

    /// The options kept beside the formula.
    pub fn options(&self) -> &SessionOptions {
        &self.options
    }

    pub fn set_options(&mut self, options: SessionOptions) {
        self.options = options;
    }

    /// The add-ins the session lists.
    pub fn addins(&self) -> &[AddinRef] {
        &self.addins
    }

    pub fn set_addins(&mut self, addins: Vec<AddinRef>) {
        self.addins = addins;
    }

    /// The look of the result: the Formatting panel's style and the Conditional Formatting rules.
    pub fn look(&self) -> (&crate::cf::CellStyle, &[crate::cf::CfRuleSpec]) {
        (&self.look.0, &self.look.1)
    }

    pub fn set_look(&mut self, style: crate::cf::CellStyle, rules: Vec<crate::cf::CfRuleSpec>) {
        self.look = (style, rules);
    }

    /// Keep a desktop module only after compilation and publication succeeded.
    pub fn record_vba_module(&mut self, name: String, source: String) {
        if let Some(held) = self
            .module_sources
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            *held = (name, source);
        } else {
            self.module_sources.push((name, source));
        }
    }

    pub(crate) fn source_modules(&self) -> Vec<calc_doc::SourceModule<'_>> {
        self.module_sources
            .iter()
            .map(|(name, source)| calc_doc::SourceModule {
                name,
                kind: calc_doc::SourceModuleKind::Standard,
                source,
            })
            .collect()
    }

    /// Whether a VBA module is loaded.
    pub fn has_vba_module(&self) -> bool {
        !self.module_sources.is_empty()
    }

    pub fn has_published_vba_module(&self) -> bool {
        self.has_vba_module() && self.vba_module.is_none()
    }

    /// Adds a sheet named `name`.
    pub fn add_sheet(&mut self, name: &str) -> Result<SheetId, SheetError> {
        self.compiled.clear();
        check_sheet_name(&self.fixture, name)?;
        Ok(self.fixture.add_sheet(name))
    }

    /// The sheets, in the order they were added.
    pub fn sheets(&self) -> impl Iterator<Item = (&str, SheetId)> + '_ {
        self.fixture
            .sheets()
            .iter()
            .map(|(name, id)| (name.as_str(), *id))
    }

    pub fn sheet_name(&self, sheet: SheetId) -> Option<&str> {
        self.fixture.sheet_name(sheet)
    }

    /// The cell `address` names: one A1 cell reference, read by calc-fml's parser and binder as a
    /// reference in a formula entered in the formula cell would be, so an unqualified address
    /// names a cell of the formula cell's sheet and a qualified one (`Sheet2!B3`,
    /// `'Q2 Data'!B3`) a cell of the sheet it names.
    pub fn cell(&self, address: &str) -> Result<CellKey, InputError> {
        let not_a_cell = || InputError::NotACell {
            address: address.to_owned(),
        };
        let text = address.trim();
        if text.starts_with('=') {
            return Err(not_a_cell());
        }
        let tree = parse_formula(text);
        if !tree.diagnostics().is_empty() {
            return Err(not_a_cell());
        }
        let expression = tree.expression().ok_or_else(not_a_cell)?;
        let anchor = FormulaAnchor::new(self.formula_cell);
        let sites = bind_references(&tree, ReferenceNotation::A1, anchor, &self.fixture);
        let [site] = sites.as_slice() else {
            return Err(not_a_cell());
        };
        if site.span != expression.span() {
            return Err(not_a_cell());
        }
        let operand = site.binding.clone().map_err(|error| InputError::Address {
            address: address.to_owned(),
            error,
        })?;
        if !matches!(operand.shape, ReferenceShape::Cell(_)) {
            return Err(not_a_cell());
        }
        // A formula reads a sheet the workbook does not hold as #REF! (dc-s2nf4); an input
        // address naming one is still refused for that reason.
        if operand.sheet == calc_fml::reference::SheetTarget::Deleted
            && let Some((qualifier, _)) = text.rsplit_once('!')
            && !qualifier.eq_ignore_ascii_case("#REF")
        {
            let name = qualifier
                .strip_prefix('\'')
                .and_then(|q| q.strip_suffix('\''))
                .map_or_else(|| qualifier.to_owned(), |q| q.replace("''", "'"));
            return Err(InputError::Address {
                address: address.to_owned(),
                error: calc_fml::reference::BindError::UnknownSheet { name },
            });
        }
        let area = operand.instantiate(anchor).map_err(|_| not_a_cell())?;
        Ok(area.first())
    }

    /// The cell the formula is entered in: its sheet is the one unqualified references name, and
    /// relative references are offsets from it.
    pub fn formula_cell(&self) -> CellKey {
        self.formula_cell
    }

    /// Enters the formula in the cell `address` names, refused when that cell holds an input.
    pub fn set_formula_cell(&mut self, address: &str) -> Result<CellKey, InputError> {
        let cell = self.cell(address)?;
        if self.fixture.inputs().contains_key(&cell) {
            return Err(InputError::FormulaCell { cell });
        }
        self.formula_cell = cell;
        Ok(cell)
    }

    /// The calculation environment, when one is set.
    pub fn environment(&self) -> Option<CalcEnvironment> {
        self.environment
    }

    /// Sets the calculation environment the date, time and number-format functions read: the
    /// workbook's date system, the locale profile (separators, currency, date order) and the clock
    /// (`now`, a serial date number) NOW and TODAY return.
    pub fn set_environment(&mut self, environment: Option<CalcEnvironment>) {
        self.environment = environment;
    }

    /// The form the formula is entered in.
    pub fn form(&self) -> FormulaForm {
        self.form
    }

    /// Enters the formula in `form`: [`FormulaForm::Dynamic`] as Excel 365 enters a formula (a
    /// function of single values lifts over an array, and an array result is the result), or
    /// [`FormulaForm::Legacy`] as an older Excel does (implicit intersection, one value).
    pub fn set_form(&mut self, form: FormulaForm) {
        self.compiled.clear();
        self.form = form;
        self.plain = false;
    }

    /// Whether the formula is a plain formula of a file: the legacy form (implicit intersection)
    /// without array braces. A plain `<f>` in a file is this, not the dynamic form.
    pub fn is_plain(&self) -> bool {
        self.plain && self.form == FormulaForm::Legacy
    }

    /// Enters the formula as a plain legacy formula, as a file's plain `<f>` is read.
    pub fn set_plain_legacy(&mut self) {
        self.compiled.clear();
        self.form = FormulaForm::Legacy;
        self.plain = true;
    }

    pub fn formula(&self) -> &str {
        &self.formula
    }

    /// Sets the formula text, with or without its leading `=`.
    pub fn set_formula(&mut self, text: &str) {
        self.formula = text.to_owned();
    }

    /// Sets the input of the cell `address` names, replacing any it held, and returns the cell.
    /// The formula's own cell holds no input.
    pub fn set_input(&mut self, address: &str, value: InputValue) -> Result<CellKey, InputError> {
        let cell = self.cell(address)?;
        if cell == self.formula_cell {
            return Err(InputError::FormulaCell { cell });
        }
        self.fixture.inputs_mut().insert(cell, value);
        Ok(cell)
    }

    /// Sets the input of `cell`, replacing any it held. The formula's own cell holds no input.
    pub fn set_input_at(&mut self, cell: CellKey, value: InputValue) -> Result<(), InputError> {
        if cell == self.formula_cell {
            return Err(InputError::FormulaCell { cell });
        }
        self.fixture.inputs_mut().insert(cell, value);
        Ok(())
    }

    /// Removes the input of the cell `address` names and returns it; the cell then has no input.
    pub fn remove_input(&mut self, address: &str) -> Result<Option<InputValue>, InputError> {
        let cell = self.cell(address)?;
        Ok(self.fixture.inputs_mut().remove(&cell))
    }

    /// Every cell without an input is an empty cell from now on. Before, a formula that reads one is refused.
    pub fn leave_other_cells_empty(&mut self) {
        self.fixture.others_empty = true;
    }

    /// Defines a name of the workbook: `name` stands for the formula text `meaning`, such as `=Sheet2!$B$2`.
    pub fn define_name(&mut self, name: &str, meaning: &str) {
        self.compiled.clear();
        let meaning = meaning.strip_prefix('=').unwrap_or(meaning).to_owned();
        self.fixture.local_names.insert(calc_func::value::fold_defined_name(name), meaning);
    }

    /// Removes every input.
    pub fn clear_inputs(&mut self) {
        self.fixture.inputs_mut().clear();
    }

    pub fn input(&self, cell: CellKey) -> Option<&InputValue> {
        self.fixture.inputs().get(&cell)
    }

    /// The inputs, in row-major order by sheet.
    pub fn inputs(&self) -> impl Iterator<Item = (CellKey, &InputValue)> + '_ {
        self.fixture
            .inputs()
            .iter()
            .map(|(cell, value)| (*cell, value))
    }

    /// Publish a complete replacement. Plans retain no engine objects or old registrations.
    /// Local VBA stays callable beside the owner registrations when there is no name collision.
    pub fn set_user_functions(&mut self, functions: calc_fml::CallableTable) {
        self.published = functions;
        if self.rtd.has_connector() {
            self.published.register_rtd();
        }
        self.republish();
    }

    /// The owner's registrations before adding the session's own VBA functions.
    pub fn published_functions(&self) -> &calc_fml::CallableTable {
        &self.published
    }

    fn republish(&mut self) {
        let mut table = self.published.clone();
        if let Some(module) = &self.vba_module {
            // A name the owner takes keeps the owner's function.
            table.add_unclaimed_from(module);
        }
        if let Some(load) = self.project.as_ref().and_then(|p| p.load.as_ref()) {
            let functions = load.project.functions();
            for (provider, name) in functions.registrations() {
                if let Some(function) = functions
                    .bind(provider, name)
                    .and_then(|handle| functions.resolve(handle))
                {
                    // A name the owner's add-ins registered first keeps their function.
                    let _ = table.register_for(provider, name, std::rc::Rc::clone(function));
                }
            }
        }
        self.functions.replace(table);
        self.compiled.clear();
        self.functions_version = next_functions_version();
    }

    /// Takes the VBA project of the session's file (`vba`, as calc-doc read it) as the file named
    /// `file_name` (what `ThisWorkbook.Name` gives): CalcVBA reads and compiles it, its public
    /// functions are published beside the owner's, and `Workbook_Open` is raised. The project part
    /// stays with the session whatever happens, so a save writes it back: a project that does
    /// not read or compile (here) is still the file's, and the error says why it is not running.
    /// A failing `Workbook_Open` is reported in the result and the project stays loaded, as Excel
    /// keeps a workbook whose open handler failed.
    pub fn open_project(
        &mut self,
        vba: calc_doc::SessionVba,
        file_name: &str,
        zone: Option<u32>,
    ) -> Result<ProjectReport, String> {
        self.open_project_with_origin(
            vba,
            file_name,
            zone.map(crate::FileOrigin::Zone)
                .unwrap_or(crate::FileOrigin::Local),
        )
    }

    /// Open with the origin supplied by the native host; unknown origins require Unblock.
    pub fn open_project_with_origin(
        &mut self,
        vba: calc_doc::SessionVba,
        file_name: &str,
        origin: crate::FileOrigin,
    ) -> Result<ProjectReport, String> {
        let parsed = calc_vba::read_office_project(&vba.project);
        let macros = origin
            .block()
            .map_or(MacroState::Disabled, MacroState::Blocked);
        self.project = Some(SessionProject {
            vba,
            parsed: parsed.as_ref().ok().cloned(),
            file_name: file_name.to_owned(),
            load: None,
            macros,
            notice: None,
            vba_context: Default::default(),
            inputs_code_name: None,
        });
        self.republish();
        // Under the level Unguarded (or its pin) the project runs as the file opens, a marked one
        // too, with an information notice; a project that does not compile stays held.
        if let Some(policy) = self.macro_policy.runs_on_open() {
            let by = self.macro_policy.trust_source();
            return self.enable_macros_as(MacroEnable::Trusted { by, policy });
        }
        Ok(ProjectReport {
            functions: Vec::new(),
            notes: vec![format!(
                "{}",
                match macros {
                    MacroState::Blocked(block) => block.to_string(),
                    _ => "Macros are disabled for this file: its VBA project is held and saved with it, but nothing in it runs until you enable macros".to_owned(),
                }
            )],
        })
    }

    /// The macro security level in force (dc-15dk).
    pub fn macro_policy(&self) -> calc_macro_security::MacroPolicy {
        self.macro_policy
    }

    /// The host sets the level at start-up, from what the person stored or what is pinned.
    pub fn set_macro_policy(&mut self, policy: calc_macro_security::MacroPolicy) {
        self.macro_policy = policy;
    }

    /// The person chose a level in the page; refused while pinned.
    pub fn choose_macro_security(
        &mut self,
        level: calc_macro_security::MacroSecurity,
    ) -> Result<(), String> {
        self.macro_policy.choose(level)
    }

    /// Lets the held project run (the person enabled macros for this file): it is compiled and
    /// `Workbook_Open` is raised. A file with the Mark of the Web cannot be enabled this way; it is
    /// unblocked ([`MacroEnable::Unblock`]) or trusted.
    pub fn enable_macros(&mut self) -> Result<ProjectReport, String> {
        self.enable_macros_as(MacroEnable::Person)
    }

    /// [`Session::enable_macros`] for the person's Unblock and enable button, or for the level
    /// Unguarded (dc-15dk).
    pub fn enable_macros_as(&mut self, mode: MacroEnable) -> Result<ProjectReport, String> {
        let Some(held) = self.project.as_mut() else {
            return Err("the session has no VBA project".to_owned());
        };
        let blocked = match held.macros {
            MacroState::Blocked(block) => {
                if mode == MacroEnable::Person {
                    return Err(block.to_string());
                }
                Some(block)
            }
            MacroState::Enabled => return Ok(ProjectReport::default()),
            MacroState::Disabled => None,
        };
        let Some(project) = held.parsed.clone() else {
            let blob = &held.vba.project;
            return Err(calc_vba::read_office_project(blob)
                .err()
                .unwrap_or_else(|| "the project did not read".to_owned()));
        };
        // The project runs under the policy of what let it: the level Guarded gives Guarded, every
        // other route (the level Unguarded or its pins, the person's click) Full.
        held.vba_context = calc_vba::LoadContext::default().with_policy(match mode {
            MacroEnable::Trusted {
                policy: calc_macro_security::VbaPolicy::Guarded,
                ..
                // CalcVBA keeps `PolicyMode::Safe` until the post-vx1 rename (dc-8ovd).
            } => calc_vba::policy::PolicyMode::Safe,
            _ => calc_vba::policy::PolicyMode::Full,
        });
        let report = self.compile_project(&project)?;
        let held = self.project.as_mut().expect("a held project part");
        held.macros = MacroState::Enabled;
        held.notice = blocked.map(|block| {
            let source = block.origin_description();
            match mode {
                MacroEnable::Trusted { by, .. } => {
                    format!("{source}; its macros run because of {by}")
                }
                _ => format!("{source}; its macros run because you unblocked it"),
            }
        });
        let notes = self.raise_open();
        Ok(ProjectReport {
            notes: [report.notes, notes].concat(),
            ..report
        })
    }

    /// The audit log of the file's project, once it was let run.
    pub fn vba_audit(&self) -> Option<calc_vba::policy::AuditHandle> {
        self.project.as_ref().and_then(|held| held.vba_context.audit().cloned())
    }

    /// Compiles `project` as the session's held project (its part and name stay as they are).
    fn compile_project(
        &mut self,
        project: &calc_vba::OfficeProject,
    ) -> Result<ProjectReport, String> {
        let held = self.project.as_mut().expect("a held project part");
        // The policy wraps every host built for this load (CalcVBA's PolicyHost).
        let load = calc_vba::events::load_office_project(
            &held.vba_context,
            project,
            &held.file_name,
            calc_vba::DEFAULT_STEP_BUDGET,
            None,
            calc_vba::Profile::ValuesOnly,
        );
        let load = load?;
        let functions = load
            .project
            .functions()
            .registrations()
            .filter(|(provider, name)| provider.is_none() && !name.contains('.'))
            .map(|(_, name)| name.to_owned())
            .collect();
        let notes = load
            .undelivered
            .iter()
            .map(|handler| format!("{handler} is not delivered"))
            .collect();
        held.parsed = Some(project.clone());
        held.load = Some(std::rc::Rc::new(load));
        self.republish();
        Ok(ProjectReport { functions, notes })
    }

    fn raise_open(&mut self) -> Vec<String> {
        let Some(workbook) = self
            .project
            .as_ref()
            .and_then(|p| p.load.as_ref())
            .and_then(|load| load.workbook.as_ref())
        else {
            return Vec::new();
        };
        match workbook.open(&NoWorkbookReads, calc_vba::DEFAULT_STEP_BUDGET) {
            Ok(()) => Vec::new(),
            Err(why) => vec![format!("Workbook_Open: {why}")],
        }
    }

    /// Raises `Workbook_BeforeSave` for the enabled project before writing and returns its
    /// `Cancel` flag. The caller supplies Excel's `SaveAsUI` for the chosen save route.
    pub fn raise_before_save(&mut self, save_as_ui: bool) -> Result<bool, String> {
        self.confirm_before_save(save_as_ui, |_| false)
    }

    /// Ask the desktop whether to continue after an unhandled VBA runtime error.
    pub fn confirm_before_save(
        &mut self,
        save_as_ui: bool,
        confirm: impl FnOnce(&str) -> bool,
    ) -> Result<bool, String> {
        let Some(workbook) = self
            .project
            .as_ref()
            .filter(|p| p.macros == MacroState::Enabled)
            .and_then(|p| p.load.as_ref())
            .and_then(|load| load.workbook.as_ref())
        else {
            return Ok(false);
        };
        workbook
            .before_save_with_confirmation(
                save_as_ui,
                &NoWorkbookReads,
                calc_vba::DEFAULT_STEP_BUDGET,
                confirm,
            )
            .map_err(|why| format!("Workbook_BeforeSave: {why}"))
    }

    /// Sets the code of a module of the session's project (`name`, a standard module unless the
    /// project has a module of that name), recompiling the project. The project part saved
    /// next is the changed one. Module state starts again, as after an edit in the VBE;
    /// `Workbook_Open` is not raised again. A change that does not compile changes nothing.
    pub fn edit_project_module(&mut self, name: &str, code: &str) -> Result<ProjectReport, String> {
        if self
            .project
            .as_ref()
            .is_some_and(|p| p.macros != MacroState::Enabled)
        {
            return Err(
                "macros are not enabled for this file, so its project is not edited".to_owned(),
            );
        }
        let Some(parsed) = self.project.as_ref().and_then(|p| p.parsed.as_ref()) else {
            return Err("the session has no VBA project CalcVBA could read".to_owned());
        };
        let kind = parsed
            .modules()
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
            .map_or(calc_vba::OfficeModuleKind::Standard, |m| m.kind);
        let changed = parsed.with_module(name, kind, code)?;
        let blob = changed.to_blob()?;
        let previous = self
            .project
            .as_ref()
            .map(|p| (p.parsed.clone(), p.load.clone()));
        match self.compile_project(&changed) {
            Ok(report) => {
                self.project.as_mut().expect("held").vba.project = blob;
                Ok(report)
            }
            Err(why) => {
                let held = self.project.as_mut().expect("held");
                if let Some((parsed, load)) = previous {
                    held.parsed = parsed;
                    held.load = load;
                }
                self.republish();
                Err(why)
            }
        }
    }

    /// The session's VBA project, when its file carries one.
    pub fn project(&self) -> Option<&SessionProject> {
        self.project.as_ref()
    }

    /// Removes the session's VBA project and its functions; the file is then saved as .xlsx.
    pub fn remove_project(&mut self) {
        self.project = None;
        self.republish();
    }

    /// The version of the table of registered functions, which changes when it is replaced.
    pub fn functions_version(&self) -> u64 {
        self.functions_version
    }

    /// Reload the local VBA standard module beside the owner's published functions.
    /// Failed compilation or a duplicate registration preserves the previous registrations.
    pub fn load_vba_module(
        &mut self,
        name: &str,
        source: &str,
        max_steps: u64,
    ) -> Result<Vec<String>, String> {
        self.load_vba_module_in(&Default::default(), name, source, max_steps)
    }

    /// [`Self::load_vba_module`] under the policy of `context`.
    pub fn load_vba_module_in(
        &mut self,
        context: &calc_vba::LoadContext,
        name: &str,
        source: &str,
        max_steps: u64,
    ) -> Result<Vec<String>, String> {
        let functions = calc_vba::load_module_in(
            context,
            name,
            source,
            max_steps,
            None,
            calc_vba::Profile::ValuesOnly,
        )?;
        if let Some((_, name)) = functions
            .registrations()
            .find(|(provider, name)| self.published.contains_for(*provider, name))
        {
            return Err(format!("duplicate or empty user function: {name}"));
        }
        let names = functions.names().map(str::to_owned).collect();
        self.module_sources = vec![(name.to_owned(), source.to_owned())];
        self.vba_module = Some(functions);
        self.republish();
        Ok(names)
    }

    pub fn unload_vba_module(&mut self) {
        self.module_sources.clear();
        if self.vba_module.take().is_some() {
            self.republish();
        }
    }

    /// The callable user functions available to the current session.
    pub fn user_functions(&self) -> &calc_fml::CallableTable {
        &self.functions
    }

    /// The names of the callable user functions (add-in registrations and VBA), in table order.
    pub fn user_function_names(&self) -> Vec<String> {
        self.functions.names().map(str::to_owned).collect()
    }

    /// What the providers documented of the callable user functions, in name order.
    pub fn user_function_descriptors(&self) -> Vec<calc_fml::CallableDescriptor> {
        self.functions.descriptors().cloned().collect()
    }

    pub fn clear_user_functions(&mut self) {
        self.module_sources.clear();
        self.vba_module = None;
        self.set_user_functions(calc_fml::CallableTable::new());
    }
}

/// The VBA project a session's file carries: the project part as the file held it (or as an edit
/// changed it), which a save puts back, the project as CalcVBA read it, and the compiled project
/// its functions and workbook events run in (none when it did not read or compile here).
pub struct SessionProject {
    /// The part and code names a save writes back.
    pub vba: calc_doc::SessionVba,
    pub(crate) inputs_code_name: Option<String>,
    parsed: Option<calc_vba::OfficeProject>,
    /// The file name `ThisWorkbook.Name` gives.
    pub file_name: String,
    load: Option<std::rc::Rc<calc_vba::events::OfficeLoad>>,
    /// Whether the person (or the way the file was loaded) has let the project run.
    pub macros: MacroState,
    /// An information notice for a marked file whose project runs because it was unblocked or the
    /// macro security level trusts every file (dc-15dk).
    pub notice: Option<String>,
    /// The CalcVBA policy the project is compiled under once it runs (dc-10un); none until it
    /// does.
    vba_context: calc_vba::LoadContext,
}

/// Who enables a held project (dc-15dk).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroEnable {
    /// The person's Enable macros: refused for a file with the Mark of the Web.
    Person,
    /// The person's Unblock and enable, behind the page's warning.
    Unblock,
    /// The level Unguarded, or `--trust-macros` or `DNACALC_TRUST_ALL_MACROS=1` (`by` says which).
    Trusted {
        by: &'static str,
        policy: calc_macro_security::VbaPolicy,
    },
}

/// Whether a session file's VBA project may run, as in Excel's default: a file from the internet
/// or another computer (Mark of the Web, zone 3 or 4) is blocked until the person unblocks it or the
/// macro security level trusts every file; any other file opens with macros disabled until the
/// person enables them for that file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroState {
    /// The project compiled (or tried to) and its events run.
    Enabled,
    /// Held, not compiled, not run; [`Session::enable_macros`] lets it run.
    Disabled,
    /// Held until Unblock: marked, network or unverified origin.
    Blocked(crate::MacroBlock),
}

impl std::fmt::Debug for SessionProject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionProject")
            .field("file_name", &self.file_name)
            .field("bytes", &self.vba.project.len())
            .finish()
    }
}

impl SessionProject {
    /// The project's modules as CalcVBA read them (none when it could not read them).
    pub fn modules(&self) -> &[calc_vba::OfficeModule] {
        self.parsed.as_ref().map_or(&[], |p| p.modules())
    }
    /// Whether the project compiled and its functions are callable.
    pub fn is_running(&self) -> bool {
        self.load.is_some()
    }
    /// The project's portability on a host of `kind` (dc-8svfs.1), read from its source and
    /// references as DNA Calc's workbook badge reads it; nothing is compiled or run. An error says
    /// why the project or its report could not be read.
    pub fn portability(
        &self,
        kind: calc_vba::office::PortabilityHostKind,
    ) -> Result<calc_vba::office::PortabilityAnalysis, String> {
        match &self.parsed {
            Some(project) => project.portability_on(kind),
            None => Err(calc_vba::read_office_project(&self.vba.project)
                .err()
                .unwrap_or_else(|| "the project did not read".to_owned())),
        }
    }
}

/// What compiling a session's project gave: its worksheet functions (bare names), and what of its
/// events was not delivered or failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectReport {
    pub functions: Vec<String>,
    pub notes: Vec<String>,
}

/// The reads a project's workbook events get in OneCalc: none are modelled yet, so a read is a
/// refusal the event reports.
struct NoWorkbookReads;
impl calc_vba::events::EventReadContext for NoWorkbookReads {
    fn read_reference(&self, _: &calc_func::value::ReferenceLike) -> Result<CalcValue, String> {
        Err(
            "cell reads from a workbook event are not modelled in Formula Explorer (dc-0f1k.4)"
                .into(),
        )
    }
}

impl Session {
    /// Calculates the formula: parse, compile (the session's plan cache shares one plan per
    /// normal form), place at the formula cell, and evaluate over the session's inputs, recording
    /// every read.
    pub fn calculate(&mut self) -> Calculation {
        let formula = self.formula.clone();
        self.calculate_text(&formula)
    }

    /// [`Session::calculate`] for `formula` in place of the session's own: the same inputs, form,
    /// environment and functions. A part of a formula is evaluated this way (F9, the trace).
    pub fn calculate_text(&mut self, formula: &str) -> Calculation {
        self.calculate_text_from(formula, self.formula_cell, false)
    }

    /// Gives the session the random stream RAND and related functions draw from (a fixed one makes
    /// a volatile result reproducible); None takes it away.
    pub fn set_random_source(&mut self, source: Option<Box<dyn calc_fml::RandomSource>>) {
        self.random = source.map(RandomStream);
    }

    /// [`Session::calculate_text`] once, with each node of the formula recorded as the evaluator ran
    /// it: its span, kind and value, in run order, then the nodes it never ran (the untaken branch
    /// of IF). None when the formula did not compile (dc-wupc4).
    pub fn calculate_text_traced(
        &mut self,
        formula: &str,
    ) -> (Calculation, Option<calc_fml::RecordedNodes>) {
        self.tracing = true;
        self.traced = None;
        let calculation = self.calculate_text(formula);
        self.tracing = false;
        (calculation, self.traced.take())
    }

    pub(crate) fn with_trial<T>(
        &mut self,
        fixture: Fixture,
        at: CellKey,
        environment: CalcEnvironment,
        form: FormulaForm,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let old_fixture = std::mem::replace(&mut self.fixture, fixture);
        let old_cell = std::mem::replace(&mut self.formula_cell, at);
        let old_environment = self.environment.replace(environment);
        let old_plans = std::mem::replace(&mut self.plans, PlanCache::new());
        let old_compiled = std::mem::take(&mut self.compiled);
        let old_form = std::mem::replace(&mut self.form, form);
        let result = run(self);
        self.form = old_form;
        self.plans = old_plans;
        self.compiled = old_compiled;
        self.environment = old_environment;
        self.formula_cell = old_cell;
        self.fixture = old_fixture;
        result
    }

    pub(crate) fn calculate_trial(&mut self, formula: &str) -> Calculation {
        self.calculate_text_with_mode(
            formula,
            self.formula_cell,
            self.formula_cell,
            self.fixture.workbookless,
            true,
        )
    }

    /// [`Session::calculate_trial`] with each node recorded as the evaluator ran it, as
    /// [`Session::calculate_text_traced`] records the ordinary calculation: the answer and its
    /// steps come from this one trial-mode pass (fxi1 pick 7).
    pub(crate) fn calculate_trial_traced(
        &mut self,
        formula: &str,
        preview: bool,
    ) -> (Calculation, Option<calc_fml::RecordedNodes>) {
        self.tracing = true;
        self.traced = None;
        let calculation = if preview {
            self.preview_trial(formula)
        } else {
            self.calculate_trial(formula)
        };
        self.tracing = false;
        (calculation, self.traced.take())
    }

    pub(crate) fn preview_trial(&mut self, formula: &str) -> Calculation {
        let functions = std::mem::take(&mut self.functions);
        let result = self.calculate_trial(formula);
        self.functions = functions;
        result
    }

    /// [`Session::calculate_text`] for a formula written for the cell `origin` (an A1 address) and
    /// placed at the formula cell, as Excel places a conditional format's formula, written for the
    /// first cell of its range, at each cell of the range: a relative reference moves with it.
    pub fn calculate_relative(&mut self, formula: &str, origin: &str) -> Calculation {
        match self.cell(origin) {
            Ok(origin) => self.calculate_text_from(formula, origin, false),
            Err(_) => Calculation {
                result: None,
                diagnostics: Vec::new(),
                reads: Vec::new(),
            },
        }
    }

    fn calculate_text_from(
        &mut self,
        formula: &str,
        origin: CellKey,
        workbookless: bool,
    ) -> Calculation {
        self.calculate_text_with_mode(formula, origin, self.formula_cell, workbookless, false)
    }

    /// A conditional rule reads the underlying value at its own target cell.
    pub(crate) fn calculate_rule(
        &mut self,
        formula: &str,
        origin: CellKey,
        target: CellKey,
    ) -> Calculation {
        self.calculate_text_with_mode(formula, origin, target, false, true)
    }

    fn compile_text(
        &mut self,
        formula: &str,
        origin: CellKey,
    ) -> Result<std::sync::Arc<calc_fml::CompiledPlan>, Vec<Diagnostic>> {
        let tree = parse_formula(formula);
        if !tree.diagnostics().is_empty() {
            return Err(tree.diagnostics().iter().cloned().map(Diagnostic::Syntax).collect());
        }
        let anchor = FormulaAnchor::new(origin);
        let compiled = if self.tracing {
            calc_fml::compile_traced(&tree, ReferenceNotation::A1, anchor, &self.fixture, self.form, Some(&self.functions))
        } else {
            compile_with_functions(
                &tree,
                ReferenceNotation::A1,
                anchor,
                &self.fixture,
                &mut self.plans,
                self.form,
                &self.functions,
            )
        };
        compiled.map_err(|error| vec![Diagnostic::Compile(error)])
    }

    fn calculate_text_with_mode(
        &mut self,
        formula: &str,
        origin: CellKey,
        placement: CellKey,
        workbookless: bool,
        trial: bool,
    ) -> Calculation {
        let known = self.compiled.get(formula).filter(|(at, _)| !trial && !self.tracing && *at == origin);
        let plan = match known {
            Some((_, plan)) => plan.clone(),
            None => match self.compile_text(formula, origin) {
                Ok(plan) => {
                    if !trial && !self.tracing {
                        if self.compiled.len() >= COMPILED_TEXTS {
                            self.compiled.clear();
                        }
                        self.compiled.insert(formula.to_owned(), (origin, plan.clone()));
                    }
                    plan
                }
                Err(diagnostics) => return Calculation { result: None, diagnostics, reads: Vec::new() },
            },
        };
        let instance = instantiate(&plan, FormulaAnchor::new(placement));
        let mut reader = TracingReader::new(&self.fixture, placement);
        let mut facts = SessionFacts::new(&self.fixture, placement);
        // The session's sheets are the workbook context INDIRECT's text is bound in.
        let mut function_diagnostics = Vec::new();
        let references = self.references.pin();
        let recording = if trial { None } else { self.rtd.recording(self.file_trusted()) };
        let mut rtd_effects = calc_fml::UserFunctionEffects::default();
        let mut recorder = calc_fml::NodeRecorder::default();
        // The person's active sheet is the session's one sheet and what they have selected is the cell they are entering
        // the formula in: what VBA's ActiveSheet and Selection see (Excel gives a worksheet function the user's sheet and
        // selection, not its caller's; measured, dc-0f1k.12).
        let view = calc_func::UserView {
            active_sheet: self.formula_cell.sheet(),
            selection: self.formula_cell,
            areas: std::sync::Arc::from(Vec::new()),
            settings: None,
        };
        let mut services = FormulaEvaluationContext::new(
            &self.numeric,
            &mut reader,
            self.environment,
            Some(&mut facts),
            calc_fml::ReadRequest::DEPENDENCY,
        )
        .with_catalog(&self.fixture)
        .with_functions(&self.functions)
        .with_reference_handles(&*references)
        .with_function_diagnostics(&mut function_diagnostics)
        .with_user_function_effects(&mut rtd_effects);
        if self.tracing {
            services = services.observed_by(&mut recorder);
        }
        if let Some(random) = self.random.as_mut() {
            services = services.with_random(random.0.as_mut());
        }
        services = if workbookless {
            services.without_workbook()
        } else if !trial {
            services.with_user_view(&view)
        } else {
            services
        };
        if let Some(recording) = &recording {
            services = services
                .with_external_inputs(&self.rtd.ledger)
                .with_rtd_connector(recording);
        }
        let mut failure = None;
        let outcome = match self.returns.as_mut() {
            None => evaluate(EvalFrame::new(&instance, &mut self.scratch), &mut services),
            Some(returns) => {
                // A continuation: a call that answers later suspends the evaluation, the owner
                // waits for the return, and the evaluation resumes with it.
                returns.begin();
                let mut run = EvalContinuation::new(
                    &instance,
                    std::mem::replace(&mut self.scratch, EvalScratch::new()),
                );
                let outcome = loop {
                    match run.advance(&mut services, usize::MAX) {
                        EvalStep::Complete(outcome) => break outcome,
                        EvalStep::Suspended(_) => {
                            let Some((invocation, request)) = run.pending_external() else {
                                // A call on the add-ins' pool, which is polled until it is done.
                                if let Err(why) = returns.idle() {
                                    failure = Some(why);
                                    break Err(EvalFault::NotModelled {
                                        construct: "an add-in call that did not finish",
                                        owner: "dc-snz.23",
                                    });
                                }
                                continue;
                            };
                            match returns.await_return(request) {
                                Ok(value) => {
                                    if !run.accept_external(invocation, request, value) {
                                        break Err(EvalFault::NotModelled {
                                            construct: "an add-in return the evaluation did not wait for",
                                            owner: "dc-snz.23",
                                        });
                                    }
                                }
                                Err(why) => {
                                    failure = Some(why);
                                    break Err(EvalFault::NotModelled {
                                        construct: "an add-in return that failed or never came",
                                        owner: "dc-snz.23",
                                    });
                                }
                            }
                        }
                    }
                };
                self.scratch = run.into_scratch();
                outcome
            }
        };
        drop(services);
        if self.tracing {
            self.traced = Some(recorder.finish(&plan));
        }
        // The session's own formula is the one whose RTD reads are kept; a part evaluated for
        // F9 or the trace gives up what it connected.
        if recording.is_some() && formula != self.formula {
            self.rtd.finish_part();
        } else if recording.is_some() {
            let calls = rtd_effects
                .invocations()
                .iter()
                .map(|call| call.id)
                .collect();
            self.rtd
                .finish(rtd_effects.external_inputs().to_vec(), calls);
        }
        function_diagnostics.extend(failure);
        let reads = reader.into_reads();
        match outcome {
            Ok(value) => Calculation {
                result: Some(value),
                diagnostics: function_diagnostics
                    .into_iter()
                    .map(Diagnostic::UserFunction)
                    .collect(),
                reads,
            },
            Err(fault) => {
                let mut diagnostics: Vec<_> = function_diagnostics
                    .into_iter()
                    .map(Diagnostic::UserFunction)
                    .collect();
                diagnostics.push(Diagnostic::Eval(fault));
                Calculation {
                    result: None,
                    diagnostics,
                    reads,
                }
            }
        }
    }
}

/// Refuses a name Excel does not accept for a sheet, or one the session already has.
pub(crate) fn check_sheet_name(fixture: &Fixture, name: &str) -> Result<(), SheetError> {
    let invalid = name.trim().is_empty()
        || name.encode_utf16().count() > MAX_SHEET_NAME_UNITS
        || name.contains(SHEET_NAME_FORBIDDEN)
        || name.starts_with('\'')
        || name.ends_with('\'')
        || RESERVED_SHEET_NAMES
            .iter()
            .any(|reserved| reserved.eq_ignore_ascii_case(name));
    if invalid {
        return Err(SheetError::InvalidName {
            name: name.to_owned(),
        });
    }
    if fixture.sheet_named(name).is_some() {
        return Err(SheetError::Duplicate {
            name: name.to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod continuation_tests {
    use super::*;
    use calc_fml::{UserFunction, UserFunctionContext, UserFunctionInvocation, UserFunctionStep};
    use std::cell::Cell;
    use std::rc::Rc;

    /// A function that answers later: its invocation parks on request 7 until the owner delivers
    /// the return, then completes with the delivered value plus one.
    #[derive(Debug, Default)]
    struct Later;
    #[derive(Debug, Default)]
    struct LaterCall {
        started: bool,
    }
    impl UserFunctionInvocation for LaterCall {
        fn resume(
            &mut self,
            context: &mut dyn UserFunctionContext,
            _quantum: u64,
        ) -> Result<UserFunctionStep, String> {
            if !self.started {
                self.started = true;
                return Ok(UserFunctionStep::Awaiting { request: 7 });
            }
            match context.take_async_result(7) {
                Some(value) => Ok(UserFunctionStep::Complete(CalcValue::number(
                    value.as_number().unwrap_or(f64::NAN) + 1.,
                ))),
                None => Ok(UserFunctionStep::Awaiting { request: 7 }),
            }
        }
    }
    impl UserFunction for Later {
        fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
            Err("called to its end".into())
        }
        fn begin_call(
            &self,
            _arguments: &[CalcValue],
            _frame: calc_fml::UserInvocationFrame,
            _context: &mut dyn UserFunctionContext,
        ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
            Ok(Some(Box::new(LaterCall::default())))
        }
    }

    /// A function that runs on a pool: its invocation is not done for the first few resumptions.
    #[derive(Debug)]
    struct Pooled;
    #[derive(Debug, Default)]
    struct PooledCall {
        polls: u32,
    }
    impl UserFunctionInvocation for PooledCall {
        fn resume(
            &mut self,
            _: &mut dyn UserFunctionContext,
            _: u64,
        ) -> Result<UserFunctionStep, String> {
            self.polls += 1;
            Ok(if self.polls < 4 {
                UserFunctionStep::Suspended
            } else {
                UserFunctionStep::Complete(CalcValue::number(f64::from(self.polls)))
            })
        }
    }
    impl UserFunction for Pooled {
        fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
            Err("called to its end".into())
        }
        fn begin_call(
            &self,
            _: &[CalcValue],
            _: calc_fml::UserInvocationFrame,
            _: &mut dyn UserFunctionContext,
        ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
            Ok(Some(Box::new(PooledCall::default())))
        }
    }

    /// The owner the test gives the session: the return of request 7 is 41, and it counts its turns.
    #[derive(Debug)]
    struct Owner {
        turns: Rc<Cell<u32>>,
        returns: Rc<Cell<u32>>,
        fail_after: Option<u32>,
    }
    impl ExternalReturns for Owner {
        fn await_return(&mut self, request: u64) -> Result<CalcValue, String> {
            assert_eq!(request, 7);
            self.returns.set(self.returns.get() + 1);
            Ok(CalcValue::number(41.))
        }
        fn idle(&mut self) -> Result<(), String> {
            self.turns.set(self.turns.get() + 1);
            match self.fail_after {
                Some(limit) if self.turns.get() > limit => Err("took too long".into()),
                _ => Ok(()),
            }
        }
    }

    fn session(fail_after: Option<u32>) -> (Session, Rc<Cell<u32>>, Rc<Cell<u32>>) {
        let mut session = Session::new("Sheet1").unwrap();
        let mut table = calc_fml::CallableTable::new();
        table.register("Later", Rc::new(Later)).unwrap();
        table.register("Pooled", Rc::new(Pooled)).unwrap();
        session.set_user_functions(table);
        let (turns, returns) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        session.set_external_returns(Some(Box::new(Owner {
            turns: turns.clone(),
            returns: returns.clone(),
            fail_after,
        })));
        (session, turns, returns)
    }

    /// A call that answers later suspends the evaluation, the owner delivers the return, and the
    /// evaluation resumes with it; a call on the pool is polled until done. A session with no owner
    /// calls every function to its end, as the browsers' sessions do.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_session_with_an_owner_of_returns_runs_late_calls_as_continuations() {
        let (mut session, turns, returns) = session(None);
        session.set_formula("=Later()*2");
        let calculation = session.calculate();
        assert_eq!(calculation.result, Some(CalcValue::number(84.)));
        assert_eq!((returns.get(), turns.get()), (1, 0));
        session.set_formula("=Pooled()+Later()");
        let calculation = session.calculate();
        assert_eq!(calculation.result, Some(CalcValue::number(46.)));
        assert_eq!((returns.get(), turns.get()), (2, 3));
        // The owner goes with the session's replacement only when the host moves it.
        session.set_external_returns(None);
        session.set_formula("=Later()");
        let calculation = session.calculate();
        assert!(calculation.result.is_none() && !calculation.diagnostics.is_empty());
    }

    /// A pool call that never finishes ends the calculation with the owner's reason.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_call_that_does_not_finish_fails_the_calculation_with_the_owners_reason() {
        let (mut session, _, _) = session(Some(1));
        session.set_formula("=Pooled()");
        let calculation = session.calculate();
        assert!(calculation.result.is_none());
        let text: Vec<String> = calculation
            .diagnostics
            .iter()
            .map(|d| format!("{d:?}"))
            .collect();
        assert!(text.iter().any(|t| t.contains("took too long")), "{text:?}");
        // The session is usable afterwards.
        session.set_formula("=1+1");
        assert_eq!(session.calculate().result, Some(CalcValue::number(2.)));
    }
}
