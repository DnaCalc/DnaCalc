//! Running a [`FormulaInstance`] in an [`EvalFrame`].
//!
//! A block's instructions run in order on the frame's operand stack. An eager call takes its
//! arguments from the stack, each already evaluated; a lazy call hands calc-func its arguments
//! as blocks that run only when the kernel asks for them. Before a call, each argument is
//! admitted to its parameter: a reference to one cell passed to a parameter that takes a value is
//! replaced by its cell's value, and a range of more than one cell or an array there is lifted
//! over, intersected or refused as the call's [`Admission`] says; a reference passed to a
//! parameter that admits one reaches the kernel as a reference, which the kernel reads through
//! the shared reader. A call lifted over arrays runs the kernel once per element of its result
//! (the `lift` module) and gives the array of the results.
//!
//! LET names, LAMBDA parameters and the locals a LAMBDA captured live in frames of their own
//! above the operand stack ([`EvalScratch`]'s locals): a LAMBDA call and a defined name's formula
//! each run in a new frame. A LAMBDA value is a [`Closure`] over the plan's block.
//!
//! Operator chains and eager calls run in one block loop. Lazy arguments, direct LAMBDA
//! calls and defined names own child cursors with retained operands, locals and activations.
//! A physical yield unwinds Rust frames while keeping those cursors; resumption restores
//! the same lexical frames. LAMBDA/name descent is bounded by [`MAX_CALL_DEPTH`]. Kernels
//! invoking helper LAMBDAs retain the helper's item cursor and the same child frame.
//!
//! A read of a cell whose producer the engine has admitted but not yet evaluated suspends the
//! evaluation at the instruction that read it, which runs again from its start once the
//! producer is done; what ran before it is kept and never runs again ([`ResumePoint`],
//! `docs/architecture/EVALUATOR_SUSPENSION.md`). Excel instead abandons the formula and
//! calculates it again from the start later in its chain; the two differ only in how often user
//! functions and volatile functions before the read are entered.

use super::cells::{ReadRefusal, ReaderCells, ReaderHost, SharedReader};
use super::closure::Closure;
use super::{
    Admission, CompiledPlan, EvalFrame, EvaluationObserver, EvaluationReport, ExecutedCall,
    FormulaEvaluationContext, FormulaForm, FormulaInstance, Instruction, ResolvedReference, Target,
    lift, refops,
};
use crate::reference::{
    AxisRef, CellRef, FormulaAnchor, ReadContractError, ReferenceCatalog, ReferenceNotation,
    ReferenceOperand, ReferenceShape, SheetTarget, SpillExtent, bind_text_with_spill,
};
use calc_func::value::{
    CalcArray, CalcValue, CellKey, CoreRef, GridArea, NumericMode, OneValueOrder, ReferenceLike,
    WorksheetErrorCode,
};
use calc_func::{
    ArgumentDemand, CallAbandoned, CallableInvoker, EntryClass, EvalServices, FunctionCallScratch,
    FunctionFault, HeldReferences, ParameterClass, PreparedArguments, RandomSource, ReferenceText,
    TextReference, invoke, invoke_slice,
};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// The caller's random source, shared by every kernel call of one evaluation. A lazy call's
/// arguments run while its kernel holds the services, so each call reaches the source through
/// this shared cell, borrowed only for one draw.
struct SharedRandom<'r> {
    source: RefCell<&'r mut dyn RandomSource>,
}

/// One call's view of the shared random source.
struct RandomDraws<'a, 'r>(&'a SharedRandom<'r>);

impl RandomSource for RandomDraws<'_, '_> {
    fn next_unit(&mut self) -> f64 {
        self.0.source.borrow_mut().next_unit()
    }
}

/// The pass's WEEKNUM state shared by the calls of one evaluation (dc-amhpx), and the week start
/// of the calls made for the elements of a lifted WEEKNUM or ISOWEEKNUM.
///
/// Excel keeps the two apart (Excel 16.0.20625, sweep280 money r11 WK1-WK3, 2026-12-19): the
/// elements of a lifted call read and leave the element start, so `=WEEKNUM(45000,{1;2;99})`
/// spills 11, 12, 12 and a later lifted call reads what the last element left
/// (`=0*WEEKNUM(45000,2)+0*SUM(WEEKNUM(45000,{1;1}))+0*WEEKNUM(45000,2)+WEEKNUM(45000,{99;99})`
/// spills 11, 11); once a lifted call ends, a plain call has no week start until a plain call
/// leaves one (`=0*WEEKNUM(45000,1)+0*SUM(WEEKNUM(45000,{2;2}))+WEEKNUM(45000,99)` is #NUM!,
/// with `+0*WEEKNUM(45000,1)` before the last call 11).
struct SharedWeek<'w> {
    state: RefCell<&'w mut dyn calc_func::WeekState>,
    elements: &'w ElementWeek,
}

/// The week start of the elements of lifted WEEKNUM and ISOWEEKNUM calls ([`SharedWeek`]): one
/// evaluation's, kept while it is suspended.
#[derive(Debug, Default)]
pub(super) struct ElementWeek {
    /// The calls now made are the elements of a lifted WEEKNUM or ISOWEEKNUM.
    lifting: Cell<bool>,
    /// What the last element call of this evaluation left ([`calc_func::WeekState`]'s form);
    /// `None` before any.
    start: Cell<Option<Option<Option<u8>>>>,
    /// An element read the element start before any element of this evaluation left one, and a
    /// later element left one: the answer depends on earlier evaluations, as the plain start's
    /// (calc-engine's pass state) does.
    read_fresh: Cell<bool>,
    history: Cell<bool>,
}

impl<'w> SharedWeek<'w> {
    fn new(state: &'w mut dyn calc_func::WeekState, elements: &'w ElementWeek) -> Self {
        Self { state: RefCell::new(state), elements }
    }
}

/// One call's view of the shared WEEKNUM state.
struct WeekView<'a, 'w>(&'a SharedWeek<'w>);

impl calc_func::WeekState for WeekView<'_, '_> {
    fn week_start(&self) -> Option<Option<u8>> {
        if !self.0.elements.lifting.get() {
            return self.0.state.borrow().week_start();
        }
        self.0.elements.start.get().unwrap_or_else(|| {
            self.0.elements.read_fresh.set(true);
            Some(None)
        })
    }
    fn set_week_start(&mut self, start: Option<Option<u8>>) {
        if !self.0.elements.lifting.get() {
            self.0.state.borrow_mut().set_week_start(start);
            return;
        }
        if self.0.elements.read_fresh.get() && matches!(start, Some(Some(_)) | None) {
            self.0.elements.history.set(true);
        }
        self.0.elements.start.set(Some(start));
    }
}

/// Services for one kernel call: the shared reader as its cells and, when the caller gave them,
/// the shared random source and WEEKNUM state.
fn call_services<'s>(
    numeric: &'s NumericMode,
    cells: &'s mut ReaderCells<'_, '_>,
    random: Option<&'s mut RandomDraws<'_, '_>>,
    week: Option<&'s mut WeekView<'_, '_>>,
    host: &'s mut ReaderHost<'_, '_>,
    environment: Option<&'s crate::CalcEnvironment>,
    lotus_evaluation: bool,
    float_status: Option<&'s calc_func::FloatStatus>,
    one_values: &'s calc_func::value::OneValueOrder,
) -> EvalServices<'s> {
    let services = EvalServices::with_cells(numeric, cells).with_host(host).with_one_value_order(one_values);
    let services = match float_status {
        Some(status) => services.with_float_status(status),
        None => services,
    };
    let services = if lotus_evaluation { services.with_lotus_evaluation() } else { services };
    let services = match environment {
        Some(e) => services.with_environment(e),
        None => services,
    };
    let services = match week {
        Some(week) => services.with_week_state(week),
        None => services,
    };
    match random {
        Some(random) => services.with_random(random),
        None => services,
    }
}

/// Why an evaluation produced no value. Each is a refusal to calculate, never a worksheet value:
/// a caller reports the formula as not calculated.
#[derive(Clone, Debug, PartialEq)]
pub enum EvalFault {
    /// A call ended in calc-func's fault (an argument it does not admit, a result it does not
    /// model, an arithmetic site under Exact).
    Function(FunctionFault),
    /// The formula reads `cell`, which the reader reported as missing: an input it cannot supply.
    MissingInput {
        /// Cell that the reader could not supply.
        cell: CellKey,
    },
    /// The reader's runs did not cover an area exactly.
    ReadContract(ReadContractError),
    /// A reference to more than one cell where a legacy formula takes one value at a place whose
    /// evaluation in Excel this package does not model (see [`super::FormulaForm::Legacy`]); work
    /// package dc-m3u owns it (L1, dc-mzk, left it open).
    AreaAsValue {
        /// Area used where the legacy placement expects a scalar.
        area: GridArea,
    },
    /// The formula's final operation is an infix `+` or `-` (seen through parentheses, a prefix
    /// `+` or `-` and the arguments IF may return) whose result is a non-zero number of at most
    /// 1e-13 times the magnitude of its larger operand; `result` is the binary64 result.
    ///
    /// The result of the formula's final addition or subtraction, which Excel may adjust to 0
    /// ([`calc_func::adjust_final_sum`]), when its left operand does not read as a number, so the rule
    /// cannot be applied; refused rather than published.
    NearZeroFinalSum {
        /// Unadjusted binary64 result of the final addition or subtraction.
        result: f64,
    },
    /// The evaluation reached a construct whose result is not modelled: `construct` says what it
    /// is and `owner` names the work package that owns it.
    NotModelled {
        /// Construct that stopped evaluation.
        construct: &'static str,
        /// Work package responsible for the construct.
        owner: &'static str,
    },
    /// A LAMBDA call would have taken the calls in progress past Excel's recursion budget
    /// ([`RECURSION_BUDGET`]): the formula ends there, and its result is #NUM!. No function in it
    /// sees an error to catch (Excel 16.0.20625, sweep280 money r9 REC2: with a LET-bound f that
    /// passes itself, `=IFERROR(f(f,5000),7)`, `=ISERROR(f(f,5000))` and `=ERROR.TYPE(f(f,5000))`
    /// are #NUM!, `=SWITCH(1,1,5,f(f,5000))` too, as SWITCH works out every argument, and MISC1:
    /// `=LET(f,LAMBDA(g,n,SWITCH(n,0,1,n*g(g,n-1))),f(f,3))` is #NUM!, a recursion that never ends).
    RecursionBudget,
}

/// The argument a lazy kernel receives after one of its arguments faulted. The call's result is
/// discarded and the fault reported, so this value is never published. An error makes IF stop
/// without asking for another argument; IFERROR asks for its fallback, which receives this value
/// too without its block running.
const ABANDONED: WorksheetErrorCode = WorksheetErrorCode::Calc;

/// How deep LAMBDA calls and defined names' formulas may nest in one evaluation. Each level
/// recurses on the native stack (see the module documentation), and a deeper evaluation is
/// refused as not modelled, not computed: Excel's own limit is deeper (OxFml measured
/// `=LET(F,LAMBDA(self,n,IF(n<=0,0,1+self(self,n-1))),F(F,4094))` as 4094 and `F(F,4095)` as
/// #NUM! for Excel's own argument-dependent limit).
pub const MAX_CALL_DEPTH: usize = 64;

/// The call depth at which Excel's own budget ([`RECURSION_BUDGET`]) always ends a recursion first
/// (a defined name and its LAMBDA each count one level, so 16,383 units at 3 per call is under
/// 11,000 levels): a thread given a stack that holds this many levels sets it with
/// [`set_call_depth_limit`] and gets Excel's depth and its #NUM! past it.
pub const EXCEL_CALL_DEPTH: usize = 32_768;

thread_local! {
    static CALL_DEPTH_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_CALL_DEPTH) };
}

/// The call depth this thread's evaluations stop at (default [`MAX_CALL_DEPTH`], sized for a
/// 1 MB stack).
pub fn call_depth_limit() -> usize {
    CALL_DEPTH_LIMIT.with(std::cell::Cell::get)
}

/// Sets this thread's call depth limit. The evaluator recurses on the native stack, so the caller
/// must have a stack for that many levels: the thread's own, never another's.
pub fn set_call_depth_limit(limit: usize) {
    CALL_DEPTH_LIMIT.with(|cell| cell.set(limit.max(1)));
}

/// Excel's budget for nested LAMBDA calls (OxFml `eval/mod.rs`,
/// `LOCAL_CALLABLE_RECURSION_BUDGET_UNITS`): each call in progress costs [`CALL_COST`] unit, one
/// for each argument it is given and one for each evaluated operand waiting in the calling block,
/// and a call begins only when the calls in progress, its own cost and its arguments once more
/// (the evaluated arguments, still held while they are bound) fit the budget; past it the
/// formula is #NUM!. So a tail call of k arguments reaches the largest N calls with
/// (N - 1)(1 + k) + (1 + k) + k <= 16,383. Excel's edges: a named LAMBDA of one argument as a
/// tail call 8,191 calls (`CA(8190)`), as `IF(n<=0,0,1+f(n-1))` 5,461, as `1+(1+f(n-1))` 4,096,
/// `MAX(f(n-1),0)` 8,191 (Touchstone, build 20625, 2026-12-02); a LET-bound LAMBDA passed itself,
/// `IF(n<=0,0,1+g(g,n-1))`, 4,095 calls, and the tail call `g(g,n-1,...)` of 2, 3, 4, 5 and 6
/// arguments 5,460, 4,095, 3,275, 2,729 and 2,339 calls, `1+g(g,n-1,a)` 3,276 (Excel 16.0.20625
/// session, sweep280 money rec1, rec2, r7rec, r8rec, 2026-12-19). Asked after the rule was
/// chosen, as its check (r9rec): `1+(1+g(g,n-1,a,b))` 2,340 calls, `1+g(g,n-1,a,b,c)` 2,339 and
/// `1+(1+(1+(1+g(g,n-1,a))))` 2,048, where a budget of twice the cost would end the first and
/// the last one call sooner.
const RECURSION_BUDGET: usize = 16_383;
const CALL_COST: usize = 1;

/// A bounded handoff from the root instruction stream or a cooperative eager kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContinuationProgress {
    /// Index of the next root instruction.
    pub next_instruction: usize,
    /// Elements already processed by retained kernel work.
    pub completed_elements: usize,
}

#[derive(Debug)]
/// Result of advancing a bounded formula evaluation.
pub enum EvalStep {
    /// The continuation can advance again after this handoff.
    Suspended(ContinuationProgress),
    /// The evaluation completed with a value or a typed refusal.
    Complete(Result<CalcValue, EvalFault>),
}

#[derive(Debug, Default)]
struct BlockCursor {
    // Only the root block of a placed dynamic formula publishes a spill.
    placed_result: bool,
    at: usize,
    base: Option<usize>,
    // Keep every retained call on the heap: nested LAMBDA/IF frames also create
    // empty cursors, and an inline kernel call grows every recursive stack frame.
    pending: Option<Box<PendingCall>>,
    // Heap-owned nested frames allocate only when that instruction is entered.
    pending_user: Option<Box<PendingUserCall>>,
    child: Option<Box<PendingBlock>>,
    lazy: Option<Box<PendingLazy>>,
    result: Option<CalcValue>,
    waiting_input: Option<CellKey>,
}

/// Where an instruction started, kept for the one case in which it does not finish: it needs a
/// cell whose producer this calculation has admitted but not yet evaluated (the reader says
/// [`EvalFault::MissingInput`] and `pending_producer`), and no user function has been entered
/// since it started. The instruction then waits: the cursor stays on it, the engine evaluates
/// the producer, and the instruction runs again from its start on the same operands
/// (docs/architecture/EVALUATOR_SUSPENSION.md). Earlier instructions are never run again, so
/// their calls, draws and user-function effects happen once.
///
/// Rewinding takes no copy of the operands because the instructions that can wait
/// ([`waits_for_inputs`]) read their operands in place and pop them only when they complete:
/// a waiting instruction leaves the operand stack exactly as it found it. `depth` checks that in
/// debug builds.
#[derive(Clone, Copy, Debug)]
struct ResumePoint {
    /// The operand stack's length when the instruction started.
    depth: usize,
    /// User-function calls made in this evaluation before the instruction started; a wait is
    /// allowed only when the fault leaves it unchanged.
    user_calls: usize,
}

/// The instructions that may wait for a pending producer: an eager call (its arguments' values
/// or its kernel's reads), a lazy call (an argument's admission or its kernel's reads) and a call
/// of a function value. Their lazy arguments and LAMBDA bodies run in child blocks whose own
/// instructions wait in place, so a wait never discards a child's progress. A spill reference
/// reads occupancy, not values, and a user function or defined name waits inside its own frame
/// or not at all; any other instruction reads no cell.
fn waits_for_inputs(instruction: &Instruction) -> bool {
    matches!(
        instruction,
        Instruction::Call { .. } | Instruction::LazyCall { .. } | Instruction::Invoke { .. }
    )
}

#[derive(Debug)]
struct PendingBlock {
    block: usize,
    frame: usize,
    /// The operand stack's length when the block started: what lies above it is evaluated
    /// operands waiting inside the block, which Excel's recursion budget counts.
    stack_base: usize,
    cost: usize,
    cursor: BlockCursor,
    name: Option<Arc<ActiveName>>,
    /// Whether this is the block of a defined name (its frame is on [`Run::name_blocks`]).
    named: bool,
    /// For a LAMBDA body: the function whose kernel called it back and which call that is.
    lambda: Option<LambdaMark>,
    /// A function value's call instead of a block: the function and the count of its arguments,
    /// which lie on the stack from the cursor's base on ([`Run::called_slice`]).
    called: Option<(Target, usize)>,
    /// For a LAMBDA called on an array given on as one value: what its other run needs.
    faces: Option<Box<LambdaFaces>>,
}

/// A LAMBDA's call on an array given on as one value, which runs twice ([`Run::next_face`]).
#[derive(Debug)]
struct LambdaFaces {
    callee: CalcValue,
    arguments: Vec<CalcValue>,
    /// What the run over the whole array gave, once it is done.
    shown: Option<CalcValue>,
}

#[derive(Clone, Copy, Debug)]
struct LambdaMark {
    caller: Option<&'static str>,
    iteration: usize,
}

#[derive(Clone, Copy, Debug)]
struct ActiveName {
    ordinal: u64,
    parent: Option<u64>,
    definition: crate::reference::BoundName,
    context: crate::reference::NameEvaluationContext,
    body: usize,
}

/// What a lazy call does next once its evaluated arguments are in hand.
enum LazyNext {
    /// Evaluate this argument's block first.
    Wanted(usize),
    /// The call's value is on the stack.
    Pushed,
}

#[derive(Debug)]
struct PendingLazy {
    values: Vec<Option<CalcValue>>,
    wanted: Option<usize>,
    cursor: BlockCursor,
}

enum ClosureCall {
    Value(CalcValue),
    Block(Box<PendingBlock>),
}

impl PendingBlock {
    /// The operand stack's length below this call, given its length now, before the call ran.
    fn stack_floor(&self, now: usize) -> usize {
        self.called.map_or(now, |(_, argc)| now - argc)
    }
}

/// The fault that ends a call which kept no progress while the LAMBDA it called, `child`, waits.
fn abandoned(child: Option<&PendingBlock>) -> EvalFault {
    match child.and_then(|child| child.cursor.waiting_input()) {
        Some(cell) => EvalFault::MissingInput { cell },
        None => not_modelled_by("a synchronous callback without a retained caller continuation", "dc-hsa5.4"),
    }
}

impl BlockCursor {
    fn waiting_input(&self) -> Option<CellKey> {
        self.waiting_input
            .or_else(|| {
                self.pending
                    .as_ref()?
                    .callback
                    .child
                    .as_ref()?
                    .cursor
                    .waiting_input()
            })
            .or_else(|| self.pending.as_ref()?.waiting_input)
            .or_else(|| self.child.as_ref()?.cursor.waiting_input())
            .or_else(|| self.lazy.as_ref()?.cursor.waiting_input())
    }
    fn completed_elements(&self) -> usize {
        self.pending
            .as_ref()
            .map(|call| call.scratch.completed_elements())
            .or_else(|| Some(self.child.as_ref()?.cursor.completed_elements()))
            .or_else(|| Some(self.lazy.as_ref()?.cursor.completed_elements()))
            .unwrap_or(0)
    }
    fn active_user(&self) -> Option<&PendingUserCall> {
        self.pending_user
            .as_deref()
            .or_else(|| self.pending.as_ref()?.callback.child.as_ref()?.cursor.active_user())
            .or_else(|| self.child.as_ref()?.cursor.active_user())
            .or_else(|| self.lazy.as_ref()?.cursor.active_user())
    }

    fn active_user_mut(&mut self) -> Option<&mut PendingUserCall> {
        if self.pending_user.is_some() {
            self.pending_user.as_deref_mut()
        } else if let Some(child) = self.pending.as_mut().and_then(|call| call.callback.child.as_mut()) {
            child.cursor.active_user_mut()
        } else if let Some(child) = &mut self.child {
            child.cursor.active_user_mut()
        } else {
            self.lazy.as_mut()?.cursor.active_user_mut()
        }
    }
}

#[derive(Debug)]
struct PendingCall {
    target: Target,
    arguments: Vec<CalcValue>,
    scratch: FunctionCallScratch,
    callback: Callback,
    /// The cell its kernel waits for, the callbacks it has made kept.
    waiting_input: Option<CellKey>,
    synthetic: bool,
    retain: bool,
    start: usize,
}

/// The LAMBDA a kernel has called and not yet had its answer from, and how many it has called.
#[derive(Debug, Default)]
struct Callback {
    child: Option<Box<PendingBlock>>,
    iterations: usize,
}

#[derive(Debug)]
struct PendingUserCall {
    callable: crate::CallableHandle,
    cached: bool,
    provisional_arguments: Vec<GridArea>,
    reevaluation: Option<calc_func::UserReevaluationReason>,
    activation: Box<dyn calc_func::UserFunctionInvocation>,
    frame: calc_func::UserInvocationFrame,
    record: Option<usize>,
    external: Option<(u64, Option<CalcValue>)>,
}

/// One owned activation, including lazy arguments, defined names and direct LAMBDA frames.
/// Kernels without resumable metadata retain their synchronous instruction boundary.
#[derive(Debug)]
pub struct EvalContinuation {
    instance: FormulaInstance,
    scratch: super::EvalScratch,
    cursor: BlockCursor,
    finished: bool,
}

impl EvalContinuation {
    /// Starts an activation at the placed formula and takes ownership of reusable scratch.
    pub fn new(instance: &FormulaInstance, mut scratch: super::EvalScratch) -> Self {
        scratch.stack.clear();
        scratch.locals.clear();
        scratch.float_status.take();
        scratch.one_values.restart();
        scratch.element_week = ElementWeek::default();
        scratch.element_read.set(false);
        Self {
            instance: instance.clone(),
            scratch,
            cursor: BlockCursor::default(),
            finished: false,
        }
    }
    /// The pending provider request; the callable frame stays owned by this continuation.
    pub fn pending_external(&self) -> Option<(u64, u64)> {
        let call = self.cursor.active_user()?;
        let (request, value) = call.external.as_ref()?;
        value.is_none().then_some((call.frame.id, *request))
    }
    /// A retained dependency instruction names the input it could not consume. The
    /// engine decides whether an admitted producer can supply it or it is unavailable.
    pub fn waiting_input(&self) -> Option<CellKey> {
        self.cursor.waiting_input()
    }
    /// Owner identity/certificate checks precede this operation. Delivery never runs user code.
    pub fn accept_external(&mut self, invocation: u64, request: u64, value: CalcValue) -> bool {
        let Some(call) = self.cursor.active_user_mut() else {
            return false;
        };
        if call.frame.id != invocation
            || call
                .external
                .as_ref()
                .is_none_or(|(r, value)| *r != request || value.is_some())
        {
            return false;
        }
        call.external = Some((request, Some(value)));
        true
    }
    /// Reports the retained instruction and kernel progress.
    pub fn progress(&self) -> ContinuationProgress {
        ContinuationProgress {
            next_instruction: self.cursor.at,
            completed_elements: self.cursor.completed_elements(),
        }
    }
    /// Continue with the same semantic services and random stream. A completed activation must
    /// be consumed, never started again; callers obtain its reusable storage with into_scratch.
    pub fn advance(
        &mut self,
        services: &mut FormulaEvaluationContext<'_>,
        quantum: usize,
    ) -> EvalStep {
        assert!(!self.finished, "a completed activation cannot resume");
        let step = evaluate_slice(
            EvalFrame {
                instance: &self.instance,
                scratch: &mut self.scratch,
            },
            services,
            &mut self.cursor,
            quantum.max(1),
        );
        self.finished = matches!(step, EvalStep::Complete(_));
        step
    }
    /// Consumes the activation and returns its reusable scratch storage.
    pub fn into_scratch(self) -> super::EvalScratch {
        self.scratch
    }
}

/// Runs `frame` to its value: the requested expression result, or the fault that stopped it.
/// `with_reference_result` retains the expression's reference or value before cell-result rules.
///
/// A legacy formula's result is one value: a reference to one cell is the cell's value, a larger
/// range gives the cell implicit intersection picks (#VALUE! when there is none), and an array its
/// first element. A dynamic-array formula's result is a reference to one cell as its value, a
/// range of one area as the array of its values, and an array as itself (a spill, which the
/// caller publishes or refuses). Blank positions read from a final reference display as 0
/// (W111 conditional heldout cases 00129 and 00177); reference identity and blanks remain
/// available to consumers within the expression. A result that is the empty value (a reference to a blank cell, or
/// a blank value a function returned, as IFERROR returns a blank `value`) is the number 0, the
/// value Excel shows for `=A1` when A1 is blank (not measured by this package). The rule applies
/// to every formula, not only to IFERROR and IFNA. Microsoft's IFERROR and IFNA pages say an empty
/// cell is treated as an empty string, yet Excel 16.0.20430.20182 shows 0 for each of bead
/// dc-ibp2's oracle rows whose result is a blank or omitted value or fallback, as this rule gives
/// (its capture of `tests/fixtures/dc_ibp2/oracle.xlsx`).
///
/// When the services carry an [`EvaluationObserver`], it is shown each call the evaluation runs
/// and then this outcome, before it is returned.
pub fn evaluate(
    frame: EvalFrame<'_>,
    services: &mut FormulaEvaluationContext<'_>,
) -> Result<CalcValue, EvalFault> {
    let mut cursor = BlockCursor::default();
    match evaluate_slice(frame, services, &mut cursor, usize::MAX) {
        EvalStep::Complete(outcome) => outcome,
        EvalStep::Suspended(_) if cursor.waiting_input().is_some() => {
            Err(EvalFault::MissingInput {
                cell: cursor
                    .waiting_input()
                    .expect("the retained read names its missing input"),
            })
        }
        EvalStep::Suspended(_) => Err(not_modelled_by(
            "an external wait without a continuation owner",
            "dc-hsa5.4",
        )),
    }
}

fn spill_past_edge(at: CellKey, area: GridArea) -> bool {
    CellKey::new(at.sheet(), at.row() + area.row_count() - 1, at.column() + area.column_count() - 1).is_err()
}

/// Whether a dynamic-array formula at `at` whose result is `reference`, a range of one area that
/// holds `at` itself, cannot spill: a cell of its spill area other than `at` is not blank. Excel
/// checks the spill area before it reads the range (Excel 16.0.20527 serial recaptures,
/// admit2-*-OFFSET rows: `=OFFSET(B1,0,-1,100,2)` in A1 beside its arguments in B1:F1 is
/// #SPILL!, where reading the range first meets its own cell).
fn spill_blocked_over_itself(
    reader: &SharedReader<'_>,
    reference: &ReferenceLike,
    at: CellKey,
) -> Result<bool, EvalFault> {
    let [area] = reference.areas() else {
        return Ok(false);
    };
    if area.cell_count() <= 1 || area.sheet() != at.sheet() || !area.contains(at) {
        return Ok(false);
    }
    let (rows, cols) = (area.row_count(), area.column_count());
    let host = ReaderHost { shared: reader };
    for r in 0..rows {
        for c in 0..cols {
            let (Some(row), Some(column)) = (at.row().checked_add(r), at.column().checked_add(c))
            else {
                return Ok(true);
            };
            if r == 0 && c == 0 {
                continue;
            }
            let Ok(cell) = CellKey::new(at.sheet(), row, column) else {
                return Ok(true);
            };
            // A blocker can itself read the anchor. Asking for its
            // value first would make placement circular (dc-mlhgn).
            if host.formula_blocks_spill(cell) {
                return Ok(true);
            }
            let value = reader.value_of(&ReferenceLike::cell(cell))?;
            if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn evaluate_slice(
    frame: EvalFrame<'_>,
    services: &mut FormulaEvaluationContext<'_>,
    cursor: &mut BlockCursor,
    quantum: usize,
) -> EvalStep {
    let reference_result = services.reference_result;
    let placed = services.placed;
    let reference_spill_blocked = services.reference_spill_blocked;
    let EvalFrame { instance, scratch } = frame;
    if cursor.base.is_none()
        && let Some(effects) = services.user_function_effects.as_deref_mut()
    {
        *effects = super::UserFunctionEffects::default();
    }
    if !matches!(
        services.request.policy,
        crate::ReadPolicy::DependencyWithinCommand | crate::ReadPolicy::DiagnosticSnapshot
    ) {
        let fault = EvalFault::NotModelled {
            construct: "an observation or registered callback without an invocation read view",
            owner: "dc-hsa5",
        };
        if let Some(observer) = services.observer.as_deref_mut() {
            observer.returned(EvaluationReport {
                anchor: instance.anchor,
                numeric: services.numeric,
                outcome: Err(&fault),
            });
        }
        return EvalStep::Complete(Err(fault));
    }
    let environment = services.environment.map(|e| e.at(services.pass.clock));
    let host = services
        .host
        .as_mut()
        .map(|host| &mut **host as &mut dyn calc_func::HostFacts);
    let reader = SharedReader::new(
        &mut *services.reader,
        host,
        instance.anchor.cell(),
        environment,
        services.request,
    )
    .with_lotus_evaluation(services.lotus_evaluation);
    let reader = if services.workbookless {
        reader.without_workbook()
    } else {
        reader
    };
    let random = match services.pass.random.as_mut() {
        Some(source) => Some(SharedRandom {
            source: RefCell::new(&mut **source),
        }),
        None => None,
    };
    let week = match services.pass.week.as_mut() {
        Some(state) => Some(SharedWeek::new(&mut **state, &scratch.element_week)),
        None => None,
    };
    let observation_reader = services.observation_reader.as_mut().map(|reader| {
        SharedReader::new(
            &mut **reader,
            None,
            instance.anchor.cell(),
            environment,
            crate::ReadRequest {
                policy: crate::ReadPolicy::CachedMacroObservation,
                ..crate::ReadRequest::DEPENDENCY
            },
        )
    });
    let mut run = Run {
        held: None,
        element_read: &scratch.element_read,
        criterion: false,
        float_status: Some(&scratch.float_status),
        one_values: &scratch.one_values,
        current_name: None,
        name_blocks: Vec::new(),
        random: random.as_ref(),
        week: week.as_ref(),
        instance,
        stack: &mut scratch.stack,
        calls: &mut scratch.calls,
        locals: &mut scratch.locals,
        base: 0,
        depth: 0,
        budget: 0,
        block_base: 0,
        arguments: &mut scratch.arguments,
        numeric: services.numeric,
        read_policy: services.request.policy,
        invocation: services.invocation.clone(),
        external_inputs: services.external_inputs,
        rtd_connector: services.rtd_connector,
        user_view: services.user_view.clone(),
        reference_handles: services.reference_handles,
        observation_reader: observation_reader.as_ref(),
        reader: &reader,
        catalog: services.catalog,
        functions: services.functions,
        function_diagnostics: services.function_diagnostics.as_deref_mut(),
        user_function_effects: services.user_function_effects.as_deref_mut(),
        // Reborrowed for this evaluation only: the coercion shortens the observer's lifetime to
        // the run's, which `Option::as_deref_mut` cannot.
        conditional: services.conditional.as_mut().map(|observer| &mut **observer as &mut dyn calc_func::ConditionalObserver),
        observer: match services.observer.as_mut() {
            Some(observer) => Some(&mut **observer),
            None => None,
        },
    };
    let at = instance.anchor.cell();
    let mut remaining = quantum;
    cursor.placed_result = placed && !reference_result && instance.plan.form == FormulaForm::Dynamic;
    let value = match run.block_slice(0, cursor, &mut remaining) {
        Ok(Some(value)) => Ok(value),
        Err(EvalFault::RecursionBudget) => Ok(CalcValue::error(WorksheetErrorCode::Num)),
        Err(fault) => Err(fault),
        Ok(None) => {
            return EvalStep::Suspended(ContinuationProgress {
                next_instruction: cursor.at,
                completed_elements: cursor.completed_elements(),
            });
        }
    };
    // A formula that calls CELL shows its answer over the whole array where it was worked out over
    // one value standing for one ([`CompiledPlan::shows_answer_over_whole`]).
    let value = value.map(|value| match value.whole_face() {
        Some(whole) if instance.plan.shows_answer_over_whole() => whole.clone().without_whole(),
        _ => value,
    });
    let outcome = value.and_then(|value| {
        if reference_result {
            return Ok(value);
        }
        // A legacy formula's reference result, and a reference held in a group's cell
        // ([`CalcValue::group_cell_reference`]), give their implicit intersection with the cell.
        let intersects = instance.plan.form == FormulaForm::Legacy || value.is_group_cell_reference();
        let value = match (instance.plan.form, value.core_ref()) {
            (_, CoreRef::Reference(reference)) if intersects => {
                match refops::intersect_cell(reference, at) {
                    Some(cell) => reader.value_of(&ReferenceLike::cell(cell))?,
                    None => CalcValue::error(WorksheetErrorCode::Value),
                }
            }
            // A legacy formula's array result, one worked out over a box included, gives its implicit
            // intersection: the first element. The box is lifted over inside the formula as in a
            // dynamic-array one, and only the result takes one value. A root `@` is dropped in the
            // file form, so `=@F(..)` is such a formula (Excel 16.0.20625, cfr2 fx-fn-pxt-1:
            // `=@EDATE(INDEX(1,0,0),0)` 1, `=@N(INDEX(5,0,0))` 5, `=@ISERROR(N(INDEX(5,0,0)))` FALSE,
            // `=@QUOTIENT(INDEX(GROUPBY({"a";"a";"b"},{9;8;2},LAMBDA(x,x),0,0),1,2),2)` 4,
            // `=@EOMONTH(INDEX(GROUPBY({"a";"a";"b"},{7;2;3},LAMBDA(x,x),0,0),1,2),0)` 31,
            // `=@ISERROR(QUOTIENT(INDEX(GROUPBY(..{5;8;2}..),1,2),2))` FALSE, while
            // `=@TYPE(N(INDEX(5,0,0)))` is 64 and
            // `=@COUNT(QUOTIENT(INDEX(GROUPBY(..{5;8;2}..),1,2),2))` 2).
            (FormulaForm::Legacy, CoreRef::Array(_)) => refops::implicit(&value, at),
            // An array worked out over a box with no one value is #VALUE! as a dynamic-array
            // formula's result (calc-value `CalcArray::over_box`; Excel 16.0.20625, sweep280 whole
            // r13 bx4, r16 bx1: `=N(INDEX(GROUPBY({"a";"a";"b"},{6;1;3},LAMBDA(x,x),0,0),1,2))`,
            // `=N(INDEX(5,0,0))` and `=EDATE(INDEX(1,0,0),0)` are #VALUE!; INDEX with a row or
            // column of 0 makes the formula a dynamic array).
            (FormulaForm::Dynamic, CoreRef::Array(array))
                if array.is_over_box() && value.callable_value().is_none() =>
            {
                CalcValue::error(WorksheetErrorCode::Value)
            }
            // A reference stays a reference throughout expression evaluation. Only the final
            // cell result displays its blank positions as zero (dc-b1l.8, W111 cases 129/177).
            (FormulaForm::Dynamic, CoreRef::Reference(reference)) => {
                // A source cell can depend on the result even when
                // the source and destination are disjoint (dc-mlhgn).
                if placed && let [area] = reference.areas()
                    && area.cell_count() > 1
                    && reference_spill_blocked.is_some_and(|blocked| blocked(*area))
                {
                    return Ok(CalcValue::error(WorksheetErrorCode::Spill));
                }
                if placed && spill_blocked_over_itself(&reader, reference, at)? {
                    return Ok(CalcValue::error(WorksheetErrorCode::Spill));
                }
                zero_array_blanks(reader.values_of(reference)?)
            }
            _ => value,
        };
        // So does a LAMBDA's parameter left out: `=LAMBDA([x],x)()` is 0 (Excel 16.0.20625).
        Ok(if value.is_empty() || value.is_missing() {
            CalcValue::number(0.0)
        } else {
            value
        })
    });
    // An element not read yet that is in the result is read now (dc-n15y2).
    let outcome = outcome.and_then(|mut value| loop {
        match read_unread([&value]) {
            Ok(()) => break Ok(value),
            Err(fault) => {
                value = run
                    .supplied(std::slice::from_ref(&value), fault)?
                    .pop()
                    .expect("one value");
            }
        }
    });
    if let Err(EvalFault::MissingInput { cell }) = &outcome
        && reader.pending_producer(*cell)
    {
        cursor.waiting_input = Some(*cell);
        return EvalStep::Suspended(ContinuationProgress {
            next_instruction: cursor.at,
            completed_elements: cursor.completed_elements(),
        });
    }
    if let Some(observer) = run.observer {
        observer.returned(EvaluationReport {
            anchor: instance.anchor,
            numeric: services.numeric,
            outcome: outcome.as_ref(),
        });
    }
    EvalStep::Complete(outcome)
}

struct Run<'a, 'r> {
    /// A value marked [`CalcValue::helper_element`] was read where one value is taken since a
    /// helper last asked ([`calc_func::CallableInvoker::took_element_value`]).
    element_read: &'a Cell<bool>,
    current_name: Option<Arc<ActiveName>>,
    /// The blocks of the defined names whose evaluation is under way, outermost first: the frames
    /// [`Run::child_slice`] holds open, rebuilt as a suspended evaluation resumes.
    name_blocks: Vec<usize>,
    external_inputs: Option<&'a dyn calc_func::RtdCut>,
    rtd_connector: Option<&'a dyn calc_func::RtdConnector>,
    user_view: Option<calc_func::UserView>,
    read_policy: crate::ReadPolicy,
    invocation: Option<calc_func::UserInvocationFrame>,
    reference_handles: Option<&'a dyn calc_func::ReferenceHandles>,
    observation_reader: Option<&'a SharedReader<'r>>,
    instance: &'a FormulaInstance,
    stack: &'a mut Vec<CalcValue>,
    /// Call scratch not in use; a lazy call's arguments take their own while it holds one.
    calls: &'a mut Vec<FunctionCallScratch>,
    /// The locals of every frame, the current frame's from `base` on.
    locals: &'a mut Vec<CalcValue>,
    base: usize,
    /// LAMBDA calls and defined names in progress.
    depth: usize,
    /// The recursion budget the LAMBDA calls in progress use.
    budget: usize,
    /// The operand stack's length at the start of the block being run.
    block_base: usize,
    /// Argument storage reused by eager calls.
    arguments: &'a mut Vec<CalcValue>,
    numeric: &'a NumericMode,
    reader: &'a SharedReader<'r>,
    /// The source of RAND, RANDBETWEEN and RANDARRAY, when the caller gave one.
    random: Option<&'a SharedRandom<'r>>,
    week: Option<&'a SharedWeek<'r>>,
    /// The workbook context INDIRECT's text is bound in, when the caller gave one.
    catalog: Option<&'a dyn ReferenceCatalog>,
    functions: Option<&'a crate::CallableTable>,
    function_diagnostics: Option<&'a mut Vec<String>>,
    user_function_effects: Option<&'a mut super::UserFunctionEffects>,
    observer: Option<&'a mut dyn EvaluationObserver>,
    conditional: Option<&'a mut dyn calc_func::ConditionalObserver>,
    /// Observer events a call lifted over several elements holds back until it completes: a wait
    /// in a later element runs the whole call again, and an event shown for an element that ran
    /// would be shown twice ([`Run::lifted`]).
    held: Option<Vec<Held>>,
    /// Whether this runs the formula of a D function's criterion ([`Run::criterion`]).
    criterion: bool,
    /// The floating-point status the operations meet ([`calc_func::FloatStatus`]): the formula's
    /// evaluation's, or in a criterion the D function's call's.
    float_status: Option<&'a calc_func::FloatStatus>,
    /// The formula's evaluation's order of arrays given on as one value
    /// ([`calc_func::value::OneValueOrder`]), also in a criterion it runs.
    one_values: &'a calc_func::value::OneValueOrder,
}

/// An observer event held back by [`Run::held`].
#[derive(Clone, Copy)]
enum Held {
    Called { target: Target, synthetic: bool },
    Resolved { target: Target, area: GridArea },
}

fn not_modelled(construct: &'static str) -> EvalFault {
    not_modelled_by(construct, "dc-b1l")
}

fn not_modelled_by(construct: &'static str, owner: &'static str) -> EvalFault {
    EvalFault::NotModelled { construct, owner }
}

/// The most elements a lifted call works out, two gigabytes of values.
const MAX_LIFTED_ELEMENTS: usize = 1 << 25;

/// How many elements a lifted call has. `=A:A*1:1` has 17 thousand million, and asking for the memory
/// would end the process.
fn lifted_size(rows: usize, cols: usize) -> Result<usize, EvalFault> {
    rows.checked_mul(cols)
        .filter(|elements| *elements <= MAX_LIFTED_ELEMENTS)
        .ok_or_else(|| not_modelled_by("an array too large for memory", "dc-v3ikr.1"))
}

// Run after lazy argument evaluation. Keep array-conversion temporaries out of the
// recursive scalar IF frame, including in unoptimised one-megabyte-stack builds.
#[inline(never)]
fn zero_if_array_blanks(target: Target, value: CalcValue) -> CalcValue {
    if target.0.traits().zero_array_blanks {
        zero_array_blanks(value)
    } else {
        value
    }
}

/// Blank positions in an array used as a displayed reference result or IF's computed array.
/// This does not materialize references supplied to expression consumers.
fn zero_array_blanks(value: CalcValue) -> CalcValue {
    if value.callable_value().is_none()
        && let Some(array) = value.as_array()
        && !array.is_boxed()
        && array.iter_row_major().any(CalcValue::is_empty)
    {
        let cells = array
            .iter_row_major()
            .map(|cell| {
                if cell.is_empty() {
                    CalcValue::number(0.0)
                } else {
                    cell.clone()
                }
            })
            .collect();
        CalcValue::array(CalcArray::new(array.shape(), cells).expect("unchanged shape"))
    } else {
        value
    }
}

impl Run<'_, '_> {
    /// After a native call got status 64 the attempt ends at its return: the apparent result is
    /// never published and nothing after the call runs. The engine sees the unwind request and
    /// the pending read and evaluates the formula again after the producer (B.5 steps 5-6). The
    /// fault is not a wait (a wait would resume this attempt), and it is a typed refusal should
    /// no reevaluation follow.
    fn end_unwound_call(&mut self) -> Result<(), EvalFault> {
        match self
            .user_function_effects
            .as_deref()
            .and_then(|effects| effects.unwound)
        {
            Some(_) => Err(EvalFault::NotModelled {
                construct: "an attempt ended by status 64 that was not evaluated again",
                owner: "dc-6332.11",
            }),
            None => Ok(()),
        }
    }
    fn finish_user(
        &mut self,
        name: &str,
        result: Result<CalcValue, String>,
    ) -> Result<(), EvalFault> {
        let value = match result {
            Ok(value) if !value.is_missing() => value,
            Ok(_) => {
                if let Some(diagnostics) = &mut self.function_diagnostics {
                    diagnostics.push(format!(
                        "{name}: a user function returned a missing argument"
                    ));
                }
                CalcValue::error(WorksheetErrorCode::Value)
            }
            Err(message) => {
                if let Some(diagnostics) = &mut self.function_diagnostics {
                    diagnostics.push(format!("{name}: {message}"));
                }
                CalcValue::error(WorksheetErrorCode::Value)
            }
        };
        self.stack.push(value);
        Ok(())
    }

    /// Pushes the plan's external reference `index` (dc-ylr): a reference to its cells on the
    /// sheet the catalogue issued for the other book's sheet, which the reader of the workbook's
    /// cells reads from the link's cache, so a function given it takes it as Excel takes a
    /// reference to a closed workbook (Excel 16.0.20527, 2026-10-30: ISREF TRUE, AREAS, ROW,
    /// INDEX and unions as for any reference). #REF! when the reference leaves the grid; a book or
    /// sheet no link of the workbook caches, or no catalogue, is refused.
    fn external(&mut self, index: usize) -> Result<(), EvalFault> {
        let refused = || EvalFault::NotModelled {
            construct: "a reference to another workbook whose sheet no link of this workbook caches",
            owner: "dc-ylr",
        };
        let instance = self.instance;
        let operand = instance.external(index);
        let catalog = self.catalog.ok_or_else(refused)?;
        let sheet = catalog
            .external_sheet(&operand.book, &operand.sheet)
            .ok_or_else(refused)?;
        let placed = ReferenceOperand {
            sheet: SheetTarget::Sheet(sheet),
            shape: operand.shape,
        };
        let area = if operand.wrapped {
            placed.instantiate_wrapped(instance.anchor)
        } else {
            placed.instantiate(instance.anchor)
        };
        self.stack.push(match area {
            Ok(area) => CalcValue::reference(super::placed(operand.shape, area)),
            Err(error) => CalcValue::error(error.worksheet_error()),
        });
        Ok(())
    }

    /// Runs block `index` and gives the one value it leaves.

    fn user_call_slice(
        &mut self,
        name: &str,
        binding: Option<crate::CallableHandle>,
        argc: usize,
        site: usize,
        pending: &mut Option<Box<PendingUserCall>>,
        quantum: usize,
    ) -> Result<bool, EvalFault> {
        if self.read_policy == crate::ReadPolicy::DiagnosticSnapshot {
            return Err(not_modelled_by(
                "a diagnostic snapshot calling a user function without an effect-free capability",
                "dc-hsa5",
            ));
        }
        if pending.is_none() {
            let arguments = self.stack.split_off(self.stack.len() - argc);
            let Some((handle, function)) = binding.and_then(|handle| {
                self.functions?
                    .resolve(handle)
                    .map(|function| (handle, function.clone()))
            }) else {
                self.stack.push(CalcValue::error(WorksheetErrorCode::Name));
                return Ok(true);
            };
            if self.user_function_effects.as_ref().is_some_and(|effects| {
                effects.invocations.iter().any(|record| {
                    !record.completed
                        && (record.callable == handle
                            || function.state_lane().is_some()
                                && record.state_lane == function.state_lane())
                })
            }) && !function.permits_reentry()
            {
                return Err(not_modelled_by(
                    "reentry into an occupied callable state lane",
                    "dc-hsa5.4",
                ));
            }
            if self.user_function_effects.as_ref().is_some_and(|effects| {
                effects.invocations.iter().filter(|r| !r.completed).count() >= call_depth_limit()
            }) {
                return Err(not_modelled_by("nested user callback depth", "dc-hsa5.4"));
            }
            let reevaluation = function.reevaluation_policy();
            let frame = calc_func::UserInvocationFrame::new(
                self.invocation.as_ref().map(|frame| frame.id),
                self.invocation
                    .as_ref()
                    .map(|frame| frame.read_view.clone())
                    .unwrap_or_else(|| std::rc::Rc::new(())),
            )
            .with_formula_entry(
                self.invocation
                    .as_ref()
                    .is_some_and(|frame| frame.formula_entry),
            )
            .with_single_threaded(
                self.invocation
                    .as_ref()
                    .is_some_and(|frame| frame.single_threaded),
            );
            let id = frame.id;
            let record = self.user_function_effects.as_deref_mut().map(|effects| {
                effects.calls += 1;
                let index = effects.invocations.len();
                let mut occurrence = effects
                    .invocations
                    .iter()
                    .find(|r| Some(r.id) == frame.parent)
                    .map(|r| r.occurrence.clone())
                    .unwrap_or_default();
                occurrence.push(u32::try_from(index).expect("call occurrence exhausted"));
                effects.invocations.push(super::UserCallRecord {
                    id,
                    parent: frame.parent,
                    callable: handle,
                    state_lane: function.state_lane(),
                    call_site: u32::try_from(site).expect("bounded instructions"),
                    occurrence,
                    completed: false,
                    non_preemptible: false,
                });
                index
            });
            let cached = function.cached_reads();
            let provisional_arguments: Vec<GridArea> = arguments
                .iter()
                .flat_map(|value| match value.core_ref() {
                    CoreRef::Reference(reference) => reference.areas(),
                    _ => &[],
                })
                .copied()
                .collect();
            let mut context = UserCallContext {
                provisional_arguments: &provisional_arguments,
                cached,
                reevaluation,
                run: self,
                fault: None,
                frame: Some(frame.clone()),
                callable: handle,
                async_result: None,
            };
            let started = function.begin_call(&arguments, frame.clone(), &mut context);
            if let Some(fault) = context.fault {
                return Err(fault);
            }
            match started {
                Ok(Some(activation)) => {
                    *pending = Some(Box::new(PendingUserCall {
                        callable: handle,
                        cached,
                        provisional_arguments,
                        reevaluation,
                        activation,
                        frame,
                        record,
                        external: None,
                    }));
                }
                other => {
                    if let Some(index) = record {
                        self.user_function_effects
                            .as_deref_mut()
                            .unwrap()
                            .invocations[index]
                            .non_preemptible = true;
                    }
                    let result = match other {
                        Ok(None) => {
                            let mut context = UserCallContext {
                                provisional_arguments: &provisional_arguments,
                                cached,
                                reevaluation,
                                run: self,
                                fault: None,
                                frame: Some(frame),
                                callable: handle,
                                async_result: None,
                            };
                            let result = function.call_with_context(&arguments, &mut context);
                            if let Some(fault) = context.fault {
                                return Err(fault);
                            }
                            result
                        }
                        Err(message) => Err(message),
                        _ => unreachable!(),
                    };
                    if let Some(index) = record {
                        self.user_function_effects
                            .as_deref_mut()
                            .unwrap()
                            .invocations[index]
                            .completed = true;
                    }
                    self.end_unwound_call()?;
                    self.finish_user(name, result)?;
                    return Ok(true);
                }
            }
        }
        let call = pending.as_mut().expect("prepared activation");
        if call
            .external
            .as_ref()
            .is_some_and(|(_, value)| value.is_none())
        {
            return Ok(false);
        }
        let mut context = UserCallContext {
            provisional_arguments: &call.provisional_arguments,
            callable: call.callable,
            async_result: call
                .external
                .take()
                .and_then(|(request, value)| value.map(|value| (request, value))),
            cached: call.cached,
            reevaluation: call.reevaluation,
            run: self,
            fault: None,
            frame: Some(call.frame.clone()),
        };
        let result = call.activation.resume(&mut context, quantum as u64);
        let unconsumed = context.async_result.take();
        if let Some(fault) = context.fault {
            return Err(fault);
        }
        match result {
            Ok(calc_func::UserFunctionStep::Suspended) => {
                if let Some((request, value)) = unconsumed {
                    call.external = Some((request, Some(value)));
                }
                Ok(false)
            }
            Ok(calc_func::UserFunctionStep::Awaiting { request }) => {
                if unconsumed.is_some() {
                    return Err(not_modelled_by(
                        "a new async request before consuming the previous return",
                        "dc-hsa5.4",
                    ));
                }
                call.external = Some((request, None));
                Ok(false)
            }
            result => {
                let record = call.record;
                if let Some(index) = record {
                    self.user_function_effects
                        .as_deref_mut()
                        .unwrap()
                        .invocations[index]
                        .completed = true;
                }
                *pending = None;
                self.end_unwound_call()?;
                self.finish_user(
                    name,
                    result.map(|step| match step {
                        calc_func::UserFunctionStep::Complete(value) => value,
                        _ => unreachable!(),
                    }),
                )?;
                Ok(true)
            }
        }
    }
    /// Shows the observer each traced node completed by instruction `at` of block `block`, with the
    /// value that instruction pushed (dc-wupc4).
    fn show_nodes(&mut self, block: usize, at: usize) {
        let instance = self.instance;
        let marks = instance.plan.marks_at(block, at);
        if marks.is_empty() {
            return;
        }
        // A bounded observer that wants no more nodes costs no value copy and no display read.
        if self.observer.as_deref().is_none_or(|observer| !observer.wants_nodes()) {
            return;
        }
        let Some(top) = self.stack.last().cloned() else {
            return;
        };
        // A reference shows the values it holds, as a cell would show them, when it is small
        // enough to read for display; otherwise it is shown as the reference it is.
        let value = match top.core_ref() {
            CoreRef::Reference(reference)
                if matches!(reference.areas(), [area] if area.cell_count() <= 4096) =>
            {
                // These reads only show the node: the reader keeps no record of them and the
                // refusal state a later read may consult is left as it was.
                let refusal = self.reader.take_refusal();
                self.reader.display_reads(true);
                let read = if reference.areas()[0].cell_count() == 1 {
                    self.reader.value_of(reference)
                } else {
                    self.reader.values_of(reference)
                };
                self.reader.display_reads(false);
                self.reader.restore_refusal(refusal);
                read.unwrap_or(top)
            }
            _ => top,
        };
        let Some(observer) = self.observer.as_deref_mut() else {
            return;
        };
        for mark in marks {
            observer.evaluated(super::EvaluatedNode {
                span: mark.span,
                kind: mark.kind,
                binding: mark.binding.as_deref(),
                value: &value,
            });
        }
    }

    fn block_slice(
        &mut self,
        index: usize,
        cursor: &mut BlockCursor,
        remaining: &mut usize,
    ) -> Result<Option<CalcValue>, EvalFault> {
        cursor.waiting_input = None;
        if let Some(value) = &cursor.result {
            return Ok(Some(value.clone()));
        }
        let base = *cursor.base.get_or_insert(self.stack.len());
        let instance = self.instance;
        let block = &instance.plan.blocks[index];
        let mut at = cursor.at;
        while let Some(instruction) = block.get(at) {
            if *remaining == 0 {
                cursor.at = at;
                return Ok(None);
            }
            let resuming = cursor.pending.is_some()
                || cursor.pending_user.is_some()
                || cursor.child.is_some()
                || cursor.lazy.is_some();
            if !resuming && *remaining != usize::MAX {
                *remaining -= 1;
            }
            at += 1;
            // Excel 20625 (dc-mlhgn). Formula information has the
            // dimensions of the first reference area. Only a final
            // placed result can run past the edge. ROWS and COLUMNS
            // need just the extent, even if a single cell would give
            // FORMULATEXT #N/A. A failed reference has no such shape.
            if let Instruction::Call { target, argc: 1, retain, synthetic, .. } = instruction
                && matches!(
                    target.0.id(),
                    calc_catalogue::information::ISFORMULA | calc_catalogue::ported::host_facts::FORMULATEXT
                )
                && let Some(reference) = self.stack.last().and_then(CalcValue::as_reference)
                && let Some(&area) = reference.areas().first()
                && reference.areas().iter().all(|other| other.sheet() == area.sheet())
            {
                if cursor.placed_result && at == block.len() && spill_past_edge(instance.anchor.cell(), area) {
                    self.show_call(*target, *synthetic);
                    *self.stack.last_mut().unwrap() = CalcValue::error(WorksheetErrorCode::Spill);
                    self.show_nodes(index, at - 1);
                    continue;
                }
                // A call kept whole at an array place is followed by its shaping
                // ([`Instruction::FormulaTextSource`]), which the extent makes needless.
                let outer_at = at + usize::from(*retain);
                if (!*retain || matches!(block.get(at), Some(Instruction::FormulaTextSource { .. })))
                    && let Some(Instruction::Call { target: outer, argc: 1, retain: false, .. }) = block.get(outer_at)
                    && matches!(outer.0.id(), calc_catalogue::lookup::ROWS | calc_catalogue::lookup::COLUMNS)
                    // A plain stored formula also has this extent when
                    // there is only one cell to intersect.
                    && (instance.plan.form == FormulaForm::Dynamic || area.first() == area.last())
                {
                    // Pass the shape to the regular extent kernel. There
                    // is no intermediate array to display to the observer.
                    self.show_call(*target, *synthetic);
                    *self.stack.last_mut().unwrap() = CalcValue::reference(ReferenceLike::area(area));
                    at = outer_at;
                    continue;
                }
            }
            let resume = ResumePoint {
                depth: self.stack.len(),
                user_calls: self
                    .user_function_effects
                    .as_ref()
                    .map_or(0, |effects| effects.calls),
            };
            // A lazy call nests this function once per level (IF in IF): it runs here, not in
            // the step closure, whose frame holds every instruction's locals (dc-2vtgb).
            let step = if let Instruction::LazyCall {
                target,
                first_block,
                argc,
                admission,
                lifted_admission,
            } = instruction
            {
                match self.lazy_call_slice(
                    *target,
                    *first_block,
                    *argc,
                    *admission,
                    *lifted_admission,
                    &mut cursor.lazy,
                    remaining,
                ) {
                    Ok(true) => Ok(true),
                    Ok(false) => {
                        cursor.at = at - 1;
                        return Ok(None);
                    }
                    Err(fault) => Err(fault),
                }
            } else {
                (|| {
                match instruction {
                    Instruction::Literal(literal) => {
                        self.stack.push(literal.value());
                        Ok(())
                    }
                    Instruction::Omitted => {
                        self.stack.push(CalcValue::missing());
                        Ok(())
                    }
                    Instruction::Reference(reference) => {
                        self.reader.workbook_available()?;
                        self.stack.push(instance.reference(*reference));
                        Ok(())
                    }
                    Instruction::Reference3D { first, count } => {
                        self.reader.workbook_available()?;
                        self.stack.push(instance.reference_3d(*first, *count));
                        Ok(())
                    }
                    Instruction::UserCall {
                        name,
                        binding,
                        source: _,
                        argc,
                    } => {
                        if !self.user_call_slice(
                            name,
                            *binding,
                            *argc,
                            instance.plan.blocks[..index]
                                .iter()
                                .map(|block| block.len())
                                .sum::<usize>()
                                + at
                                - 1,
                            &mut cursor.pending_user,
                            (*remaining).max(1),
                        )? {
                            cursor.at = at - 1;
                            return Ok(false);
                        }
                        if *remaining != usize::MAX {
                            *remaining = 0;
                        }
                        Ok(())
                    }
                    Instruction::Call {
                        target,
                        argc,
                        retain,
                        synthetic,
                        admission,
                    } => {
                        match self.call_slice(
                            *target,
                            *argc,
                            *retain,
                            *synthetic,
                            *admission,
                            &mut cursor.pending,
                            (*remaining).max(1),
                        ) {
                            Ok(false) => {
                                cursor.at = at - 1;
                                return Ok(false);
                            }
                            Ok(true) => {
                                if target.0.is_resumable() && *remaining != usize::MAX {
                                    *remaining = 0;
                                }
                            }
                            // The operands are still in place: the fault path below decides
                            // between a wait at this instruction and a fault of the block.
                            Err(fault) => return Err(fault),
                        }
                        Ok(())
                    }
                    // Run before the closure, so that the frame this recursion nests in is small.
                    Instruction::LazyCall { .. } => unreachable!("a lazy call runs outside the step closure"),
                    Instruction::Copy(depth) => {
                        let value = self.stack[self.stack.len() - 1 - depth].clone();
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::NearZeroGuard { skip } => {
                        // Stack: left, right, result. A result worked out over one value standing
                        // for a whole array is checked where either face is a nonzero number.
                        let top = self.stack.len() - 1;
                        let nonzero = |value: &CalcValue| matches!(value.as_number(), Some(n) if n != 0.0);
                        let result = &self.stack[top];
                        if !nonzero(result) && !result.whole_face().is_some_and(nonzero) {
                            let result = self.stack.pop().expect("the operation's result");
                            self.stack.truncate(top - 2);
                            self.stack.push(result);
                            at += skip;
                        }
                        Ok(())
                    }
                    Instruction::NearZeroCheck => self.near_zero_check(),
                    Instruction::Range => {
                        let start = self.stack.len() - 2;
                        let value = self.reference_operator(&self.stack[start..], |operands| {
                            refops::range(&operands[0], &operands[1])
                        })?;
                        self.stack.truncate(start);
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::Intersect => {
                        let start = self.stack.len() - 2;
                        let value = self.reference_operator(&self.stack[start..], |operands| {
                            refops::intersect(&operands[0], &operands[1])
                        })?;
                        self.stack.truncate(start);
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::Union(count) => {
                        let start = self.stack.len() - count;
                        let value = self.reference_operator(&self.stack[start..], refops::union)?;
                        self.stack.truncate(start);
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::Implicit => {
                        // `@` works its operand out (sweep280 lookup r14 I-fresh: OFFSET's width
                        // `@1` is no 1 written).
                        let value = self.stack.pop().expect("an operand");
                        self.stack
                            .push(refops::implicit(&value, instance.anchor.cell()).worked_out());
                        Ok(())
                    }
                    Instruction::ImplicitReference => {
                        let value = self.stack.pop().expect("an operand");
                        let value = match value.core_ref() {
                            CoreRef::Reference(reference) if reference.areas().len() == 1 => {
                                refops::implicit(&value, instance.anchor.cell())
                            }
                            _ => value,
                        };
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::ImplicitResult => {
                        let value = self.stack.pop().expect("an operand");
                        let one_error = lifted_array(&value).is_some_and(|array| {
                            array.shape().rows * array.shape().cols == 1
                                && matches!(first_element(array).core_ref(), CoreRef::Error(_))
                        });
                        self.stack.push(if one_error {
                            value
                        } else {
                            refops::implicit(&value, instance.anchor.cell())
                        });
                        Ok(())
                    }
                    Instruction::HandOn => {
                        let value = handed_on(self.stack.pop().expect("LET's result"));
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::NewArray => {
                        let value = self.stack.pop().expect("TRANSPOSE's result");
                        self.stack.push(new_array(value));
                        Ok(())
                    }
                    Instruction::FormulaTextSource { boxed, own_cell } => {
                        // Excel 20625 (dc-mlhgn): even #N/A for a missing
                        // formula is an element. A failed reference instead
                        // supplies its error to INDEX before selection.
                        let value = self.stack.pop().expect("FORMULATEXT result");
                        // At an array place only a cell held as a cell keeps its shape (the
                        // formula's own cell, read by a call given no reference, is one); an
                        // area of one cell (`E2:E2`, INDIRECT's) gives its one value.
                        let held_as_cell = *own_cell || {
                            let operand = self.stack.pop().expect("FORMULATEXT operand");
                            operand.as_reference().is_some_and(|reference| {
                                reference.areas()[0].cell_count() == 1
                                    && (*boxed || reference.is_cell())
                            })
                        };
                        let source = if held_as_cell && value.as_array().is_none() {
                            let cell = CalcArray::from_rows(vec![vec![value]]).expect("one cell");
                            CalcValue::array(if *boxed { cell.boxed() } else { cell })
                        } else {
                            value
                        };
                        self.stack.push(source);
                        Ok(())
                    }
                    Instruction::Spill => self.spill(),
                    Instruction::Local(slot) => {
                        let value = self.locals[self.base + *slot as usize].clone();
                        self.stack.push(value);
                        Ok(())
                    }
                    Instruction::Store(slot) => {
                        let value = handed_on(self.stack.pop().expect("a value to store"));
                        self.locals.truncate(self.base + *slot as usize);
                        self.locals.push(value);
                        Ok(())
                    }
                    Instruction::Lambda {
                        block,
                        params,
                        required,
                        captured,
                    } => {
                        let from = self.base;
                        let closure = Closure {
                            plan: std::sync::Arc::clone(instance.plan()),
                            block: *block,
                            params: *params as usize,
                            required: *required as usize,
                            captured: self.locals[from..from + *captured as usize].into(),
                        };
                        self.stack.push(closure.into_value());
                        Ok(())
                    }
                    Instruction::Invoke { argc } => {
                        if !self.invoke_slice(*argc, &mut cursor.child, remaining)? {
                            cursor.at = at - 1;
                            return Ok(false);
                        }
                        Ok(())
                    }
                    Instruction::Function(target) => {
                        self.stack
                            .push(super::closure::FunctionValue { target: *target }.into_value());
                        Ok(())
                    }
                    Instruction::Name(target) => {
                        if cursor.child.is_none() && self.name_blocks.contains(&target.block) {
                            // A name whose evaluation reaches itself is #NAME? (Excel 16.0.20625,
                            // dc-1nbp.23: `M` = M, `K` = Sheet1!$A$1+K, `NA` = NB+1 with `NB` =
                            // NA/2); a LAMBDA a name holds calls it after that evaluation ends, and
                            // an untaken or unused use (`IF(FALSE,X,1)`, `LET(a,Z,1)`) is 1.
                            self.stack.push(CalcValue::error(WorksheetErrorCode::Name));
                            return Ok(true);
                        }
                        if cursor.child.is_none() {
                            self.check_depth()?;
                            if self.instance.plan().name_body_volatile(target.block) {
                                // Running a name whose body has the token is an event that
                                // sets true (VOLATILITY.md section 5).
                                if let Some(effects) = self.user_function_effects.as_deref_mut() {
                                    effects.volatility = super::UdfVolatility::Set(true);
                                    effects.volatility_from_name = true;
                                }
                            }
                            let name = self.start_name(target);
                            cursor.child = Some(Box::new(PendingBlock {
                                block: target.block,
                                frame: self.locals.len(),
                                stack_base: self.stack.len(),
                                cost: 0,
                                cursor: BlockCursor::default(),
                                name,
                                named: true,
                                lambda: None,
                                called: None,
                                faces: None,
                            }));
                        }
                        if !self.child_slice(&mut cursor.child, remaining, false)? {
                            cursor.at = at - 1;
                            return Ok(false);
                        }
                        Ok(())
                    }
                    Instruction::External(index) => self.external(*index),
                }?;
                Ok(true)
            })()
            };
            if matches!(step, Ok(false)) {
                return Ok(None);
            }
            if let Err(fault) = step {
                if let EvalFault::MissingInput { cell } = fault
                    && waits_for_inputs(instruction)
                    && self.reader.pending_producer(cell)
                    && self
                        .user_function_effects
                        .as_ref()
                        .map_or(0, |effects| effects.calls)
                        == resume.user_calls
                {
                    // A waiting instruction faults with its operands where it found them, so
                    // the wait rewinds the cursor only (docs/architecture/EVALUATOR_SUSPENSION.md).
                    // Were they gone, the fault would end the evaluation instead, and the engine
                    // evaluates the formula again from its start once the producer is done.
                    debug_assert_eq!(
                        self.stack.len(),
                        resume.depth,
                        "{instruction:?} consumed operands before it completed"
                    );
                    if self.stack.len() == resume.depth {
                        cursor.waiting_input = Some(cell);
                        cursor.at = at - 1;
                        return Ok(None);
                    }
                }
                self.stack.truncate(base);
                return Err(fault);
            }
            if self.observer.is_some() {
                self.show_nodes(index, at - 1);
            }
        }
        // Compile lowers every expression to instructions that leave exactly one value.
        let value = self.stack.pop().expect("a block leaves one value");
        debug_assert_eq!(self.stack.len(), base);
        cursor.at = at;
        cursor.result = Some(value.clone());
        Ok(Some(value))
    }

    /// The argument `value` as parameter `index` of `target` receives it. A parameter that takes
    /// a value receives a reference to one cell as the cell's value, and a larger range or an
    /// array as `admission` says: lifted (a range as the array of its values; a range of more
    /// than one area as #VALUE!), intersected, or refused. Any other parameter receives the
    /// argument as it is.
    fn admit(
        &self,
        target: Target,
        index: usize,
        value: CalcValue,
        admission: Admission,
    ) -> Result<CalcValue, EvalFault> {
        // A reference held in a group's cell is read as a legacy formula reads a reference
        // ([`CalcValue::group_cell_reference`]): where it intersects one, as TYPE's does
        // (`=TYPE(INDEX(GROUPBY({"a";"b"},{1;3},LAMBDA(x,A1:A2),0,0),1,2))` is 1 in row 1), the
        // reference gives its implicit intersection with the formula's cell.
        let one_value = target.0.parameter_class(index) == Some(ParameterClass::Value)
            || target
                .0
                .legacy_place(index)
                .is_some_and(|legacy| legacy.intersects_reference(false));
        // A helper's element read where one value is taken: at such a place, at a parameter of a
        // function that runs once per element (T, N), or at one that takes only a reference given
        // a value (it runs once per element then), but not as a result IFS or SWITCH chooses
        // ([`CalcValue::helper_element`]; Excel 16.0.20625, sweep280 money r10 X9, r11 X10:
        // `MAP({5;6},LAMBDA(v,N(v)))`, `T(v)` and `SUMIF(v,">0")` spill out of a group cell,
        // `IFS(TRUE,v)` and `SWITCH(1,1,v)` show 5).
        if value.is_helper_element() {
            let chosen = match target.0.traits().paired_result {
                calc_func::PairedResult::Odd => index % 2 == 1,
                calc_func::PairedResult::EvenAfterSelector => index >= 2 && index % 2 == 0,
                calc_func::PairedResult::None => false,
            };
            let per_element = target.0.traits().lift_dynamic_references
                || takes_only_a_reference(target, index) && value.as_reference().is_none();
            if !chosen && (one_value || per_element) {
                self.element_read.set(true);
            }
        }
        if value.is_group_cell_reference()
            && target.0.parameter_class(index) != Some(ParameterClass::Value)
            && one_value
        {
            let one = self.admit_value(value.clone(), Admission::IntersectAll)?;
            // A function that returns an array takes the reference's values given on as one value,
            // of which a function reads that intersection ([`CalcArray::given_as_one_value_seen_as`]):
            // its call is worked out over both ([`one_value_admitted`], [`Run::over_whole_and_one_value`]),
            // as over any array given on as one value. Of the places that intersect a reference
            // (TYPE's, TRANSPOSE's, the criteria of COUNTIF and its kin) only TRANSPOSE's belongs to
            // such a function. Excel 16.0.20625, sweep280 whole r15 ix2, fz-type, at AC1:
            // `=TRANSPOSE(INDEX(GROUPBY({"a";"b"},{1;3},LAMBDA(x,B1:C2),0,0),1,2))` spills
            // 5|6;7|8 over B1:C2 holding 5, 6, 7, 8 by columns, `=SUM(..)` of it over A1:A3 is A1's
            // value and over A1:C1 #VALUE!, and `=ROWS(..)`, `=COLUMNS(..)` of it are 1.
            if !calc_catalogue::arguments::returns_array(target.0.spelling()) {
                return Ok(one);
            }
            let reference = value.as_reference().expect("a group cell's reference");
            let values = self.reader.values_of(reference)?;
            return Ok(match values.core_ref() {
                CoreRef::Array(array) => CalcValue::array(
                    array.clone().ordinary().given_as_one_value_seen_as(one, self.one_values.next()),
                ),
                _ => one,
            });
        }
        if target.0.parameter_class(index) != Some(ParameterClass::Value) {
            return Ok(value);
        }
        // A box where the call runs once per element is lifted over ([`lifts_box`]), in a legacy
        // formula as in a dynamic-array one.
        if value.as_array().is_some_and(CalcArray::is_boxed)
            && is_lifted(target, self.instance.plan.form, index, &value)
        {
            return Ok(value);
        }
        // The W111 MROUND/QUOTIENT reference controls distinguish a true multi-cell
        // reference from an array materialized by unary plus. The retained fn2
        // Legacy controls confirm the first argument, including beneath
        // SUMPRODUCT and after INDEX; eng13 q01/q03 confirm the second.
        // A one-cell reference still supplies its value.
        if rejects_multi_cell_reference(target, index)
            && let CoreRef::Reference(reference) = value.core_ref()
            && let [area] = reference.areas()
            && area.cell_count() > 1
        {
            // A call that an array beside it repeats reads the range by turns ([`RangeTurn`]);
            // [`Self::admit_arguments`] refuses it in any other call.
            return Ok(if refuses_range_by_turns(target, index) {
                value
            } else {
                CalcValue::error(WorksheetErrorCode::Value)
            });
        }
        if calc_catalogue::arguments::bounds_computed_text(target.0.spelling()) {
            return self.admit_value(bounded_text(value), admission);
        }
        self.admit_value(value, admission)
    }

    /// `value` admitted where one value is taken; see [`Run::admit`].
    fn admit_value(&self, value: CalcValue, admission: Admission) -> Result<CalcValue, EvalFault> {
        // A boxed array (dc-h9u) gives its one value where one value is taken.
        if let CoreRef::Array(array) = value.core_ref()
            && array.is_boxed()
            && value.callable_value().is_none()
        {
            return Ok(one_value(array));
        }
        // A value carrying its whole ([`CalcValue::with_whole`]) is admitted face by face, each
        // as any value is, whichever of them is a reference: a reference is read as its cells, the
        // one value's answer carrying the whole's, so that a function that returns an array shows
        // what the call worked out over the whole's (Excel 16.0.20625, cfr2 fx-fn-82e-3, U standing
        // for 3;1;4, F1:F5 holding 10..50: `=VSTACK(N(OFFSET(F1,COUNT(U),0)),0)` and
        // `=VSTACK(OFFSET(F1,COUNT(U),0)+0,0)` spill 40;0, as `=VSTACK(OFFSET(F1,COUNT(U),0),0)`
        // does, while `=SUM(VSTACK(..))` is 20), and a value place given an error carrying a cell
        // reads the error and the cell's value (cfr2 B15-arrays, F1:F5 holding 5..9, Z1:Z5 blank:
        // `=ISBLANK(OFFSET(Z1,COUNT(U)-2,0))`, #REF! over the one value, and
        // `=ISBLANK(XLOOKUP(SUM(U),F1:F5,Z1:Z5))`, #N/A over it, are FALSE).
        if let Some(whole) = value.whole_face() {
            let whole = self.admit_value(whole.clone(), admission)?;
            let seen = self.admit_value(value.without_whole(), admission)?;
            return Ok(with_whole_face(seen, whole, self.one_values));
        }
        match value.core_ref() {
            CoreRef::Reference(reference) => {
                if let [area] = reference.areas()
                    && area.cell_count() == 1
                {
                    return self.reader.value_of(reference);
                }
                // A reference held in a group's cell gives its implicit intersection with the
                // formula's cell ([`CalcValue::group_cell_reference`]).
                let admission = if value.is_group_cell_reference() {
                    Admission::IntersectAll
                } else {
                    admission
                };
                match admission {
                    Admission::Lift => self.reader.values_of_lazily(reference),
                    Admission::IntersectAll | Admission::IntersectReferences => {
                        match refops::intersect_cell(reference, self.instance.anchor.cell()) {
                            Some(cell) => self.reader.value_of(&ReferenceLike::cell(cell)),
                            None => Ok(CalcValue::error(WorksheetErrorCode::Value)),
                        }
                    }
                    Admission::Refuse => Err(EvalFault::AreaAsValue {
                        area: reference.areas()[0],
                    }),
                }
            }
            // An array worked out over a box has no one value to intersect: it is lifted over, in a
            // legacy formula too (calc-value `CalcArray::over_box`; Excel 16.0.20625, sweep280 whole
            // r16 bx1: `=N(INDEX(5,0,0))+0` and `=ISERROR(N(INDEX(5,0,0)))` are #VALUE!).
            CoreRef::Array(array) if array.is_over_box() && value.callable_value().is_none() => Ok(value),
            CoreRef::Array(_) if value.callable_value().is_none() => match admission {
                Admission::Lift | Admission::IntersectReferences => Ok(value),
                Admission::IntersectAll => {
                    Ok(refops::implicit(&value, self.instance.anchor.cell()))
                }
                Admission::Refuse => Err(not_modelled(
                    "an array where a legacy formula takes one value",
                )),
            },
            _ => Ok(value),
        }
    }

    fn call_slice(
        &mut self,
        target: Target,
        argc: usize,
        retain: bool,
        synthetic: bool,
        admission: Admission,
        pending: &mut Option<Box<PendingCall>>,
        quantum: usize,
    ) -> Result<bool, EvalFault> {
        if let Some(call) = pending.take() {
            return self.advance_call(call, pending, quantum);
        }
        // The arguments are read where they lie and admitted into the call's own argument list;
        // the stack loses them only when the call completes (see [`ResumePoint`]).
        let start = self.stack.len() - argc;
        let mut arguments = std::mem::take(&mut *self.arguments);
        arguments.clear();
        let admitted = self.admit_arguments(target, start, argc, admission, &mut arguments);
        let (lifted, computed_blank_results, wholes) = match admitted {
            Ok(admitted) => admitted,
            Err(fault) => {
                arguments.clear();
                *self.arguments = arguments;
                return Err(fault);
            }
        };
        self.call_admitted(
            target,
            arguments,
            lifted,
            computed_blank_results,
            wholes,
            retain,
            synthetic,
            start,
            pending,
            quantum,
        )
    }

    /// Admits the `argc` arguments of `target` that start at `start` on the stack into
    /// `arguments`, leaving the stack as it is. Gives whether the call is lifted and the
    /// paired-result positions whose argument was a computed blank.
    fn admit_arguments(
        &self,
        target: Target,
        start: usize,
        argc: usize,
        admission: Admission,
        arguments: &mut Vec<CalcValue>,
    ) -> Result<(bool, Vec<usize>, Vec<(usize, CalcValue)>), EvalFault> {
        let mut lifted = false;
        let mut wholes = Vec::new();
        let form = self.instance.plan.form;
        let mut computed_blank_results = Vec::new();
        let (read_from, dropped_before, mut selectors) =
            self.read_selectors(target, start, argc, admission)?;
        for index in 0..argc {
            let value = self.operand(target, start + index);
            // Dynamic fn2 q212/q213 and Legacy eng13 q05/q06 distinguish a
            // computed Empty in a paired result from a raw blank reference.
            // Preserve that origin before value admission reads a reference. Only
            // the existing whole scalar-selection route applies this normalization.
            let paired_result = match target.0.traits().paired_result {
                calc_func::PairedResult::Odd => index % 2 == 1,
                calc_func::PairedResult::EvenAfterSelector => index >= 2 && index % 2 == 0,
                calc_func::PairedResult::None => false,
            };
            if paired_result && value.callable_value().is_none() && value.is_empty() {
                computed_blank_results.push(index);
            }
            let admitted = match selectors.get_mut(index).and_then(Option::take) {
                Some(read) => read,
                None if index < read_from && matches!(value.core_ref(), CoreRef::Reference(_))
                    || index < dropped_before =>
                {
                    CalcValue::empty()
                }
                None => self.admit(target, index, value, admission)?,
            };
            let admitted = value_box_admitted(target, form, index, admitted);
            let admitted = given_back_admitted(target, index, admitted);
            let (admitted, whole) = one_value_admitted(target, form, index, admitted);
            // A value place reads the one value's reference and the whole's as it reads any
            // reference given it ([`read_as_reference`]): a ToolPak function's a multi-cell area
            // as #VALUE! ([`rejects_multi_cell_reference`]).
            let value_place = whole.is_some() && target.0.parameter_class(index) == Some(ParameterClass::Value);
            let read = |value: CalcValue| match value.as_reference() {
                Some(_) if value_place && value.callable_value().is_none() => self.admit(target, index, value, admission),
                _ => Ok(value),
            };
            let admitted = read(admitted)?;
            let whole = whole.map(read).transpose()?;
            // A one value that is itself an array lifts only the run over the one values
            // ([`Run::over_whole_and_one_value`]); it is no array beside the others.
            let own_face = whole.is_some();
            if let Some(whole) = whole {
                wholes.push((index, whole));
            }
            lifted |= !own_face && is_lifted(target, self.instance.plan.form, index, &admitted);
            arguments.push(admitted);
        }
        let beside_worked_out = arguments
            .iter()
            .enumerate()
            .any(|(index, value)| !wholes.iter().any(|(own, _)| *own == index) && worked_out(value));
        if !wholes.is_empty() && (lifted || beside_worked_out) {
            for (index, whole) in wholes.drain(..) {
                lifted |= is_lifted(target, form, index, &whole);
                arguments[index] = whole;
            }
        }
        if refused(target, &arguments) {
            for index in 0..arguments.len() {
                if form == FormulaForm::Dynamic && kernel_lifts(target, index) {
                    let value = std::mem::replace(&mut arguments[index], CalcValue::empty());
                    arguments[index] = self.admit_value(value, Admission::Lift)?;
                }
                lifted |= is_lifted_when_refused(target, form, index, &arguments[index]);
            }
        }
        if !lifted {
            let arguments = arguments.iter_mut().enumerate();
            let wholes = wholes.iter_mut().map(|(index, whole)| (*index, whole));
            for (index, argument) in arguments.chain(wholes) {
                if range_by_turns(target, index, argument).is_some() {
                    *argument = CalcValue::error(WorksheetErrorCode::Value);
                }
            }
        }
        for index in 0..arguments.len() {
            if reference_array(&arguments[index])
                && target.0.parameter_class(index) != Some(ParameterClass::Value)
                && !(lifts_over_references(target, form)
                    && index >= usize::from(target.0.traits().lift_references_from))
                && !target.0.traits().take_reference_array
            {
                arguments[index] =
                    self.read_held_references(&arguments[index], target.0.held_references(index))?;
            }
        }
        Ok((lifted, computed_blank_results, wholes))
    }

    /// The operand of `target` at `position` on the stack. A legacy formula gives a function that
    /// does not run once per reference of an array of references its first reference (dc-b1l).
    fn operand(&self, target: Target, position: usize) -> CalcValue {
        let form = self.instance.plan.form;
        let value = &self.stack[position];
        if form == FormulaForm::Legacy
            && reference_array(value)
            && !lifts_over_references(target, form)
        {
            return value
                .as_array()
                .and_then(|array| array.get(0, 0))
                .cloned()
                .expect("a non-empty array");
        }
        value.clone()
    }

    /// The conditions of an IFS call or the expression and cases of a SWITCH call, read in turn,
    /// by position. Before them, the position from which the call reads its references as any other
    /// does (before it, a reference not read here stays unread), and the position before which a
    /// result takes no part, not even in the size of an array result.
    ///
    /// Excel reads every condition and case that is one cell, after the one that decides as well,
    /// but a range only while none has decided. It reads no result and no default: the chosen one
    /// is the result as it stands. An array among them, while none has decided, makes SWITCH read
    /// everything, and IFS its own result and all that follow; a text, which IFS cannot use as a
    /// condition, does the same there (16.0.20625, 2026-12-17: `=IFS(TRUE,1,E2,2)`,
    /// `=IFS(NA(),1,E2,2)` and `=SWITCH(1,1,2,E2,3)` in E2 are on a circular reference,
    /// `=IFS(TRUE,1,B2:E2,2)`, `=IFS(FALSE,E2,FALSE,1)` and `=SWITCH(1,1,2,5,E2,E2)` on none;
    /// `=SWITCH(1,2,E2,{1,3},5,6)` is on one, `=IFS(FALSE,E2,{1,1},1)` on none;
    /// `=IFS("x",1,TRUE,A1:A3)` spills three #VALUE!, `=IFS(FALSE,{1;2;3},"x",1)` is one, and
    /// `=IFS(FALSE,{1;2;3},{1,0},1)` is 1 and #N/A in one row).
    fn read_selectors(
        &self,
        target: Target,
        start: usize,
        argc: usize,
        admission: Admission,
    ) -> Result<(usize, usize, Vec<Option<CalcValue>>), EvalFault> {
        use calc_func::{PairedResult, Selection};
        let paired = target.0.traits().paired_result;
        let is_selector = |index: usize| match paired {
            PairedResult::Odd => index % 2 == 0,
            PairedResult::EvenAfterSelector => index == 0 || index % 2 == 1 && index + 1 < argc,
            PairedResult::None => false,
        };
        let operands = &self.stack[start..start + argc];
        if paired == PairedResult::None
            || !target.0.accepts(argc)
            || !operands.iter().any(|value| {
                matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_))
            })
        {
            return Ok((0, 0, Vec::new()));
        }
        let mut read = vec![None; argc];
        let mut decided = false;
        for index in (0..argc).filter(|index| is_selector(*index)) {
            let operand = self.operand(target, start + index);
            let is_range = matches!(operand.core_ref(), CoreRef::Reference(reference)
                if !matches!(reference.areas(), [area] if area.cell_count() == 1));
            if decided && is_range {
                continue;
            }
            let value = self.admit(target, index, operand, admission)?;
            // What a selector says is decided from its value as read, which the call then keeps:
            // no selector is read twice.
            let says = (!decided).then(|| {
                if matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
                    None
                } else {
                    let first = read[0].as_ref().unwrap_or(&value);
                    Some(target.0.selection(first, index, &value, self.numeric))
                }
            });
            read[index] = Some(value);
            match says {
                Some(None) => {
                    let dropped_before = if paired == PairedResult::Odd { index } else { 0 };
                    return Ok((dropped_before, dropped_before, read));
                }
                Some(Some(Selection::Decided)) => decided = true,
                Some(Some(Selection::Unusable)) => return Ok((index, index, read)),
                Some(Some(Selection::Next)) | None => {}
            }
        }
        Ok((argc, 0, read))
    }

    /// `array`, an array of references, with each reference it holds read as `how` says
    /// ([`HeldReferences`], dc-b1l); refused where how the function reads one is not measured.
    fn read_held_references(
        &self,
        array: &CalcValue,
        how: HeldReferences,
    ) -> Result<CalcValue, EvalFault> {
        let array = array.as_array().expect("an array of references");
        let mut cells = Vec::with_capacity(array.cell_count());
        for element in array.iter_row_major() {
            let CoreRef::Reference(reference) = element.core_ref() else {
                cells.push(element.clone());
                continue;
            };
            cells.push(match how {
                HeldReferences::Refuse => {
                    return Err(not_modelled_by(
                        "an array of references given to a function whose handling of one is not measured",
                        "dc-b1l",
                    ));
                }
                HeldReferences::FirstCell => {
                    let first = reference.areas()[0].first();
                    match self.reader.value_of(&ReferenceLike::cell(first))? {
                        value if matches!(value.core_ref(), CoreRef::Missing) => CalcValue::empty(),
                        value => value,
                    }
                }
                HeldReferences::NoNumber => {
                    CalcValue::text(calc_func::value::ExcelText::from_utf16_code_units(Vec::new()))
                }
                HeldReferences::ValueError => CalcValue::error(WorksheetErrorCode::Value),
                HeldReferences::NumError => CalcValue::error(WorksheetErrorCode::Num),
                HeldReferences::NaError => CalcValue::error(WorksheetErrorCode::NA),
                HeldReferences::Kept => element.clone(),
                HeldReferences::OneCell => match reference.areas() {
                    [area] if area.cell_count() == 1 => {
                        match self.reader.value_of(&ReferenceLike::cell(area.first()))? {
                            value if matches!(value.core_ref(), CoreRef::Missing) => {
                                CalcValue::empty()
                            }
                            value => value,
                        }
                    }
                    _ => CalcValue::error(WorksheetErrorCode::Value),
                },
            });
        }
        Ok(CalcValue::array(
            CalcArray::new(array.shape(), cells).expect("the array's own shape"),
        ))
    }

    /// Runs `target` on its admitted `arguments`, whose operands still start at `start` on the
    /// stack. On completion the operands are popped, or with `retain` replaced by the admitted
    /// arguments, and the result is pushed; on a fault or suspension the stack is unchanged.
    #[allow(clippy::too_many_arguments)]
    fn call_admitted(
        &mut self,
        target: Target,
        mut arguments: Vec<CalcValue>,
        mut lifted: bool,
        computed_blank_results: Vec<usize>,
        wholes: Vec<(usize, CalcValue)>,
        retain: bool,
        synthetic: bool,
        start: usize,
        pending: &mut Option<Box<PendingCall>>,
        quantum: usize,
    ) -> Result<bool, EvalFault> {
        // A scalar IFS/SWITCH selection returns the chosen result whole. Unused result
        // arrays must not enlarge it (the recorded w090 successor cases).
        let whole_result = (lifted || !computed_blank_results.is_empty())
            && target.0.selects_whole_result(&arguments, self.numeric);
        if whole_result {
            // Only a final infix `+` or `-` retains its arguments, and it selects no result.
            debug_assert!(!retain, "a whole-result selection retains no arguments");
            lifted = false;
            for index in computed_blank_results {
                arguments[index] = CalcValue::number(0.0);
            }
        }
        // The chosen result is the operand itself, a reference included (in a legacy formula the
        // first reference of an array of references, [`Run::operand`]); only the selectors were
        // read as values. The kernel still runs over them, as in every call. The reference is
        // given back as the cells it covers, a cell as an area of one cell (Excel 16.0.20625,
        // sweep280 lookup r14 A-kind, E2 a constant: `=ROWS(-FORMULATEXT(SWITCH(1,1,E2)))` and
        // `=ROWS(-FORMULATEXT(IFS(TRUE,E2)))` are #N/A as over E2:E2, where CHOOSE and IF keep E2
        // a cell and give 1).
        let chosen_reference = (!lifted)
            .then(|| target.0.selected_result(&arguments, self.numeric))
            .flatten()
            .map(|index| self.operand(target, start + index))
            .and_then(|operand| {
                let reference = operand.as_reference()?;
                Some(if reference.is_cell() {
                    CalcValue::reference(reference.as_area())
                } else {
                    operand.clone()
                })
            });
        if let Some(reference) = chosen_reference {
            let completed = self
                .eager(target, &arguments, synthetic)
                .map(|_| self.complete_call(target, start, retain, &arguments, reference));
            arguments.clear();
            *self.arguments = arguments;
            return completed.map(|()| true);
        }
        // A function that returns an array, or whose answer may be a reference or a LAMBDA one of
        // its arguments gave (IFS, SWITCH), shows its answer over the whole (sweep280 whole r15
        // sw1, sw2, U standing for 2;7;5;1: `=SWITCH(COUNT(U),1,"one",4,"four")` is four and
        // `=IFS(TRUE,SUM(U))` 15, while `=CHOOSE(1,SUM(U))`, `=IF(TRUE,SUM(U))` and
        // `=MATCH(SUM(U),{2;15},0)` show the one value's answer).
        if !lifted
            && !wholes.is_empty()
            && (calc_catalogue::arguments::returns_array(target.0.spelling())
                || target.0.result_form() == calc_func::ResultForm::MayBeEither
                || index_picks_row_or_column(target, &arguments)
                || wholes.iter().any(|(index, _)| {
                    works_out_both(target, self.instance.plan.form, *index, &self.stack[start + *index])
                }))
        {
            // What a place that takes only a reference works out is read as IFERROR's is, with no
            // mark (`=LET(t,..,ROWS(ISFORMULA(t)*1))` 4; sweep280 whole r14 isf3).
            let through = wholes.iter().any(|(index, _)| {
                !takes_only_a_reference(target, *index)
                    && self.stack[start + *index].as_array().is_some_and(CalcArray::is_one_value_through_reference)
            });
            let source = earliest_one_value(&self.stack[start..]).cloned();
            let value = self.over_whole_and_one_value(target, &arguments, wholes, synthetic, through)
                .map(|value| made_as(value, source.as_ref()));
            let completed = value.map(|value| self.complete_call(target, start, retain, &arguments, value));
            arguments.clear();
            *self.arguments = arguments;
            return completed.map(|()| true);
        }
        if !lifted && !wholes.is_empty() && !target.0.is_resumable() {
            // A final `+` or `-` retains its operands as it was worked out over them, each carrying
            // its whole ([`CalcValue::with_whole`]), so that its check adjusts each face by that
            // face's left operand ([`Run::near_zero_check`]).
            let retained = retain.then(|| {
                let mut retained = arguments.clone();
                for (index, whole) in &wholes {
                    retained[*index] = retained[*index].clone().with_whole(whole.clone());
                }
                retained
            });
            let value = self.over_both_faces(target, &arguments, wholes, synthetic);
            let retained = retained.as_deref().unwrap_or(&arguments);
            let completed = value.map(|value| self.complete_call(target, start, retain, retained, value));
            arguments.clear();
            *self.arguments = arguments;
            return completed.map(|()| true);
        }
        if !lifted && target.0.is_resumable() {
            let call = Box::new(PendingCall {
                target,
                arguments,
                scratch: self.calls.pop().unwrap_or_default(),
                callback: Callback::default(),
                waiting_input: None,
                synthetic,
                retain,
                start,
            });
            return self.advance_call(call, pending, quantum);
        }
        let value = if lifted && chooses(target) && arguments.iter().any(chosen_one_value) {
            // As for IF and CHOOSE ([`Run::lazy_finish`]): SWITCH and IFS lifted over their
            // conditions, choosing an array given on as one value, are worked out over the whole and
            // over the one value (sweep280 whole r11 ch1: `=ROWS(SWITCH({1},1,t))` and
            // `=ROWS(IFS({TRUE},t))` are 1).
            self.lifted(target, &one_value_faces(&arguments, false), synthetic).and_then(|shown| {
                let seen = self.lifted(target, &one_value_faces(&arguments, true), synthetic)?;
                Ok(made_as(shown_with_seen(shown, seen, self.one_values), earliest_one_value(&arguments)))
            })
        } else if lifted {
            self.lifted(target, &arguments, synthetic)
        } else if target.0.traits().paired_result != calc_func::PairedResult::None {
            self.eager(target, &arguments, synthetic).map(|value| switched_on(value, self.one_values))
        } else {
            self.eager(target, &arguments, synthetic)
        };
        let completed = value.map(|value| self.complete_call(target, start, retain, &arguments, value));
        arguments.clear();
        *self.arguments = arguments;
        completed.map(|()| true)
    }

    /// A call's completion: its operands from `start` on are popped, or with `retain` replaced
    /// by its admitted `arguments` (the final-sum check reads them), and `value` is pushed.
    fn complete_call(
        &mut self,
        target: Target,
        start: usize,
        retain: bool,
        arguments: &[CalcValue],
        value: CalcValue,
    ) {
        if retain {
            self.stack[start..].clone_from_slice(arguments);
        } else {
            self.stack.truncate(start);
        }
        // A function's or an operator's answer is worked out ([`CalcValue::worked_out`]), even one
        // it gives back as it was given (Excel 16.0.20625, sweep280 lookup r14 G-one, H-one and
        // I-fresh: OFFSET's height `--1`, `1+0`, `ABS(1)`, `N(1)`, `+(1)` and `+LET(w,1,w)` is no 1
        // written, while `+1` and `(+1)` are, the sign being the literal's own).
        self.stack.push(passed_on(arguments, given_on(target, value.worked_out())));
    }

    fn advance_call(
        &mut self,
        mut call: Box<PendingCall>,
        pending: &mut Option<Box<PendingCall>>,
        quantum: usize,
    ) -> Result<bool, EvalFault> {
        call.waiting_input = None;
        let result = self.eager_chunk(
            call.target,
            &call.arguments,
            call.synthetic,
            &mut call.scratch,
            &mut call.callback,
            quantum,
        );
        if matches!(result, Ok(None)) {
            *pending = Some(call);
            return Ok(false);
        }
        if let Err(EvalFault::MissingInput { cell }) = result
            && call.scratch.reads_again()
            && self.reader.pending_producer(cell)
        {
            call.waiting_input = Some(cell);
            *pending = Some(call);
            return Ok(false);
        }
        let completed = result.map(|value| {
            let value = value.expect("terminal call has a result");
            self.complete_call(call.target, call.start, call.retain, &call.arguments, value)
        });
        call.arguments.clear();
        *self.arguments = call.arguments;
        call.scratch.abandon();
        self.calls.push(call.scratch);
        completed.map(|()| true)
    }

    /// A function that returns an array, given one value standing for a whole array at the
    /// positions of `wholes` ([`one_value_admitted`]), runs over the whole arrays there and over
    /// the one values in `arguments`: its answer is the first, given on as one value of which a
    /// function reads the second ([`calc_catalogue::arguments::returns_array`]). Out of line, so
    /// that it adds nothing to the frame of [`Run::call_admitted`] on the recursive eval path.
    #[inline(never)]
    fn over_whole_and_one_value(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        wholes: Vec<(usize, CalcValue)>,
        synthetic: bool,
        through: bool,
    ) -> Result<CalcValue, EvalFault> {
        let form = self.instance.plan.form;
        let seen = if (0..arguments.len()).any(|index| is_lifted(target, form, index, &arguments[index])) {
            self.lifted(target, arguments, synthetic)?
        } else {
            self.eager(target, arguments, synthetic)?
        };
        let lifts = wholes.iter().any(|(index, value)| is_lifted(target, form, *index, value));
        let per_element = wholes.iter().any(|(index, value)| runs_per_element(target, form, *index, value));
        let mut whole = arguments.to_vec();
        for (index, value) in wholes {
            whole[index] = value;
        }
        // A place that takes only a reference runs once per element of the whole array.
        let shown = if lifts {
            self.lifted(target, &whole, synthetic)?
        } else {
            self.eager(target, &whole, synthetic)?
        };
        // A function that returns an array, answering a cell held as a cell over either face and
        // no array over the whole, is read as any other function answering one
        // ([`Run::over_both_faces`]): it shows the one value's answer (Excel 16.0.20625, sweep280
        // whole r15 sw2, r16 rf1 to rf3, U standing for 3;1;4 or 2;6;3, A1:A6 holding 10..60 and
        // B1:B6 1..6: `=XLOOKUP(COUNT(U),B1:B4,A1:A4)`, its `+0` and
        // `=XLOOKUP(COUNT(U),B1:B6,A1:A6,"none")` are 10, `=ROW(..)` of it is 1, and
        // `=XLOOKUP(SUM(U),B1:B5,A1:A5)`, #N/A over the whole, is 30). Where XLOOKUP answers an
        // area of one cell (its arrays not both written, [`CalcValue::written_reference`]) or a
        // value, it shows the whole's (`=XLOOKUP(COUNT(U),{1;2;3;4;5},A1:A5)` and
        // `=XLOOKUP(COUNT(U),B1:B5,{10;20;30;40;50})` 30, `=XLOOKUP(SUM(U),{3;8},A1:A2)` 20).
        let cell = |value: &CalcValue| {
            value.callable_value().is_none() && value.as_reference().is_some_and(ReferenceLike::is_cell)
        };
        if calc_catalogue::arguments::returns_array(target.0.spelling())
            && shown.as_array().is_none()
            && (cell(&seen) || cell(&shown))
        {
            return Ok(with_whole_face(seen, shown, self.one_values));
        }
        // A reference the call gives over the whole array (XLOOKUP's return range) shows its values
        // (`=XLOOKUP(5,t,A1:A3)` is A3's value; sweep280 whole r10 vs6). Where the one value's answer
        // is a reference too, it carries the whole's, as [`Run::both_faces`] gives it, so that a place
        // that takes one reference reads where the whole's cells are ([`whole_read_where`]; Excel
        // 16.0.20625, cfr2 fx-fn-ff0-1, fx-fn-x02-1, U standing for 3;1;4:
        // `=ROW(INDEX(A1:A5,COUNT(U)))` and `=ROW(INDEX(A1:A6,COUNT(U)))` are 3).
        // Only where the one value's answer is a reference too: an error over the one value, where
        // the whole gives a cell, is shown and read, carrying the whole's cell, as
        // [`Run::both_faces`] gives it (Excel 16.0.20625, cfr2 fx-fn-ff0-3, A1:A5 holding 10..50:
        // `=INDEX(INDIRECT("A1:A"&COUNT(U)),3)` is #REF!, INDEX(A1:A1,3), and so are `=ROW(..)` of
        // it and `=TYPE(..)` 16, while `=CELL("contents",..)` of it, CELL showing the whole's
        // answer, is A3's 30). An area the whole gives shows its cells over that error, as
        // [`Run::both_faces`] shows one (cfr2 fx-fn-s7s-1, A1:A5 holding 10..50:
        // `=TRIMRANGE(OFFSET(A1,COUNT(U)-2,0,2))`, TRIMRANGE(#REF!) over the one value, spills
        // 20;30 as `=OFFSET(A1,COUNT(U)-2,0,2)` does).
        if matches!(seen.core_ref(), CoreRef::Error(_))
            && seen.callable_value().is_none()
            && shown.as_reference().is_some_and(ReferenceLike::is_cell)
            && shown.callable_value().is_none()
        {
            return Ok(with_whole_face(seen, shown, self.one_values));
        }
        let (shown, seen) = match shown.as_reference() {
            Some(reference) if shown.callable_value().is_none() => {
                (self.reader.values_of(reference)?, carrying_whole_reference(seen, shown.clone()))
            }
            _ => (shown, seen),
        };
        // An error both faces give is that error, one value, not an array (sweep280 whole r15 ix2, t
        // standing for 40;50;60;70: `=TYPE(INDEX(t,4))` 64 but `=TYPE(INDEX(t,5))` 16; r10 ie1,
        // stats r9 grp1: `=SUM(IFERROR(EXPAND(t,2),0))` 0, `=MMULT(TRANSPOSE(..{1,2,3}..),5)` #VALUE!).
        if matches!(shown.core_ref(), CoreRef::Error(_)) && shown.callable_value().is_none() && shown == seen {
            return Ok(shown);
        }
        let shown = match shown.core_ref() {
            CoreRef::Array(array) if shown.callable_value().is_none() => array.clone(),
            _ => CalcArray::from_scalar(shown),
        };
        // Worked out once per element, it is read as what IFERROR works out over such an array
        // ([`Run::over_one_value`]): an aggregate place reads the whole (Excel 16.0.20625, sweep280
        // whole r14 isf2, t standing for 9;3;4 or 7;3: `=LET(t,..,COUNTA(ISFORMULA(t)))` 3 and
        // `=LET(t,..,TYPE(ISFORMULA(t)))` 64, while `=ROWS(..)` and `=COLUMNS(..)` of it are #VALUE!).
        // What a call run once per element works out keeps the mark of an array given on through a
        // reference (`=ROWS(N(N(IF(TRUE,t))))` 1, `=ROWS(N(IF(TRUE,t))*2)` 1; sweep280 whole r14 vf1,
        // vf2); what an array function works out is marked by its call ([`given_on`]).
        let shown = shown.given_as_one_value_seen_as(seen, self.one_values.next());
        Ok(CalcValue::array(if per_element {
            shown.worked_out_as_one_value().given_on_by(through, false)
        } else {
            shown
        }))
    }

    /// Any other call given one value standing for a whole array at the positions of `wholes`
    /// ([`one_value_admitted`]) runs over the one values in `arguments` and over the whole arrays
    /// there: its answer is the first, carrying the second ([`with_whole_face`]).
    fn over_both_faces(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        wholes: Vec<(usize, CalcValue)>,
        synthetic: bool,
    ) -> Result<CalcValue, EvalFault> {
        let form = self.instance.plan.form;
        let seen = self.eager(target, arguments, synthetic)?;
        let lifts = wholes.iter().any(|(index, value)| is_lifted(target, form, *index, value));
        let mut whole = arguments.to_vec();
        for (index, value) in wholes {
            whole[index] = value;
        }
        let whole = if lifts { self.lifted(target, &whole, synthetic)? } else { self.eager(target, &whole, synthetic)? };
        self.both_faces(seen, whole)
    }

    /// `seen`, what a call or a reference operator worked out over the one values, and `whole`,
    /// what it worked out over the whole arrays, as it gives them on ([`Run::over_both_faces`]).
    fn both_faces(&self, seen: CalcValue, whole: CalcValue) -> Result<CalcValue, EvalFault> {
        // A reference held as an area that the call gives over the whole shows its cells, as a
        // function that returns an array shows its answer over the whole, and a function reading
        // the call sees the one value's reference (both faces' one reference is that reference);
        // one held as a cell shows the one value's. Excel 16.0.20625, sweep280 whole r15 sw2, r16
        // rf1, U standing for 3;1;4, A1:A5 holding 10..50: `=INDIRECT("A"&COUNT(U))` and
        // `=INDIRECT("A"&COUNT(U))+0` are 30, `=INDIRECT("A1:A"&COUNT(U))` and
        // `=OFFSET(A1,0,0,COUNT(U))` spill 10;20;30, `=OFFSET(A1:A1,COUNT(U),0)` is 40 and
        // `=OFFSET(A1,COUNT(U),0,2,1)` spills 40;50, while `=SUM(OFFSET(A1,0,0,COUNT(U)))` is 10,
        // and `=OFFSET(A1,COUNT(U),0)`, `=OFFSET(A1,COUNT(U),0,1,1)` and
        // `=OFFSET(C1,COUNT(U),-2)`, cells, are 20; sweep280 whole r15 sw1, shown-face2, over A1:A4
        // = 10, 20, 30, 40: `=OFFSET(A1:A2,COUNT(U),0)` spills 40;0. This one rule stands for both
        // the area of more than one cell (spilling as any array answer over the whole does,
        // [`with_whole_face`]) and the area of one cell written as an area. The one value carries
        // the whole's reference ([`CalcValue::with_whole`]), which a place that takes one reference
        // reads ([`whole_read_where`]). The range operator gives such an area over a whole's cell
        // ([`Run::reference_operator`]). The whole's area shows wherever the one value's answer is
        // not that same area, an error included: a function reading the call sees the error (Excel
        // 16.0.20625, cfr2 fx-fn-3q9-2, A1:A5 holding 10..50: `=OFFSET(A1,COUNT(U)-2,0,2)`,
        // OFFSET(A1,-1,0,2) over the one value, `=OFFSET(A1:A2,COUNT(U)-2,0)` and
        // `=INDIRECT("A"&(COUNT(U)-1)&":A"&COUNT(U))`, INDIRECT("A0:A1"), spill 20;30, while
        // `=ROWS(..)` and `=SUM(..)` of that OFFSET are #REF!, `=COUNT(..)` 0 and `=TYPE(..)` 64).
        // A cell the whole gives shows the one value's error ([`Run::over_whole_and_one_value`]).
        let area = whole
            .as_reference()
            .filter(|reference| !reference.is_cell() && whole.callable_value().is_none())
            .filter(|reference| seen.as_reference() != Some(*reference));
        if let Some(reference) = area {
            let shown = self.reader.values_of(reference)?;
            let shown = match shown.core_ref() {
                CoreRef::Array(array) if shown.callable_value().is_none() => array.clone(),
                _ => CalcArray::from_scalar(shown),
            };
            let seen = seen.without_whole().with_whole(whole.clone().without_whole());
            let shown = shown.given_as_one_value_seen_as(seen, self.one_values.next());
            return Ok(CalcValue::array(shown));
        }
        Ok(with_whole_face(seen, whole, self.one_values))
    }

    /// A reference operator, `operate`, over `operands`. One that carries the whole's reference,
    /// what a call worked out over one value standing for a whole array gave over the whole
    /// ([`reference_faces`]), makes the operator work out over both, as a call given it is
    /// ([`Run::both_faces`]): it shows what it gives over the whole's references, and a function
    /// reading it sees what it gives over the one values'. Excel 16.0.20625, U standing for 3;1;4
    /// or 4;2;5;1, A1:A6 holding 10..60 and B1:B6 1..6: cfr2 fx-fn-178-1, fx-fn-ff0-1:
    /// `=INDIRECT("A"&COUNT(U)):A5` spills 30;40;50 and `=CELL("address",..)` of it is $A$3,
    /// while `=SUM(..)` of it is 150 and `=ROWS(..)` 5; fx-fn-b9u-2:
    /// `=XLOOKUP(COUNT(U),B1:B6,A1:A6):A6` spills 40;50;60, while the XLOOKUP alone shows A1's 10.
    fn reference_operator(
        &self,
        operands: &[CalcValue],
        operate: impl Fn(&[CalcValue]) -> CalcValue,
    ) -> Result<CalcValue, EvalFault> {
        let faces: Vec<_> = operands.iter().map(reference_faces).collect();
        if faces.iter().all(Option::is_none) {
            return Ok(operate(operands));
        }
        let face = |whole: bool| -> Vec<CalcValue> {
            operands
                .iter()
                .zip(&faces)
                .map(|(operand, faces)| match faces {
                    Some((_, face)) if whole => face.clone(),
                    Some((seen, _)) => seen.clone(),
                    None => operand.clone(),
                })
                .collect()
        };
        self.both_faces(operate(&face(false)), operate(&face(true)))
    }

    /// IFERROR or IFNA (`target`) over `first`, an array given on as one value, with `fallback`
    /// not an array: worked out over the whole array, which spills, and over the one value, given
    /// on marked as worked out ([`CalcArray::worked_out_as_one_value`]): a function that aggregates
    /// reads the whole, one that takes an array at the root the one value ([`one_value_admitted`]).
    /// Excel 16.0.20625, sweep280 whole r11 ie6, ie7, t the one-value column 5;1;8;3, X =
    /// IFERROR(TAKE(t,-2),0): `=SUM(X)` 11, `=MEDIAN(X)` 5.5, `=MATCH(3,X,0)` 2, `=VLOOKUP(3,X,1,0)`
    /// 3, `=CONCAT(X)` 83, while `=ROWS(X)` 1, `=SUM(UNIQUE(X))` 5, `=SUM(DROP(X,1))` #CALC!,
    /// `=SUMPRODUCT(X,{1;1})` #VALUE! and `=XMATCH(1,X)` #N/A read IFERROR(5,0), and `=VSTACK(X,1)`
    /// spills 8;3;1 (its whole) while `=ROWS(..)` of it is 2.
    fn over_one_value(
        &mut self,
        target: Target,
        first: CalcValue,
        fallback: CalcValue,
    ) -> Result<CalcValue, EvalFault> {
        let array = first.as_array().expect("an array given on as one value");
        let seen = one_value(array);
        let whole = CalcValue::array(array.clone().ordinary());
        let shown = self.lifted_lazy(target, &[whole, fallback.clone()])?;
        // The one value is what a function reads, not an array worked out beside it
        // ([`worked_out`]).
        let seen = match lifted_array(&seen) {
            Some(_) => match self.lifted_lazy(target, &[seen, fallback])? {
                value if value.callable_value().is_some() => value,
                value => match value.as_array() {
                    Some(array) => CalcValue::array(array.clone().ordinary()),
                    None => value,
                },
            },
            None => self.lazy_once(target, &[seen, fallback])?,
        };
        let shown = match shown.core_ref() {
            CoreRef::Array(array) if shown.callable_value().is_none() => array.clone().ordinary(),
            _ => CalcArray::from_scalar(shown),
        };
        Ok(CalcValue::array(shown.given_as_one_value_seen_as(seen, self.one_values.next()).made_as(array).worked_out_as_one_value()))
    }

    /// Runs the eager entry `target` on `arguments` once.
    fn eager(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        synthetic: bool,
    ) -> Result<CalcValue, EvalFault> {
        // A reference expression can yield a computed value instead
        // (dc-mlhgn). ISFORMULA and FORMULATEXT propagate its error or
        // give #VALUE!, both for a scalar and for each lifted element.
        if target.0.traits().lift_computed_array
            && target.0.parameter_class(0) == Some(ParameterClass::Reference)
            && let [value] = arguments
            && value.as_reference().is_none()
        {
            self.show_call(target, synthetic);
            return Ok(match value.core_ref() {
                CoreRef::Error(_) if value.callable_value().is_none() => value.clone(),
                _ => CalcValue::error(WorksheetErrorCode::Value),
            });
        }
        let mut scratch = self.calls.pop().unwrap_or_default();
        let (stack, locals) = (self.stack.len(), self.locals.len());
        let mut callback = Callback::default();
        let result = self.eager_chunk(
            target,
            arguments,
            synthetic,
            &mut scratch,
            &mut callback,
            usize::MAX,
        );
        scratch.abandon();
        self.calls.push(scratch);
        match result? {
            Some(value) => Ok(value),
            None => {
                self.stack.truncate(stack);
                self.locals.truncate(locals);
                Err(abandoned(callback.child.as_deref()))
            }
        }
    }

    fn eager_chunk(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        synthetic: bool,
        scratch: &mut FunctionCallScratch,
        child: &mut Callback,
        quantum: usize,
    ) -> Result<Option<CalcValue>, EvalFault> {
        let mut arguments: std::borrow::Cow<'_, [CalcValue]> =
            match self.lazy_reference(target, arguments)? {
                Some(converted) => std::borrow::Cow::Owned(converted),
                None => std::borrow::Cow::Borrowed(arguments),
            };
        // Each element the call turns out to use is worked out, and the call planned again.
        loop {
            let (planned, search, held) = match unread_plan(target, &arguments) {
                Ok(UnreadPlan::AsGiven) => (None, None, None),
                Ok(UnreadPlan::Run { arguments, search, held }) => (Some(arguments), search, held),
                Err(fault) => {
                    arguments = std::borrow::Cow::Owned(self.supplied(&arguments, fault)?);
                    continue;
                }
            };
            let given = planned.as_deref().unwrap_or(&arguments);
            let count = given
                .first()
                .and_then(CalcValue::as_array)
                .map_or(0, CalcArray::cell_count);
            let result = match self.eager_given(target, given, synthetic, scratch, child, quantum) {
                // The kernel used an element not read yet (a search probed it): it is read as the
                // plan's elements are, and the call planned again.
                Err(fault) if asks_for_unread(&fault, &arguments) => {
                    arguments = std::borrow::Cow::Owned(self.supplied(&arguments, fault)?);
                    continue;
                }
                result => result?,
            };
            // An element-by-element result holds the elements not read yet where they were.
            if let (Some(value), Some(held)) = (&result, &held) {
                let Some(array) = value.as_array().filter(|array| array.cell_count() == count)
                else {
                    let cell = held[0].1.unread_cell().expect("an element not read yet");
                    let fault = EvalFault::MissingInput { cell };
                    arguments = std::borrow::Cow::Owned(self.supplied(&arguments, fault)?);
                    continue;
                };
                let mut cells: Vec<CalcValue> = array.iter_row_major().cloned().collect();
                for (at, element) in held {
                    let run = DeferredRun::Eager { over_references: false };
                    cells[*at] = Deferred::element(target, std::slice::from_ref(element), run);
                }
                return Ok(Some(CalcValue::array(
                    array.with_cells(cells).expect("the same cells"),
                )));
            }
            // A search that found nothing before the element not read yet goes on to it.
            if let (Some(value), Some((cell, not_found))) = (&result, &search)
                && value.representation_eq(not_found)
            {
                let fault = EvalFault::MissingInput { cell: *cell };
                arguments = std::borrow::Cow::Owned(self.supplied(&arguments, fault)?);
                continue;
            }
            return Ok(result);
        }
    }

    /// A range given to SORTBY, FILTER, TRANSPOSE, CHOOSECOLS, WRAPROWS, WRAPCOLS, EXPAND, SORT or
    /// UNIQUE as the data they move or compare ([`compared_plan`]) that holds the formula's own
    /// cell, read as its values when that cell is not read yet (dc-n15y2, batches c6, c11 and c12
    /// of 2026-12-17/18: `=INDEX(SORTBY(B2:E2,{1,2,3,4}),1,1)` is B2 and
    /// `=SUM(CHOOSECOLS(B2:E2,1,2))` B2+C2 where E2 is the formula's cell; sweep280 money r13 SP4:
    /// `=INDEX(WRAPCOLS(B30:E30,2),1,1)+B30` in E30 takes B30's new value, 40); otherwise the
    /// function is given the range, and reads it itself (TOCOL and CHOOSEROWS do, r13 OC41:
    /// `=ROWS(TOCOL(C2:E2))+B2` and `=COLUMNS(CHOOSEROWS(C5:E5,1))+B5` keep B's old value).
    fn lazy_reference(
        &self,
        target: Target,
        arguments: &[CalcValue],
    ) -> Result<Option<Vec<CalcValue>>, EvalFault> {
        if !matches!(
            target.0.spelling(),
            "SORTBY" | "FILTER" | "TRANSPOSE" | "CHOOSECOLS" | "WRAPROWS" | "WRAPCOLS" | "EXPAND"
                | "SORT" | "UNIQUE"
        ) {
            return Ok(None);
        }
        let Some(reference) = arguments.first().and_then(CalcValue::as_reference) else {
            return Ok(None);
        };
        let [area] = reference.areas() else {
            return Ok(None);
        };
        if area.cell_count() < 2 || !area.contains(self.instance.anchor.cell()) {
            return Ok(None);
        }
        // A range too large to read as values is given as it is.
        let Ok(values) = self.reader.values_of_lazily(reference) else {
            return Ok(None);
        };
        if first_unread(&values).is_none() {
            return Ok(None);
        }
        let mut given = arguments.to_vec();
        given[0] = values;
        Ok(Some(given))
    }

    /// [`Self::eager_chunk`] on arguments whose elements not read yet the call may be given.
    fn eager_given(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        synthetic: bool,
        scratch: &mut FunctionCallScratch,
        child: &mut Callback,
        quantum: usize,
    ) -> Result<Option<CalcValue>, EvalFault> {
        // A LAMBDA or function value, or an array of them (`HSTACK(SUM,MAX)`, dc-h9u).
        let callable = |value: &CalcValue| {
            value.callable_value().is_some()
                || matches!(value.core_ref(), CoreRef::Array(array)
                    if array.iter_row_major().any(|element| element.callable_value().is_some()))
        };
        if arguments.iter().any(callable) {
            return self
                .eager_with_callables(target, arguments, synthetic, scratch, child, quantum);
        }
        if target.0.traits().computed_criteria {
            // A D function does not run inside a D function's criterion: it is #VALUE! there,
            // although a reference to a cell that holds one reads its value (Excel 16.0.20625,
            // 2026-12-17: `=ERROR.TYPE(DSUM($A$1:$B$4,2,$D$1:$D$2))=3` holds for every record).
            if self.criterion {
                self.show_call(target, synthetic);
                return Ok(Some(CalcValue::error(WorksheetErrorCode::Value)));
            }
            return self
                .eager_with_callables(target, arguments, synthetic, scratch, child, quantum);
        }
        if target.0.spelling() == "INDIRECT" {
            self.reader.workbook_available()?;
        }
        self.reader.clear_refusal();
        let mut text = self.catalog.map(|catalog| TextBinding {
            catalog,
            reader: self.reader,
            anchor: self.instance.anchor,
            resolved: Vec::new(),
        });
        let result = {
            let mut cells = ReaderCells::new(self.reader);
            let mut host = ReaderHost {
                shared: self.reader,
            };
            let environment = self.reader.environment();
            let mut draws = self.random.map(RandomDraws);
            let mut week = self.week.map(WeekView);
            let mut services = call_services(
                self.numeric,
                &mut cells,
                draws.as_mut(),
                week.as_mut(),
                &mut host,
                environment.as_ref(),
                self.reader.lotus_evaluation(),
                self.float_status,
                self.one_values,
            );
            if let Some(text) = text.as_mut() {
                services = services.with_reference_text(text);
            }
            if let Some(observer) = self.conditional.as_mut() {
                services = services.with_conditional_observer(&mut **observer);
            }
            invoke_slice(
                target.0,
                &mut Evaluated(arguments),
                &mut services,
                scratch,
                quantum,
            )
        };
        let result = result.map_err(|fault| self.function_fault(fault));
        // A call that waits runs again from its start: its events are shown when it completes,
        // not on the attempt the wait ends (see [`ResumePoint`]); so does one that used an element
        // not read yet.
        if !matches!(&result, Err(fault) if self.would_wait(fault) || asks_for_unread(fault, arguments)) {
            for area in text.map(|text| text.resolved).unwrap_or_default() {
                self.show_resolved(target, area);
            }
            if !matches!(result, Ok(None)) {
                self.show_call(target, synthetic);
            }
        }
        result
    }

    /// Runs the eager entry `target` once on `arguments`, with the services' callables calling
    /// LAMBDA values (MAP, REDUCE and the other helpers call theirs) and the formulas of a D
    /// function's criteria through this evaluation. A LAMBDA call that stops with a fault stops the
    /// entry's call, and the fault is the evaluation's. No reference text is bound for such a
    /// call: no entry that takes a LAMBDA, and no D function, resolves reference text.
    fn eager_with_callables(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        synthetic: bool,
        scratch: &mut FunctionCallScratch,
        child: &mut Callback,
        quantum: usize,
    ) -> Result<Option<CalcValue>, EvalFault> {
        let reader = self.reader;
        let numeric = self.numeric;
        let random = self.random;
        let week = self.week;
        let float_status = self.float_status;
        let one_values = self.one_values;
        reader.clear_refusal();
        let mut callables = Callables {
            run: &mut *self,
            fault: None,
            pending: &mut child.child,
            iterations: &mut child.iterations,
            remaining: quantum,
            caller: target.0.spelling(),
            criteria: Vec::new(),
        };
        let result = {
            let mut cells = ReaderCells::new(reader);
            let mut host = ReaderHost { shared: reader };
            let environment = reader.environment();
            let mut draws = random.map(RandomDraws);
            let mut week = week.map(WeekView);
            let mut services = call_services(
                numeric,
                &mut cells,
                draws.as_mut(),
                week.as_mut(),
                &mut host,
                environment.as_ref(),
                reader.lotus_evaluation(),
                float_status,
                one_values,
            )
            .with_callables(&mut callables);
            invoke_slice(
                target.0,
                &mut Evaluated(arguments),
                &mut services,
                scratch,
                quantum,
            )
        };
        let fault = callables.fault.take();
        let result = result.map_err(|fault| self.function_fault(fault));
        let waits = match (&fault, &result) {
            (Some(fault), _) | (None, Err(fault)) => self.would_wait(fault),
            _ => false,
        };
        if !waits && !matches!(result, Ok(None)) {
            self.show_call(target, synthetic);
        }
        if let Some(fault) = fault {
            return Err(fault);
        }
        result
    }

    /// Runs `target` on each element of the arrays among `arguments` at its single-value
    /// parameters, the other arguments as they are, and gives the array of the results. An
    /// element no array is large enough for is #N/A. An array-valued result contributes its
    /// first cell. Reference results retain their references for the consumer.
    fn lifted(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        synthetic: bool,
    ) -> Result<CalcValue, EvalFault> {
        let outer = self.held.replace(Vec::new());
        let week = self.week.filter(|_| runs_in_order(target));
        let result = match week {
            Some(week) => {
                week.elements.lifting.set(true);
                let result = self.lifted_elements(target, arguments, synthetic);
                week.elements.lifting.set(false);
                // A lifted WEEKNUM leaves a plain call no week start ([`SharedWeek`]).
                calc_func::WeekState::set_week_start(&mut WeekView(week), Some(None));
                if week.elements.history.get() {
                    Err(not_modelled(
                        "a lifted WEEKNUM that read the element state before its own formula set one",
                    ))
                } else {
                    result
                }
            }
            None => self.lifted_elements(target, arguments, synthetic),
        };
        let held = std::mem::replace(&mut self.held, outer).unwrap_or_default();
        // An element that waits ends the call, which then runs again from its first element: the
        // events of the elements that ran are shown on the run that completes.
        if !matches!(&result, Err(fault) if self.would_wait(fault)) {
            for event in held {
                match event {
                    Held::Called { target, synthetic } => self.show_call(target, synthetic),
                    Held::Resolved { target, area } => self.show_resolved(target, area),
                }
            }
        }
        result
    }

    /// One run of a repeated call with `ranges` that [`RangeTurn`] describes. `element` holds the
    /// arguments, #VALUE! for a range not read before.
    fn eager_by_turns(
        &mut self,
        target: Target,
        element: &mut [CalcValue],
        ranges: &mut [RangeTurn],
        synthetic: bool,
    ) -> Result<CalcValue, EvalFault> {
        let Some(array) = ranges.iter().position(|range| range.read == RangeRead::Cells) else {
            let value = self.eager(target, element, synthetic)?;
            if matches!(value.core_ref(), CoreRef::Error(_)) {
                for range in ranges {
                    if range.read == RangeRead::NotYet
                        && self.reaches(target, element.to_vec(), range.index)
                    {
                        range.read = RangeRead::Cells;
                        break;
                    }
                }
            }
            return Ok(value);
        };
        let (index, area) = (ranges[array].index, ranges[array].area);
        ranges[array].read = RangeRead::LastCell;
        element[index] = self.reader.value_of(&ReferenceLike::cell(area.first()))?;
        let first = self.eager_by_turns(target, element, ranges, synthetic)?;
        // The runs over the other cells give no answer, and the observer is not shown them. They
        // matter only for the ranges they meet.
        let (held, observer) = (self.held.take(), self.observer.take());
        let mut rest = Ok(());
        let rows = area.first().row()..=area.last().row();
        let cells = rows.flat_map(|row| {
            (area.first().column()..=area.last().column())
                .map(move |column| CellKey::new(area.sheet(), row, column).expect("a cell of the area"))
        });
        for cell in cells.skip(1) {
            if ranges.iter().all(|range| range.read == RangeRead::LastCell) {
                break;
            }
            rest = self
                .reader
                .value_of(&ReferenceLike::cell(cell))
                .and_then(|value| {
                    element[index] = value;
                    self.eager_by_turns(target, element, ranges, synthetic).map(drop)
                });
            if rest.is_err() {
                break;
            }
        }
        (self.held, self.observer) = (held, observer);
        rest?;
        element[index] = self.reader.value_of(&ReferenceLike::cell(area.last()))?;
        // The runs over a range's cells are a repeated call of their own, so after them a WEEKNUM
        // element has no week start, as after any lifted call (Excel 16.0.20625, sweep280 week1;
        // range-turns-comparisons: `=WEEKNUM(F1:F3,{1;2;99;1;1})` spills #VALUE!, 39, #NUM!, 51, 51).
        if let Some(week) = self.week.filter(|week| week.elements.lifting.get()) {
            calc_func::WeekState::set_week_start(&mut WeekView(week), Some(None));
        }
        Ok(first)
    }

    /// Whether `target` reads argument `index` of `arguments` before another argument stops it: a
    /// function stops at the first error it reads, so an error that no other argument holds comes
    /// back exactly then. The observer is not shown the call.
    fn reaches(&mut self, target: Target, mut arguments: Vec<CalcValue>, index: usize) -> bool {
        use WorksheetErrorCode::{Blocked, Busy, Calc, Field, GettingData, NA, Null, Ref, Spill};
        let held_by = |code: WorksheetErrorCode| {
            arguments
                .iter()
                .any(|value| matches!(value.core_ref(), CoreRef::Error(held) if held == code))
        };
        let mark = [Blocked, Field, Busy, GettingData, Spill, Calc, Null, Ref, NA]
            .into_iter()
            .find(|code| !held_by(*code))
            .expect("at most nine arguments, one of them the range");
        arguments[index] = CalcValue::error(mark);
        let (held, observer) = (self.held.take(), self.observer.take());
        let result = self.eager(target, &arguments, true);
        (self.held, self.observer) = (held, observer);
        matches!(result, Ok(value) if matches!(value.core_ref(), CoreRef::Error(code) if code == mark))
    }

    fn lifted_elements(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
        synthetic: bool,
    ) -> Result<CalcValue, EvalFault> {
        let form = self.instance.plan.form;
        let refused = refused(target, arguments);
        let lifted: Vec<usize> = (0..arguments.len())
            .filter(|&index| {
                is_lifted(target, form, index, &arguments[index])
                    || refused && is_lifted_when_refused(target, form, index, &arguments[index])
            })
            .collect();
        let mut ranges: Vec<RangeTurn> = (0..arguments.len())
            .filter_map(|index| {
                let area = range_by_turns(target, index, &arguments[index])?;
                Some(RangeTurn { index, area, read: RangeRead::NotYet })
            })
            .collect();
        // dc-b1l: a call run once per reference of an array of references gives values, not
        // references (Excel 16.0.20527: `=INDEX(OFFSET(A1,{0;1},0,2),1,1)` spills 1|2), but for
        // OFFSET, which gives an array of references again (Excel 16.0.20625:
        // `=ROW(OFFSET(OFFSET(F1,{0;1},0),1,0))` spills 2|3, and the call alone three #VALUE!, as
        // `=OFFSET(A1,{0;1;2},0)` does).
        let over_references = target.0.id() != calc_catalogue::offset::OFFSET
            && lifted
                .iter()
                .any(|index| reference_array(&arguments[*index]));
        let shape = lift::shape(
            lifted
                .iter()
                .filter_map(|index| arguments[*index].as_array()),
        );
        // Whole-column MATCH commonly scans the same search line once for every trailing
        // blank. Reuse consecutive equal probes when only the key varies. The first probe
        // still uses the scalar kernel and its normal first-hit read and fault order.
        let reuse_match = target.0.id() == calc_catalogue::lookup::MATCH
            && lifted == [0]
            && matches!(arguments, [_, line, mode]
                if line.as_reference().is_some() && mode.as_number() == Some(0.0))
            && self.reader.can_reuse_reads();
        let mut previous_match: Option<(CalcValue, CalcValue)> = None;
        let mut cells = Vec::with_capacity(lifted_size(shape.rows, shape.cols)?);
        let mut element: Vec<CalcValue> = arguments.to_vec();
        for range in &ranges {
            element[range.index] = CalcValue::error(WorksheetErrorCode::Value);
        }
        // A lifted XLOOKUP reads a match but passes if_not_found through
        // unchanged. Keep a reference fallback as an array element so
        // lifted_element can return it even when it names the same cells
        // as a match (Excel 20625, dc-mlhgn).
        let xlookup = target.0.id() == calc_catalogue::lookup::XLOOKUP;
        if xlookup
            && let Some(fallback) = element.get_mut(3)
            && fallback.as_reference().is_some()
        {
            *fallback = CalcValue::array(
                CalcArray::from_rows(vec![vec![fallback.clone()]]).expect("one fallback"),
            );
        }
        let sorts = {
            use calc_catalogue::ported::arrays::{SORT, SORTBY, UNIQUE};
            [SORT, SORTBY, UNIQUE].contains(&target.0.id())
        };
        // dc-n15y2: an element is worked out only where it is used. An element of the result
        // whose arguments hold one not read yet is not worked out (Excel 16.0.20625: with E2 the
        // formula's own cell, `=INDEX(B2:E2*1,1,1)` is B2), so it holds that element in its turn;
        // an argument given whole is read, unless the function only moves its elements. SORT,
        // SORTBY and UNIQUE lifted over their options use their arguments up in order, so they
        // read every element.
        self.wait_for_order(target, arguments, &lifted, !ranges.is_empty())?;
        let mut supplied = std::borrow::Cow::Borrowed(arguments);
        while let Err(fault) = read_unread(
            supplied
                .iter()
                .enumerate()
                .filter(|(index, _)| {
                    sorts || !lifted.contains(index) && !passes_unread(target, &supplied, *index)
                })
                .map(|(_, value)| value),
        ) {
            supplied = std::borrow::Cow::Owned(self.supplied(&supplied, fault)?);
        }
        let arguments: &[CalcValue] = &supplied;
        for row in 0..shape.rows {
            for col in 0..shape.cols {
                let mut short = None;
                let mut held = None;
                for index in &lifted {
                    let array = arguments[*index].as_array().expect("a lifted array");
                    match lift::element(array, row, col) {
                        // dc-b1l: a reference of an array of references where one value is taken
                        // is #VALUE! (`=TEXT(OFFSET(A1,{0;1},0),"0.0")`, `OFFSET(...)*1`), given to
                        // the call as that value (Excel 16.0.20527, Touchstone 2026-11-16:
                        // `=ISERROR(OFFSET(A1,{0;1;2},0,2))` spills TRUE, `=ISNUMBER(...)` and
                        // `=ISBLANK(...)` FALSE), except for the functions that run once per
                        // reference, which read its value (`=T(OFFSET(C1,{0;1},0))` spills x and
                        // empty text).
                        // A criterion is one value: a reference held there is #VALUE!, also
                        // for the functions that run once per reference of their ranges, one
                        // cell or several (Excel 16.0.20625, sweep280 stats r12 refcrit:
                        // `=COUNTIF(V1:V6,OFFSET(C1,{0;2},0,1))` counts V's #VALUE! cells twice,
                        // `=SUMIF(V1:V6,OFFSET(C1,{0;2},0,2),W1:W6)` adds their rows twice).
                        Some(value)
                            if matches!(value.core_ref(), CoreRef::Reference(_))
                                && target.0.takes_criterion(*index) =>
                        {
                            element[*index] = CalcValue::error(WorksheetErrorCode::Value);
                        }
                        Some(value)
                            if matches!(value.core_ref(), CoreRef::Reference(_))
                                && target.0.parameter_class(*index)
                                    == Some(ParameterClass::Value) =>
                        {
                            // A ToolPak function reads each reference where it reads one value as
                            // it reads a reference given there: one cell is its value, a range
                            // #VALUE! (Excel 16.0.20625, sweep280 dist r13 TPREF1, 0.5, 2, 3,
                            // "abc", blank in M1:M5: `=ERF.PRECISE(OFFSET(M1,{1;2},0))` spills
                            // 0.9953..|0.99997.., `=ERF.PRECISE(OFFSET(M1,{3;4},0))` #VALUE!|0,
                            // `=ERFC(OFFSET(M1,{0;1},0,2))` #VALUE!|#VALUE!; ERF, SQRTPI, IMABS,
                            // DEC2HEX, BESSELJ, DELTA, GESTEP, QUOTIENT, MROUND, CONVERT, EDATE
                            // and FACTDOUBLE alike, while ABS, GAUSS and GAMMALN.PRECISE spill
                            // #VALUE!, and GCD, LCM and IMSUM, which take a list, are #VALUE!).
                            if calc_catalogue::arguments::toolpak(target.0.spelling()) {
                                let one_cell = value.as_reference().is_some_and(|reference| {
                                    matches!(reference.areas(), [area] if area.cell_count() == 1)
                                });
                                element[*index] = if one_cell {
                                    self.admit_value(value.clone(), Admission::Lift)?
                                } else {
                                    CalcValue::error(WorksheetErrorCode::Value)
                                };
                            } else if lifts_over_references(target, self.instance.plan.form) {
                                // A reference of several cells gives its first cell, as an
                                // element's array result does ([`lifted_element`]; Excel:
                                // `=T(OFFSET(A1,{0;1;2},0,2))` spills three empty texts).
                                let read = self.admit_value(value.clone(), Admission::Lift)?;
                                element[*index] = match read.as_array() {
                                    Some(array) if read.callable_value().is_none() => {
                                        first_element(array)
                                    }
                                    _ => read,
                                };
                            } else {
                                element[*index] = CalcValue::error(WorksheetErrorCode::Value);
                            }
                        }
                        Some(value) => {
                            match held_array_element(target, self.instance.plan.form, value) {
                                None => element[*index] = value.clone(),
                                Some(Ok(first)) => element[*index] = first,
                                Some(Err(error)) => {
                                    element[*index] = error.clone();
                                    held = held.or(Some(error));
                                }
                            }
                        }
                        // A function's missing coordinate is an error in this argument.
                        // The scalar kernel owns the order in which arguments are read
                        // (the W111 MOD, text-slice and depreciation padding controls).
                        None if !target.0.padding_precedes_call() => {
                            element[*index] = CalcValue::error(WorksheetErrorCode::NA);
                        }
                        None => {
                            element[*index] = CalcValue::error(WorksheetErrorCode::NA);
                            short.get_or_insert(*index);
                        }
                    }
                }
                if lifted.iter().any(|index| element[*index].unread_cell().is_some())
                    && (short.is_some() || held.is_none())
                {
                    let run = match short {
                        Some(index) => DeferredRun::Padded(index),
                        None => DeferredRun::Eager { over_references },
                    };
                    cells.push(Deferred::element(target, &element, run));
                    continue;
                }
                if let Some(index) = short {
                    cells.push(padded(target, &element, index));
                    continue;
                }
                if let Some(error) = held {
                    cells.push(error);
                    continue;
                }
                if reuse_match && element[0].callable_value().is_none() {
                    if let Some((key, result)) = &previous_match
                        && *key == element[0]
                    {
                        self.show_call(target, synthetic);
                        cells.push(result.clone());
                    } else {
                        let result = self.eager(target, &element, synthetic)?;
                        previous_match = Some((element[0].clone(), result.clone()));
                        cells.push(result);
                    }
                    continue;
                }
                let value = if ranges.is_empty() {
                    self.eager(target, &element, synthetic)?
                } else {
                    self.eager_by_turns(target, &mut element, &mut ranges, synthetic)?
                };
                // SORT, SORTBY and UNIQUE use up their first two arguments with the first array
                // they give, an empty one (#CALC!) included; a refused call leaves them. Later
                // positions run on two blanks with their own options (Excel 20625:
                // `=UNIQUE({7;7},FALSE,{TRUE,FALSE})` is #CALC!|blank, and SORT's blank column
                // number is 0, so `=SORT({3;1;2},1,1,{FALSE,TRUE})` is 1|#VALUE!).
                let empty_array = matches!(value.core_ref(), CoreRef::Error(WorksheetErrorCode::Calc))
                    && !matches!(element[0].core_ref(), CoreRef::Error(_));
                if sorts && (value.as_array().is_some() || empty_array) {
                    element[..2].fill(CalcValue::empty());
                }
                cells.push(self.element_result(target, &arguments[0], over_references, value)?);
            }
        }
        // An array worked out element by element, by an operator or a function, is one that INDEX
        // spills when a group LAMBDA returns it; the group argument itself stays boxed (dc-h9u;
        // Excel 16.0.20625, sweep280 money r9 GB2, GB3: LAMBDA(x,{7,8}+0), LAMBDA(x,ABS({7,8})),
        // SQRT({49,64}), LEN({"ab","c"}) and DATE(2024,1,{7,8})-45291 spill, {7,8} shows 7). A
        // function that only chooses among its arguments passes on what it chose ([`chooses`]).
        let array = CalcArray::new(shape, cells).expect("one result per cell of the shape");
        // Beside an ordinary array the call runs over arrays, not over a box ([`over_box_marked`]).
        let boxes = lifted.iter().all(|index| {
            lifted_array(&arguments[*index]).is_some_and(|array| array.is_boxed() || array.is_over_box())
        });
        if boxes {
            return Ok(CalcValue::array(over_box_marked(target, arguments, &lifted, array)));
        }
        let array = CalcValue::array(array);
        Ok(if chooses(target) { passed_on(arguments, array) } else { own_array(target, array) })
    }

    /// What the array of results holds for one element of a lifted call that gave `value`;
    /// `first` is the call's first argument, or the element of it.
    #[inline(never)]
    fn element_result(
        &self,
        target: Target,
        first: &CalcValue,
        over_references: bool,
        value: CalcValue,
    ) -> Result<CalcValue, EvalFault> {
        let value = match value.core_ref() {
            CoreRef::Reference(reference) if over_references => match reference.areas() {
                [area] if area.cell_count() == 1 => self.reader.value_of(reference)?,
                _ => CalcValue::error(WorksheetErrorCode::Value),
            },
            // Excel 20625 (dc-mlhgn, dc-ebb.11): each INDEX selector
            // or XLOOKUP key contributes the first cell's value even
            // when the selected reference is a whole row or column. A
            // reference an array holds stays one, as it does when INDEX
            // takes the whole column (Excel 16.0.20625, sweep280 index2,
            // 2026-12-17: `=INDEX(OFFSET(A1,{0;1},0,2),{1;2},1)` shows two
            // #VALUE!, and SUMIF, ROW and AREAS of it read each reference).
            CoreRef::Reference(reference)
                if target.0.id() == calc_catalogue::lookup::XLOOKUP
                    || target.0.id() == calc_catalogue::lookup::INDEX && !reference_array(first) =>
            {
                self.reader.value_of(&ReferenceLike::cell(reference.areas()[0].first()))?
            }
            // IFS and SWITCH choose a value for each element (Excel 16.0.20625, blankif.txt:
            // `=SWITCH({1,2},1,Y1,2,Z1)&"|"` is 5||0| with Z1 blank).
            CoreRef::Reference(reference)
                if target.0.traits().zero_dynamic_lifted_blank
                    && matches!(reference.areas(), [area] if area.cell_count() == 1) =>
            {
                self.reader.value_of(reference)?
            }
            _ => value,
        };
        Ok(lifted_element(self.lifted_selection(target, value)))
    }

    /// `values` with the element not read yet that `fault` names worked out (dc-n15y2): its cell
    /// is read now, as a cell, so that the reader knows the evaluation uses it, what is left to do
    /// on it is done ([`Deferred`]), and the result is put in each place the element holds. Any
    /// other fault is the evaluation's.
    ///
    /// Such a cell gives the reader's fault (the formula waits for it, or meets the circle), with
    /// one exception: a spill's own anchor, which the engine leaves unread only where reading it
    /// makes the formula wait on itself and keep its old value; that result is never kept.
    #[inline(never)]
    fn supplied(
        &mut self,
        values: &[CalcValue],
        fault: EvalFault,
    ) -> Result<Vec<CalcValue>, EvalFault> {
        let EvalFault::MissingInput { cell } = fault else {
            return Err(fault);
        };
        self.reader.value_of(&ReferenceLike::cell(cell))?;
        let mut replaced = false;
        let mut given = Vec::with_capacity(values.len());
        for held in values {
            if held.unread_cell() == Some(cell) {
                replaced = true;
                given.push(self.worked(held)?);
                continue;
            }
            match held.as_array() {
                Some(array)
                    if held.callable_value().is_none()
                        && array.iter_row_major().any(|e| e.unread_cell() == Some(cell)) =>
                {
                    replaced = true;
                    let mut cells: Vec<CalcValue> = array.iter_row_major().cloned().collect();
                    for element in &mut cells {
                        if element.unread_cell() == Some(cell) {
                            *element = self.worked(element)?;
                        }
                    }
                    given.push(CalcValue::array(array.with_cells(cells).expect("the same cells")));
                }
                _ => given.push(held.clone()),
            }
        }
        if replaced {
            Ok(given)
        } else {
            Err(EvalFault::MissingInput { cell })
        }
    }

    /// The value of an element not read yet: its cell's, or what its operation gives once its own
    /// elements are read ([`Deferred`]).
    #[inline(never)]
    fn worked(&mut self, element: &CalcValue) -> Result<CalcValue, EvalFault> {
        let Some(cell) = element.unread_cell() else {
            return Ok(element.clone());
        };
        let Some(work) = element.unread_work().and_then(|work| work.downcast_ref::<Deferred>()) else {
            return self.reader.value_of(&ReferenceLike::cell(cell));
        };
        if let Some(value) = work.result.get() {
            return Ok(value.clone());
        }
        // Every element it needs is read before it runs, so that a wait repeats no effect.
        let arguments = work
            .arguments
            .iter()
            .map(|argument| self.worked(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let value = match &work.run {
            DeferredRun::Lazy(picked) => self.lazy_element(work.target, &arguments, picked)?,
            DeferredRun::Padded(index) => padded(work.target, &arguments, *index),
            DeferredRun::Eager { over_references } => {
                let week = self.week.filter(|_| runs_in_order(work.target));
                if let Some(week) = week {
                    week.elements.lifting.set(true);
                }
                let value = self.eager(work.target, &arguments, false);
                if let Some(week) = week {
                    week.elements.lifting.set(false);
                }
                self.element_result(work.target, &arguments[0], *over_references, value?)?
            }
        };
        Ok(work.result.get_or_init(|| value).clone())
    }

    /// A call whose elements depend on the ones before them (WEEKNUM's week start, a range read by
    /// turns, a random draw) cannot leave one for later: it waits here for each cell of its lifted
    /// arguments still to be calculated. The formula's own cell stays an element not read yet.
    #[inline(never)]
    fn wait_for_order(
        &self,
        target: Target,
        arguments: &[CalcValue],
        lifted: &[usize],
        by_turns: bool,
    ) -> Result<(), EvalFault> {
        if !by_turns && !target.0.traits().volatile && !runs_in_order(target) {
            return Ok(());
        }
        let elements = lifted.iter().filter_map(|index| arguments[*index].as_array());
        for element in elements.flat_map(CalcArray::iter_row_major) {
            self.wait_for_all(element)?;
        }
        Ok(())
    }

    /// Asks for the first cell still to be calculated that `element` needs.
    fn wait_for_all(&self, element: &CalcValue) -> Result<(), EvalFault> {
        let Some(cell) = element.unread_cell() else {
            return Ok(());
        };
        match element.unread_work().and_then(|work| work.downcast_ref::<Deferred>()) {
            Some(work) => work.arguments.iter().try_for_each(|argument| self.wait_for_all(argument)),
            None if self.reader.pending_producer(cell) => Err(EvalFault::MissingInput { cell }),
            None => Ok(()),
        }
    }

    /// Runs the lazy entry `target` once on values already evaluated.
    fn lazy_once(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, EvalFault> {
        // The kernel only selects among the others (dc-n15y2).
        let mut supplied = std::borrow::Cow::Borrowed(arguments);
        while let Err(fault) = read_unread(supplied.first()) {
            supplied = std::borrow::Cow::Owned(self.supplied(&supplied, fault)?);
        }
        let arguments: &[CalcValue] = &supplied;
        let mut scratch = self.calls.pop().unwrap_or_default();
        self.reader.clear_refusal();
        let result = {
            let mut cells = ReaderCells::new(self.reader);
            let mut host = ReaderHost {
                shared: self.reader,
            };
            let environment = self.reader.environment();
            let mut draws = self.random.map(RandomDraws);
            let mut week = self.week.map(WeekView);
            let mut services = call_services(
                self.numeric,
                &mut cells,
                draws.as_mut(),
                week.as_mut(),
                &mut host,
                environment.as_ref(),
                self.reader.lotus_evaluation(),
                self.float_status,
                self.one_values,
            );
            invoke(
                target.0,
                &mut Evaluated(arguments),
                &mut services,
                &mut scratch,
            )
        };
        self.calls.push(scratch);
        self.show_call(target, false);
        result.map_err(|fault| self.function_fault(fault))
    }

    fn lazy_call_slice(
        &mut self,
        target: Target,
        first_block: usize,
        argc: usize,
        admission: Admission,
        lifted_admission: Admission,
        pending: &mut Option<Box<PendingLazy>>,
        remaining: &mut usize,
    ) -> Result<bool, EvalFault> {
        let call = pending.get_or_insert_with(|| {
            Box::new(PendingLazy {
                values: vec![None; argc],
                wanted: Some(0),
                cursor: BlockCursor::default(),
            })
        });
        loop {
            if let Some(index) = call.wanted {
                let evaluated = self
                    .block_slice(first_block + index, &mut call.cursor, remaining)
                    .and_then(|value| {
                        value
                            .map(|value| self.admit(target, index, value, admission))
                            .transpose()
                    });
                let value = match evaluated {
                    Ok(Some(value)) => value,
                    Ok(None) => return Ok(false),
                    Err(fault) => {
                        if !self.would_wait(&fault)
                            && (index == 0
                                || !is_lifted(
                                    target,
                                    self.instance.plan.form,
                                    0,
                                    call.values[0].as_ref().expect("first argument"),
                                ))
                        {
                            self.show_call(target, false);
                        }
                        return Err(fault);
                    }
                };
                call.values[index] = Some(value);
                call.wanted = None;
                call.cursor = BlockCursor::default();
            }
            match self.lazy_finish(target, lifted_admission, call)? {
                LazyNext::Wanted(index) => {
                    call.wanted = Some(index);
                    continue;
                }
                LazyNext::Pushed => {
                    *pending = None;
                    return Ok(true);
                }
            }
        }
    }

    /// What is left of a lazy call once the arguments asked for so far are evaluated: lifts it
    /// over arrays, or re-enters the pure selection with the retained values. Out of line so that
    /// the frame of [`Run::lazy_call_slice`], which nests once per level of lazy calls (IF in IF),
    /// stays small on the 1 MB stack of a Windows main thread (dc-2vtgb).
    #[inline(never)]
    fn lazy_finish(
        &mut self,
        target: Target,
        lifted_admission: Admission,
        call: &mut PendingLazy,
    ) -> Result<LazyNext, EvalFault> {
        // IF, CHOOSE, IFERROR and IFNA use their first argument and pass on the one they select
        // (dc-n15y2): only a single first argument not read yet is read here, an array's elements
        // each as it is lifted.
        while let Err(fault) = read_unread(
            call.values
                .first()
                .and_then(Option::as_ref)
                .filter(|value| value.as_array().is_none()),
        ) {
            let first = call.values[0].as_ref().expect("first argument");
            let supplied = self.supplied(std::slice::from_ref(first), fault)?;
            call.values[0] = supplied.into_iter().next();
        }
        // Given a value worked out over one value standing for a whole array, they read every
        // argument and are worked out over both faces ([`CalcValue::with_whole`]; Excel 16.0.20625,
        // sweep280 whole r15 tj2, t standing for 4;9;2;5: `=IF(SUM(t)>10,"big","small")` is small
        // while `=VSTACK(IF(..),0)` spills big;0, and `=VSTACK(IFERROR(1/(SUM(t)-4),"e"),0)` 0.0625;0).
        // A reference held as an area each face chooses is given on as a call's over both faces is
        // ([`Run::both_faces`]), so that a place that takes one reference reads where the whole's is
        // (cfr2 fx-fn-ff0-2, U standing for 3;1;4: `=ROW(IF(COUNT(U)=3,A3:A3,A1:A1))` is 3).
        if call.values.iter().flatten().any(|value| value.whole_face().is_some()) {
            if let Some(index) = call.values.iter().position(Option::is_none) {
                return Ok(LazyNext::Wanted(index));
            }
            let face = |whole: bool| -> Vec<CalcValue> {
                call.values
                    .iter()
                    .flatten()
                    .map(|value| match value.whole_face() {
                        Some(face) if whole => face.clone(),
                        _ => value.clone().without_whole(),
                    })
                    .collect()
            };
            let (seen, whole) = (face(false), face(true));
            let seen = self.lazy_face(target, lifted_admission, seen)?;
            let whole = self.lazy_face(target, lifted_admission, whole)?;
            let value = self.both_faces(seen, whole)?;
            self.stack.push(value);
            return Ok(LazyNext::Pushed);
        }
        // IFERROR and IFNA over an array given on as one value work out both ([`Run::over_one_value`]).
        let first = call.values[0].as_ref().expect("first argument");
        let fallback = target.0.argument_demand() == ArgumentDemand::FallbackOnError;
        // One handed on is read whole, as TRANSPOSE reads it ([`CalcArray::given_on_by`]).
        let passed_whole = fallback
            && first.as_array().is_some_and(|array| {
                array.is_one_value() && !array.is_one_value_worked_out() && !array.is_one_value_handed_on()
            });
        if passed_whole {
            let Some(second) = call.values.get(1).and_then(Option::as_ref) else {
                return Ok(LazyNext::Wanted(1));
            };
            if !is_lifted(target, self.instance.plan.form, 1, second) {
                let fallback = self.lift_operand(second.clone(), lifted_admission)?;
                let value = self.over_one_value(target, first.clone(), fallback)?;
                self.stack.push(value);
                return Ok(LazyNext::Pushed);
            }
        }
        // Past this point an array given on as one value as the first argument has an array
        // fallback beside it, and the call is lifted over both. A fallback given on as one value
        // beside a first argument that is not an array is chosen as it is, then worked out below.
        let lifted = passed_whole
            || is_lifted(target, self.instance.plan.form, 0, first)
            || (fallback
                && call.values.get(1).and_then(Option::as_ref).is_some_and(|value| {
                    !value.as_array().is_some_and(CalcArray::is_one_value)
                        && is_lifted(target, self.instance.plan.form, 1, value)
                }));
        if lifted {
            if let Some(index) = call.values.iter().position(Option::is_none) {
                return Ok(LazyNext::Wanted(index));
            }
            let values = call
                .values
                .iter()
                .enumerate()
                .map(|(i, value)| {
                    let value = value.as_ref().expect("evaluated argument").clone();
                    if i == 0 {
                        Ok(value)
                    } else {
                        self.lift_operand(value, lifted_admission)
                    }
                })
                .collect::<Result<Vec<_>, EvalFault>>()?;
            // IF, CHOOSE and the others that choose, lifted over their condition, choosing an array
            // given on as one value, are worked out over the whole and over the one value
            // (Excel 16.0.20625, sweep280 whole r11 ch1, t standing for 4;1;6:
            // `=CHOOSE({1;1},t)` spills 4;1;#N/A while `=ROWS(..)` of it is 2 and `=SUM(..)` 8,
            // `=IF({TRUE;FALSE},t,0)` spills 4;0;#N/A while `=SUM(..)` of it is 4).
            if chooses(target) && values.iter().any(chosen_one_value) {
                let shown = self.lifted_lazy(target, &one_value_faces(&values, false))?;
                let seen = self.lifted_lazy(target, &one_value_faces(&values, true))?;
                self.stack.push(made_as(shown_with_seen(shown, seen, self.one_values), earliest_one_value(&values)));
                return Ok(LazyNext::Pushed);
            }
            let value = self.lifted_lazy(target, &values)?;
            // IFERROR and IFNA run over arrays none of which was worked out element by element or
            // is a range give back the array they were given ([`given_back`]).
            let ranges = call.values.iter().flatten().any(|value| {
                value.as_reference().is_some_and(|reference| reference.areas().iter().any(|area| area.cell_count() > 1))
            });
            let worked = values.iter().any(|value| {
                worked_out(value) || value.as_array().is_some_and(CalcArray::is_given_back)
            });
            let value = if fallback && !ranges && !worked { given_back(value) } else { value };
            // Run over an array worked out over a box with no one value, IF and CHOOSE give it on
            // boxed, IFERROR and IFNA as a value box ([`handed_on`]; Excel 16.0.20625, sweep280
            // whole r14 fg1, op2: `=IF(N(B)>5,"y","n")` is y, `=SUM(IFERROR(N(B),0))` 6 and
            // `=ROWS(..)` of it 2 with B the box {6;5}).
            let value = match value.as_array() {
                Some(array) if values.iter().filter_map(lifted_array).any(CalcArray::is_over_box) => {
                    let array = array.clone();
                    CalcValue::array(if fallback { array.value_boxed() } else { array.boxed() })
                }
                _ => value,
            };
            self.stack.push(value);
            return Ok(LazyNext::Pushed);
        }
        // The catalogue's lazy kernels only select arguments. Re-enter that pure
        // selection with retained values; never re-enter an argument or its effects.
        let mut arguments = PendingArguments {
            values: &call.values,
            wanted: None,
        };
        let mut scratch = self.calls.pop().unwrap_or_default();
        self.reader.clear_refusal();
        let result = {
            let mut cells = ReaderCells::new(self.reader);
            let mut host = ReaderHost {
                shared: self.reader,
            };
            let environment = self.reader.environment();
            let mut draws = self.random.map(RandomDraws);
            let mut week = self.week.map(WeekView);
            let mut services = call_services(
                self.numeric,
                &mut cells,
                draws.as_mut(),
                week.as_mut(),
                &mut host,
                environment.as_ref(),
                self.reader.lotus_evaluation(),
                self.float_status,
                self.one_values,
            );
            invoke(target.0, &mut arguments, &mut services, &mut scratch)
        };
        self.calls.push(scratch);
        if let Some(index) = arguments.wanted {
            return Ok(LazyNext::Wanted(index));
        }
        self.show_call(target, false);
        let value = result.map_err(|fault| self.function_fault(fault))?;
        // w111typed-00016: a scalar IF selector can return a whole computed array.
        // Its blank cells become zero, just as the lifted IF positions do below.
        // Scalar blanks and reference results retain their existing policies.
        let value = zero_if_array_blanks(target, value);
        // The fallback IFERROR and IFNA give, an array given on as one value, is worked out too.
        let value = match value.as_array() {
            // IFERROR and IFNA give values, not a reference: what they work out has neither mark
            // (`=LET(t,..,ROWS(N(IFERROR(1/0,t))))` 4; sweep280 whole r11 ie7).
            Some(array) if fallback && array.is_one_value() && value.callable_value().is_none() => {
                CalcValue::array(array.clone().worked_out_as_one_value().given_on_by(false, false))
            }
            _ if fallback => fallback_handed_on(value),
            _ => handed_on(value),
        };
        // IF's, CHOOSE's and IFERROR's answer is worked out ([`CalcValue::worked_out`]; sweep280
        // lookup r14 H-one: OFFSET's height `IF(TRUE,1)`, `CHOOSE(1,1)`, `IFERROR(1,0)` is no 1 written).
        self.stack.push(own_array(target, value).worked_out());
        Ok(LazyNext::Pushed)

    }

    /// The lazy call `target` over `values`, every argument evaluated: once, or lifted over the
    /// arrays it is lifted at.
    fn lazy_face(
        &mut self,
        target: Target,
        lifted_admission: Admission,
        values: Vec<CalcValue>,
    ) -> Result<CalcValue, EvalFault> {
        let form = self.instance.plan.form;
        if !values.iter().enumerate().any(|(index, value)| is_lifted(target, form, index, value)) {
            return self.lazy_once(target, &values);
        }
        let values = values
            .into_iter()
            .enumerate()
            .map(|(index, value)| if index == 0 { Ok(value) } else { self.lift_operand(value, lifted_admission) })
            .collect::<Result<Vec<_>, EvalFault>>()?;
        self.lifted_lazy(target, &values)
    }

    /// An argument of a lazy call lifted over an array, as each element's call receives it: a
    /// reference to one cell as its value, a larger range lifted as the array of its values when
    /// the call lifts ranges, and refused otherwise.
    fn lift_operand(&self, value: CalcValue, admission: Admission) -> Result<CalcValue, EvalFault> {
        match value.core_ref() {
            CoreRef::Reference(reference) => {
                if let [area] = reference.areas()
                    && area.cell_count() == 1
                {
                    return self.reader.value_of(reference);
                }
                match admission {
                    Admission::Lift => self.reader.values_of_lazily(reference),
                    _ => Err(EvalFault::AreaAsValue {
                        area: reference.areas()[0],
                    }),
                }
            }
            _ => Ok(value),
        }
    }

    /// The value a lifted call chose for one element: 0 for a blank where `target` chooses among
    /// its arguments.
    fn lifted_selection(&self, target: Target, value: CalcValue) -> CalcValue {
        let zeroes = target.0.argument_demand() == ArgumentDemand::FallbackOnError
            || target.0.traits().zero_lifted_blank
            || (target.0.traits().zero_dynamic_lifted_blank
                && self.instance.plan.form == FormulaForm::Dynamic);
        if zeroes && value.is_empty() {
            CalcValue::number(0.0)
        } else {
            value
        }
    }

    /// A lazy entry lifted over the arrays among `arguments`, every argument evaluated.
    fn lifted_lazy(
        &mut self,
        target: Target,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, EvalFault> {
        let shape = lift::shape(arguments.iter().filter_map(lifted_array));
        let mut cells = Vec::with_capacity(lifted_size(shape.rows, shape.cols)?);
        let mut element: Vec<CalcValue> = arguments.to_vec();
        let mut picked: Vec<CalcValue> = Vec::new();
        for row in 0..shape.rows {
            for col in 0..shape.cols {
                picked.clear();
                for (index, argument) in arguments.iter().enumerate() {
                    if let Some(array) = lifted_array(argument) {
                        if let Some(value) = lift::element(array, row, col)
                            && matches!(value.core_ref(), CoreRef::Reference(_))
                        {
                            picked.push(value.clone());
                        }
                        match lift::element(array, row, col) {
                            // dc-b1l: a reference of an array of references where one value is
                            // taken is #VALUE! (Excel 16.0.20527, Touchstone 2026-11-16:
                            // `=IFERROR(OFFSET(A1,{0;1;2},0,2),0)` spills 0|0|0).
                            Some(value)
                                if matches!(value.core_ref(), CoreRef::Reference(_))
                                    && target.0.parameter_class(index)
                                        == Some(ParameterClass::Value) =>
                            {
                                element[index] = CalcValue::error(WorksheetErrorCode::Value);
                            }
                            Some(value) => {
                                match held_array_element(target, self.instance.plan.form, value) {
                                    None => element[index] = value.clone(),
                                    Some(Ok(first)) => element[index] = first,
                                    Some(Err(error)) => element[index] = error,
                                }
                            }
                            // Padding belongs to this argument. The lazy kernel may ignore
                            // it or catch it as #N/A, rather than losing the selection first.
                            None => element[index] = CalcValue::error(WorksheetErrorCode::NA),
                        }
                    }
                }
                // An element is worked out with all its arguments, both choices included (dc-n15y2,
                // Excel 16.0.20625, batch c6 of 2026-12-17: with E2 the formula's cell,
                // `=SUM(IF({1,0,0,0},B2:E2,0))` reads E2, `=INDEX(IF({1,1,1,0},B2:E2,0),1,1)` does
                // not): one that holds an element not read yet is not worked out.
                if element.iter().any(|value| value.unread_cell().is_some()) {
                    cells.push(Deferred::element(target, &element, DeferredRun::Lazy(picked.clone())));
                    continue;
                }
                cells.push(self.lazy_element(target, &element, &picked)?);
            }
        }
        let array = CalcValue::array(CalcArray::new(shape, cells).expect("one result per cell of the shape"));
        Ok(if chooses(target) { passed_on(arguments, array) } else { own_array(target, array) })
    }

    /// One element of a lazy entry lifted over arrays ([`Run::lifted_lazy`]); `picked` are the
    /// references the element took from arrays of references.
    #[inline(never)]
    fn lazy_element(
        &mut self,
        target: Target,
        element: &[CalcValue],
        picked: &[CalcValue],
    ) -> Result<CalcValue, EvalFault> {
                let value = self.lazy_once(target, element)?;
                // dc-b1l: an element's result that is a reference it took from an array of
                // references is #VALUE! (Excel 16.0.20527, Touchstone 2026-11-17, family
                // reference-arrays: `=SUM(IF({1;1;0},OFFSET(A1,{0;1;2},0),5))` and
                // `=SUM(CHOOSE({1;2},OFFSET(A1,{0;1},0),5))` #VALUE!, `=ISREF(INDEX(IF(...),1,1))`
                // FALSE, while the unlifted `=SUM(IF(TRUE,OFFSET(A1,{0;1;2},0)))` is 6).
                let value = if matches!(value.core_ref(), CoreRef::Reference(_))
                    && value.callable_value().is_none()
                    && picked
                        .iter()
                        .any(|reference| reference.core_ref() == value.core_ref())
                {
                    CalcValue::error(WorksheetErrorCode::Value)
                } else {
                    value
                };
                // W111 lifted IF/IFERROR/IFNA and Dynamic fn2 q193 CHOOSE selections
                // materialize selected blanks into zero.
                // Scalar calls retain their kernels' blank policy (dc-ibp2 controls).
                Ok(lifted_element(self.lifted_selection(target, value)))
    }

    /// Direct calls retain the same argument/capture frame until their body completes. This frame
    /// nests once per level of recursion, so the call's start and end are out of line.
    fn invoke_slice(
        &mut self,
        argc: usize,
        pending: &mut Option<Box<PendingBlock>>,
        remaining: &mut usize,
    ) -> Result<bool, EvalFault> {
        if pending.is_none() && self.invoke_start(argc, pending)? {
            return Ok(true);
        }
        loop {
            let call = pending.as_mut().expect("retained block frame");
            let function = call.called.is_some();
            let faces = call.faces.take();
            // What a LAMBDA shows over a whole array is read as values; what it gives over the one
            // value may stay a reference.
            let shows = faces.as_ref().is_some_and(|faces| faces.shown.is_none());
            if !self.child_slice(pending, remaining, shows)? {
                pending.as_mut().expect("the waiting frame").faces = faces;
                return Ok(false);
            }
            if self.invoke_end(function, faces, pending)? {
                return Ok(true);
            }
        }
    }

    /// Takes the callee and `argc` arguments off the stack. True when the call's value is on the
    /// stack already; otherwise the frame to run is in `pending`.
    #[inline(never)]
    fn invoke_start(&mut self, argc: usize, pending: &mut Option<Box<PendingBlock>>) -> Result<bool, EvalFault> {
        let start = self.stack.len() - argc;
        // The callee and the arguments move into the call's own frame, whose instructions, or
        // the function it calls, wait inside that frame. Called with a count of arguments its
        // entry does not take (too few, too many, an incomplete group), a function value gives
        // itself back, uncalled, whatever the arguments are (Excel 16.0.20625, sweep280
        // lookup r13 B-ifs, F-arity, G-arity: `=LET(f,IFS,f(TRUE,1,FALSE))`,
        // `=LET(f,SWITCH,f(1))` and `=LET(f,ABS,f(1,2))` show #CALC!, the cell of a function
        // value, ISERROR FALSE and TYPE 128; `=LET(f,ABS,g,f(1/0,2),g(-4))` is 4,
        // `=LET(f,ROUND,g,f(1),g(2.5,0))` 3, `=LET(f,PI,g,f(1),g())` pi and
        // `=MAP({-1;-2},LET(f,ABS,f(1,2)))` spills 1, 2).
        let arguments: Vec<CalcValue> = self.stack.drain(start..).collect();
        let callee = self.stack.pop().expect("callee");
        let value = if Closure::of(&callee).is_some() && arguments.iter().any(given_on_as_one_value) {
            self.next_face(LambdaFaces { callee, arguments, shown: None }, None, pending)?
        } else {
            match self.prepare_closure(&callee, arguments)? {
                ClosureCall::Value(value) => Some(value),
                ClosureCall::Block(call) => {
                    *pending = Some(call);
                    None
                }
            }
        };
        Ok(value.map(|value| self.stack.push(value)).is_some())
    }

    /// The end of a run whose answer is on the stack: true when it is the call's value, false when
    /// another run over the same arguments is in `pending`.
    #[inline(never)]
    fn invoke_end(
        &mut self,
        function: bool,
        faces: Option<Box<LambdaFaces>>,
        pending: &mut Option<Box<PendingBlock>>,
    ) -> Result<bool, EvalFault> {
        let value = self.stack.pop().expect("the call's result");
        let value = match faces {
            Some(faces) => self.next_face(*faces, Some(value), pending)?,
            // A LAMBDA's answer is worked out ([`CalcValue::worked_out`]; sweep280 lookup r14
            // H-one: OFFSET's height `LAMBDA(x,x)(1)` is no 1 written, while `LET(h,1,h)` is),
            // and a function's is marked by its call ([`Run::complete_call`]).
            None => Some(if function { value } else { value.worked_out() }),
        };
        Ok(value.map(|value| self.stack.push(value)).is_some())
    }

    /// A LAMBDA called on an array given on as one value is worked out as a function that returns
    /// an array is ([`Run::over_whole_and_one_value`]): over the whole arrays, which is what it
    /// shows, and over the one values, which is what a function reading it sees; a whole it
    /// worked out element by element is given on as the array it is, as MAP's is (Excel
    /// 16.0.20625, sweep280 whole r11 la1, la2, la3, t standing for 6;3;7;2 or 3;8;1;6:
    /// `=LAMBDA(v,ROWS(v))(t)` is 4, `=LAMBDA(v,SUM(v))(t)` 18, `=ROWS(LAMBDA(v,IFERROR(v,0))(t))`,
    /// `=ROWS(LAMBDA(v,N(v))(t))` and `=ROWS(LAMBDA(v,v*1)(t))` 4, while `=ROWS(LAMBDA(v,v)(t))` is
    /// 1, `=SUM(LAMBDA(v,SORT(v,,-1))(t))` 6, `=ROWS(LAMBDA(v,VSTACK(v,0))(t))` 2 and
    /// `=ROWS(LAMBDA(v,{1;2;3})(t))` 3). Each run has a frame of its own, kept while it waits.
    ///
    /// Takes the answer of the run that ended (`None` before the first) and gives the call's value,
    /// or starts the next run in `pending`.
    #[inline(never)]
    fn next_face(
        &mut self,
        mut faces: LambdaFaces,
        mut answer: Option<CalcValue>,
        pending: &mut Option<Box<PendingBlock>>,
    ) -> Result<Option<CalcValue>, EvalFault> {
        loop {
            if let Some(value) = answer.take() {
                match faces.shown.take() {
                    Some(shown) => return self.over_faces(shown, value, &faces.arguments).map(Some),
                    None if value.callable_value().is_none()
                        && value.as_array().is_some_and(CalcArray::is_computed_for_group_index) =>
                    {
                        return Ok(Some(value));
                    }
                    None => faces.shown = Some(value),
                }
            }
            let seen = faces.shown.is_some();
            let arguments = faces
                .arguments
                .iter()
                .map(|argument| match argument.as_array() {
                    Some(array) if given_on_as_one_value(argument) && seen => one_value(array),
                    Some(array) if given_on_as_one_value(argument) => CalcValue::array(array.clone().ordinary()),
                    _ => argument.clone(),
                })
                .collect();
            match self.prepare_closure(&faces.callee, arguments)? {
                ClosureCall::Value(value) => answer = Some(value),
                ClosureCall::Block(mut call) => {
                    call.faces = Some(Box::new(faces));
                    *pending = Some(call);
                    return Ok(None);
                }
            }
        }
    }

    /// The value of a LAMBDA's call over an array given on as one value, from what it `shown` over
    /// the whole array and `seen` over the one value ([`Run::next_face`]).
    fn over_faces(
        &self,
        shown: CalcValue,
        seen: CalcValue,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, EvalFault> {
        if shown.callable_value().is_some() {
            return Ok(shown);
        }
        let shown = match shown.as_reference() {
            Some(reference) => self.reader.values_of(reference)?,
            None => shown,
        };
        let shown = match shown.core_ref() {
            CoreRef::Array(array) if !array.is_one_value() => array.clone(),
            CoreRef::Array(_) => return Ok(shown),
            // One value over both is no array a reference operand hands on (sweep280 whole r11 la4:
            // `=LET(t,..,TYPE(LAMBDA(v,SUM(v))(t)))` is 1, `=LAMBDA(v,SUM(v))(t)` shows the whole's).
            _ if seen.as_array().is_none() => return Ok(lambda_given(seen.with_whole(shown), self.one_values)),
            _ => CalcArray::from_scalar(shown),
        };
        // A LAMBDA's call hands on what it gives, as a LET name does ([`handed_on`]; sweep280 whole r14
        // vf2: `=ROWS(IFERROR(LAMBDA(x,x)(t),0))` 3, `=ROWS(N(LAMBDA(x,x)(t)))` 1).
        let value = CalcValue::array(shown.given_as_one_value_seen_as(seen, self.one_values.next()).given_on_by(true, true));
        Ok(made_as(value, earliest_one_value(arguments)))
    }

    fn check_depth(&self) -> Result<(), EvalFault> {
        if self.depth >= call_depth_limit() {
            Err(not_modelled(
                "LAMBDA calls or defined names nested more deeply than this package evaluates",
            ))
        } else {
            Ok(())
        }
    }

    // Keep evidence allocation and completion out of the recursive lazy-call frame.
    // Ordinary deeply nested formulas retain their existing small-stack contract.
    fn start_name(&mut self, target: &super::NameTarget) -> Option<Arc<ActiveName>> {
        let definition = target.binding?;
        let effects = self.user_function_effects.as_deref_mut()?;
        let ordinal = effects.next_name;
        effects.next_name = ordinal
            .checked_add(1)
            .expect("name invocation ordinal exhausted");
        Some(Arc::new(ActiveName {
            ordinal,
            parent: self.current_name.as_ref().map(|name| name.ordinal),
            definition,
            context: crate::reference::NameEvaluationContext::for_formula(self.instance.anchor)
                .child(Some(definition.id), target.definition_sheet),
            body: target.block,
        }))
    }

    fn complete_name(&mut self, name: &ActiveName, result: &Result<Option<CalcValue>, EvalFault>) {
        if let Some(effects) = self.user_function_effects.as_deref_mut() {
            if effects.name_invocations.len() >= super::MAX_RECORDED_NAME_INVOCATIONS {
                effects.omitted_name_invocations = effects
                    .omitted_name_invocations
                    .checked_add(1)
                    .expect("omitted name count exhausted");
            } else {
                use super::NameResultKind as K;
                let kind = match result.as_ref() {
                    Ok(Some(value)) if value.callable_value().is_some() => K::Callable,
                    Ok(Some(value)) => match value.core_ref() {
                        CoreRef::Empty => K::Empty,
                        CoreRef::Missing => K::Missing,
                        CoreRef::Number(_) => K::Number,
                        CoreRef::Text(_) => K::Text,
                        CoreRef::Logical(_) => K::Logical,
                        CoreRef::Error(code) => K::Error(code),
                        CoreRef::Reference(reference) => K::Reference {
                            areas: reference.areas().iter().take(16).copied().collect(),
                            omitted_areas: reference.area_count().saturating_sub(16),
                        },
                        CoreRef::Array(array) => K::Array(array.shape()),
                    },
                    Err(_) => K::Refused,
                    Ok(None) => unreachable!("suspended body retains its name frame"),
                };
                effects.name_invocations.push(super::NameInvocation {
                    ordinal: name.ordinal,
                    parent: name.parent,
                    definition: name.definition,
                    context: name.context,
                    body: name.body,
                    result: kind,
                });
            }
        }
    }

    fn child_slice(
        &mut self,
        pending: &mut Option<Box<PendingBlock>>,
        remaining: &mut usize,
        value_result: bool,
    ) -> Result<bool, EvalFault> {
        let call = pending.as_mut().expect("retained block frame");
        let previous_name = self.current_name.clone();
        if call.name.is_some() {
            self.current_name = call.name.clone();
        }
        let caller = std::mem::replace(&mut self.base, call.frame);
        let caller_stack = std::mem::replace(&mut self.block_base, call.stack_base);
        if call.named {
            self.name_blocks.push(call.block);
        }
        // A function value's call is no level of its own.
        let level = usize::from(call.called.is_none());
        self.depth += level;
        self.budget += call.cost;
        if let (Some(mark), Some(observer)) = (call.lambda, self.observer.as_deref_mut()) {
            observer.lambda_entered(super::LambdaEntry {
                caller: mark.caller,
                iteration: mark.iteration,
            });
        }
        let result = match call.called {
            Some((target, argc)) => self.called_slice(target, argc, &mut call.cursor, remaining),
            None => self.block_slice(call.block, &mut call.cursor, remaining),
        };
        let result = result.and_then(|value| match value {
                Some(value) if value_result => match value.core_ref() {
                    CoreRef::Reference(reference) => match self.reader.values_of(reference) {
                        Err(EvalFault::MissingInput { cell })
                            if self.reader.pending_producer(cell) =>
                        {
                            call.cursor.waiting_input = Some(cell);
                            Ok(None)
                        }
                        result => result.map(Some),
                    },
                    _ => Ok(Some(value)),
                },
                other => Ok(other),
            });
        if let (Some(_), Some(observer)) = (call.lambda, self.observer.as_deref_mut()) {
            observer.lambda_left();
        }
        self.budget -= call.cost;
        self.depth -= level;
        if call.named {
            self.name_blocks.pop();
        }
        self.base = caller;
        self.block_base = caller_stack;
        self.current_name = previous_name;
        if matches!(result, Ok(None)) {
            return Ok(false);
        }
        if let Some(name) = call.name.as_deref() {
            self.complete_name(name, &result);
        }
        self.locals.truncate(call.frame);
        let unmarked = call.named || call.called.is_some();
        *pending = None;
        let value = result?.expect("completed block");
        self.stack.push(if unmarked { value } else { lambda_given(value, self.one_values) });
        Ok(true)
    }

    /// A function value's call ([`PendingBlock::called`]): as an instruction that calls the function,
    /// it waits with its arguments in place for a cell still to be calculated ([`ResumePoint`]).
    #[inline(never)]
    fn called_slice(
        &mut self,
        target: Target,
        argc: usize,
        cursor: &mut BlockCursor,
        remaining: &mut usize,
    ) -> Result<Option<CalcValue>, EvalFault> {
        cursor.waiting_input = None;
        if let Some(value) = &cursor.result {
            return Ok(Some(value.clone()));
        }
        let base = cursor.base.expect("the arguments' place");
        let user_calls = |run: &Self| run.user_function_effects.as_ref().map_or(0, |effects| effects.calls);
        let before = user_calls(self);
        let quantum = (*remaining).max(1);
        match self.call_slice(target, argc, false, false, Admission::Lift, &mut cursor.pending, quantum) {
            Ok(false) => Ok(None),
            Ok(true) => {
                if target.0.is_resumable() && *remaining != usize::MAX {
                    *remaining = 0;
                }
                let value = self.stack.pop().expect("the call's result");
                debug_assert_eq!(self.stack.len(), base);
                cursor.result = Some(value.clone());
                Ok(Some(value))
            }
            Err(EvalFault::MissingInput { cell })
                if self.reader.pending_producer(cell)
                    && user_calls(self) == before
                    && self.stack.len() == base + argc =>
            {
                cursor.waiting_input = Some(cell);
                Ok(None)
            }
            Err(fault) => {
                self.stack.truncate(base);
                Err(fault)
            }
        }
    }

    /// The value of `plan`, the formula of a D function's criterion in `cell`, for one record of a
    /// list ([`CallableInvoker::criterion`]): the first element of an array or a larger reference.
    /// It runs to its end on operands of its own; a cell that is still to be calculated stops it,
    /// and the D function's call then waits for that cell and runs again.
    fn criterion(
        &mut self,
        plan: &Arc<CompiledPlan>,
        cell: CellKey,
        records: GridArea,
        record: u32,
        status: &calc_func::FloatStatus,
    ) -> Result<CalcValue, EvalFault> {
        let anchor = FormulaAnchor::new(cell);
        let areas = plan
            .references
            .iter()
            .zip(plan.wrapped.iter())
            .map(|(operand, wrapped)| {
                operand.instantiate_for_record(*wrapped, anchor, record, records).ok_or_else(|| {
                    not_modelled_by(
                        "a criterion's relative reference to another sheet than the list's",
                        "dc-bto1m",
                    )
                })
            })
            .collect::<Result<_, _>>()?;
        let instance = FormulaInstance { plan: Arc::clone(plan), anchor, areas };
        self.check_depth()?;
        let reader = self.reader;
        let caller = reader.run_for(Some(cell));
        let (mut stack, mut locals, mut arguments) = (Vec::new(), Vec::new(), Vec::new());
        let element_read = Cell::new(false);
        let mut run = Run {
            held: None,
            element_read: &element_read,
            criterion: true,
            float_status: Some(status),
            one_values: self.one_values,
            current_name: None,
            name_blocks: Vec::new(),
            random: self.random,
            week: self.week,
            instance: &instance,
            stack: &mut stack,
            calls: &mut *self.calls,
            locals: &mut locals,
            base: 0,
            depth: self.depth + 1,
            budget: self.budget,
            block_base: 0,
            arguments: &mut arguments,
            numeric: self.numeric,
            read_policy: self.read_policy,
            invocation: self.invocation.clone(),
            external_inputs: self.external_inputs,
            rtd_connector: self.rtd_connector,
            user_view: self.user_view.clone(),
            reference_handles: self.reference_handles,
            observation_reader: self.observation_reader,
            reader,
            catalog: self.catalog,
            functions: self.functions,
            function_diagnostics: self.function_diagnostics.as_deref_mut(),
            user_function_effects: self.user_function_effects.as_deref_mut(),
            conditional: None,
            observer: None,
        };
        let (mut cursor, mut remaining) = (BlockCursor::default(), usize::MAX);
        let value = match run.block_slice(0, &mut cursor, &mut remaining) {
            Ok(Some(value)) => match value.core_ref() {
                _ if value.callable_value().is_some() => Ok(value),
                CoreRef::Array(array) => run.worked(&first_element(array)),
                CoreRef::Reference(reference) => {
                    let first = match plan.form {
                        FormulaForm::Legacy => refops::intersect_cell(reference, cell),
                        FormulaForm::Dynamic => Some(reference.areas()[0].first()),
                    };
                    match first {
                        Some(at) => reader.value_of(&ReferenceLike::cell(at)),
                        None => Ok(CalcValue::error(WorksheetErrorCode::Value)),
                    }
                }
                _ => Ok(value),
            },
            Ok(None) => Err(match cursor.waiting_input() {
                Some(cell) => EvalFault::MissingInput { cell },
                None => not_modelled_by(
                    "a D function's criterion that waits for a user function",
                    "dc-bto1m",
                ),
            }),
            Err(fault) => Err(fault),
        };
        reader.run_for(caller);
        value
    }

    /// A LAMBDA's call for a kernel that keeps no progress: a cell still to be calculated ends the
    /// kernel's call, which runs again from its start once the cell is there.
    fn call_closure(
        &mut self,
        callee: &CalcValue,
        arguments: Vec<CalcValue>,
    ) -> Result<CalcValue, EvalFault> {
        match self.prepare_closure(callee, arguments)? {
            ClosureCall::Value(value) => Ok(value),
            ClosureCall::Block(call) => {
                let (frame, stack) = (call.frame, call.stack_floor(self.stack.len()));
                let (mut pending, mut remaining) = (Some(call), usize::MAX);
                if self.child_slice(&mut pending, &mut remaining, false)? {
                    Ok(self.stack.pop().expect("closure result"))
                } else {
                    self.locals.truncate(frame);
                    self.stack.truncate(stack);
                    Err(abandoned(pending.as_deref()))
                }
            }
        }
    }

    fn prepare_closure(
        &mut self,
        callee: &CalcValue,
        arguments: Vec<CalcValue>,
    ) -> Result<ClosureCall, EvalFault> {
        let argc = arguments.len();
        if let Some(function) = super::closure::FunctionValue::of(callee) {
            let target = function.target;
            // A count its entry does not take gives the function back ([`Self::invoke_slice`]).
            if !target.0.accepts(argc) {
                return Ok(ClosureCall::Value(callee.clone()));
            }
            let base = self.stack.len();
            self.stack.extend(arguments);
            return Ok(ClosureCall::Block(Box::new(PendingBlock {
                block: 0,
                frame: self.locals.len(),
                stack_base: self.block_base,
                cost: 0,
                cursor: BlockCursor { base: Some(base), ..BlockCursor::default() },
                name: None,
                named: false,
                lambda: None,
                called: Some((target, argc)),
                faces: None,
            })));
        }
        let Some(closure) = Closure::of(callee) else {
            return Ok(ClosureCall::Value(call_of_no_function(callee)));
        };
        if !std::sync::Arc::ptr_eq(&closure.plan, self.instance.plan()) {
            return Err(not_modelled("a LAMBDA value made by another formula"));
        }
        if argc > closure.params || argc < closure.required {
            return Ok(ClosureCall::Value(CalcValue::error(
                WorksheetErrorCode::Value,
            )));
        }
        // Excel's budget counts the call, its arguments and the evaluated operands waiting in the
        // calling block (the `1` of `1+f(n-1)`, a LET value); the call begins only if its
        // arguments also fit a second time, as they are bound ([`RECURSION_BUDGET`]).
        let waiting = self.stack.len().saturating_sub(self.block_base);
        let cost = CALL_COST + argc + waiting;
        if self.budget + cost + argc > RECURSION_BUDGET {
            return Err(EvalFault::RecursionBudget);
        }
        self.check_depth()?;
        let frame = self.locals.len();
        self.locals.extend(closure.captured.iter().cloned());
        self.locals.extend(arguments.into_iter().map(bound_whole));
        for _ in argc..closure.params {
            self.locals.push(CalcValue::missing());
        }
        Ok(ClosureCall::Block(Box::new(PendingBlock {
            block: closure.block,
            frame,
            stack_base: self.stack.len(),
            cost,
            cursor: BlockCursor::default(),
            name: None,
            named: false,
            lambda: Some(LambdaMark {
                caller: None,
                iteration: 0,
            }),
            called: None,
            faces: None,
        })))
    }

    /// The spill reference: the range spilled from the one cell the operand names, #REF! when
    /// that cell spills nothing.
    fn spill(&mut self) -> Result<(), EvalFault> {
        let operand = self.stack.pop().expect("an operand");
        let value = match operand.core_ref() {
            CoreRef::Reference(reference) => match reference.areas() {
                [area] if area.cell_count() == 1 => match self.reader.spill_extent(area.first()) {
                    SpillExtent::Area(area) => CalcValue::reference(ReferenceLike::area(area)),
                    SpillExtent::None => CalcValue::error(WorksheetErrorCode::Ref),
                    SpillExtent::NotModelled => {
                        return Err(EvalFault::NotModelled {
                            construct: "a spilled range reference (#) the reader does not know",
                            owner: "dc-b1l",
                        });
                    }
                },
                _ => CalcValue::error(WorksheetErrorCode::Ref),
            },
            CoreRef::Error(_) if operand.callable_value().is_none() => operand,
            _ => CalcValue::error(WorksheetErrorCode::Value),
        };
        self.stack.push(value);
        Ok(())
    }

    /// Shows the observer, when there is one, that `target` ran.
    fn show_call(&mut self, target: Target, synthetic: bool) {
        if let Some(held) = self.held.as_mut() {
            held.push(Held::Called { target, synthetic });
            return;
        }
        if let Some(observer) = self.observer.as_deref_mut() {
            observer.called(ExecutedCall {
                target: target.0,
                synthetic,
            });
        }
    }

    /// Shows the observer, when there is one, that `target` resolved reference text to `area`.
    fn show_resolved(&mut self, target: Target, area: GridArea) {
        if let Some(held) = self.held.as_mut() {
            held.push(Held::Resolved { target, area });
            return;
        }
        if let Some(observer) = self.observer.as_deref_mut() {
            observer.resolved(ResolvedReference {
                target: target.0,
                area,
            });
        }
    }

    /// Whether `fault` is a read of a cell whose producer is pending, which a waiting instruction
    /// answers by running again once the producer is done.
    fn would_wait(&self, fault: &EvalFault) -> bool {
        matches!(fault, EvalFault::MissingInput { cell } if self.reader.pending_producer(*cell))
    }

    /// A call's fault, with the reader's refusal when the kernel could not read a reference.
    fn function_fault(&self, fault: FunctionFault) -> EvalFault {
        let refusal = self.reader.take_refusal();
        match (&fault, refusal) {
            (FunctionFault::ReferenceUnreadable { .. }, Some(refusal)) => refusal.fault(),
            // A search probed an element not read yet: its cell is read, and the call runs again
            // once it is (dc-n15y2).
            (FunctionFault::UnreadElement { cell }, _) => EvalFault::MissingInput { cell: *cell },
            (FunctionFault::NotImplemented { .. }, Some(ReadRefusal::RequiresWorkbook)) => {
                ReadRefusal::RequiresWorkbook.fault()
            }
            _ => EvalFault::Function(fault),
        }
    }

    /// The check of a final `+` or `-`: pops the negations of its right and left operands, its
    /// result and its operands, and pushes the result, or 0 where Excel adjusts it
    /// ([`calc_func::adjust_final_sum`]). A left negation that is not a number leaves the left operand's
    /// exponent unknown, and a non-zero number result is then refused.
    fn near_zero_check(&mut self) -> Result<(), EvalFault> {
        let base = self.stack.len() - 5;
        // A result worked out over one value standing for a whole array carries its answer over
        // the whole ([`CalcValue::with_whole`]), and so do the operands the operation retained and
        // their negations: each face is adjusted by its own left operand, and the result keeps its
        // whole, which a formula naming CELL shows (Excel 16.0.20625, cfr2 fx-fn-b9u-4, U standing
        // for 3;1;4, A1:A5 holding 10..50 and B1:B5 1..5:
        // `=XLOOKUP(COUNT(U),B1:B5,A1:A5)+0*CELL("row",A1)` is 30 and
        // `=SUM(U)+0*CELL("row",A1)` 8).
        let face = |value: &CalcValue, whole: bool| match value.whole_face() {
            Some(face) if whole => face.clone(),
            _ => value.clone().without_whole(),
        };
        let adjusted = |whole: bool| -> Result<CalcValue, EvalFault> {
            let value = face(&self.stack[base + 2], whole);
            let Some(result) = value.as_number().filter(|result| *result != 0.0) else {
                return Ok(value);
            };
            let mut left = face(&self.stack[base + 3], whole).as_number();
            if left.is_none()
                && self.reader.lotus_evaluation()
                && matches!(face(&self.stack[base], whole).core_ref(), calc_func::value::CoreRef::Text(_))
            {
                // The sheet's Lotus evaluation option reads a text left operand of `+` as 0 (dc-4oy5).
                left = Some(0.0);
            }
            let Some(left) = left else {
                return Err(EvalFault::NearZeroFinalSum { result });
            };
            Ok(CalcValue::number(calc_func::adjust_final_sum(left, result)))
        };
        let seen = adjusted(false)?;
        let value = match self.stack[base + 2].whole_face() {
            Some(_) => seen.with_whole(adjusted(true)?),
            None => seen,
        };
        self.stack.truncate(base);
        self.stack.push(value);
        Ok(())
    }
}

/// Whether argument `index` of `target`, as admitted, is lifted over: an array at a parameter
/// that takes one value, or an array of references given to a function that lifts over one.
/// An array taken out of an array's cell (boxed, dc-h9u) is one value, never lifted over: where
/// one value is taken it was admitted as its first element, and a function that reads the value
/// whole sees it boxed (Excel 16.0.20625, sweep280 whole r13 S20:
/// `=ISEVEN(INDEX(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0),1,2))` is #VALUE!, as N's is).
fn is_lifted(target: Target, form: FormulaForm, index: usize, value: &CalcValue) -> bool {
    lifted_array(value).is_some_and(|array| !array.is_boxed() || lifts_box(target))
        && target.0.traits().lifts_admitted_array(
            index,
            form == FormulaForm::Dynamic,
            target.0.parameter_class(index) == Some(ParameterClass::Value)
                || target.0.lifts_arrays(index),
            || reference_array(value),
            || lifts_over_references(target, form),
        )
}

/// Whether a box ([`CalcArray::is_boxed`]) lifts `target` where an array would: an eager call runs
/// once per element of the box, whatever its size and in a legacy formula as in a dynamic-array one,
/// and gives what [`over_box_marked`] says. IF, CHOOSE, IFERROR and IFNA take a box as the one value
/// it is and hand it on ([`handed_on`], [`fallback_handed_on`]): Excel 16.0.20625, sweep280 whole
/// r14 op1, nm1, with B the box {8;3} or {8;5}: `=ROWS(B+0)` and `=ROWS(ABS(B))` are 2 while
/// `=ROWS(IFERROR(B,0))` is 1; r16 bx1, INDEX(7,0,0) the one-cell box of a formula that holds no
/// array function: `=QUOTIENT(INDEX(7,0,0),2)` and `=EDATE(INDEX(1,0,0),0)` are #VALUE! while
/// `=ABS(INDEX(-5,0,0))` is 5.
fn lifts_box(target: Target) -> bool {
    !target.0.argument_demand().is_lazy()
}

/// `array`, what `target` worked out element by element over the arguments at `lifted`, marked
/// as a box gives it (see [`CalcArray::value_boxed`] and [`CalcArray::over_box`]): an array with
/// no one value over such an array, and over a box taken out of a cell when the function reads
/// that argument itself (N, T, MATCH's match_type) or is one of the Analysis ToolPak's; a value
/// box over any other box. Excel 16.0.20625, sweep280 whole r14 fg2, op1, op2, B the box {7;2}:
/// `=QUOTIENT(B,1)`, `=EDATE(B,0)`, `=ERF(B)` and `=CONVERT(B,"m","m")` are #VALUE! with COUNTA 2,
/// while `=COUNTA(LEN(B))`, `=COUNTA(ROUND(B,0))` and `=COUNTA(ISNUMBER(B))` are 1 and
/// `=ROWS(LEN(B))` 2; `=ROWS(QUOTIENT(B+0,1))` is 2 and `=COUNTA(..)` of it 1. Only a call run over
/// boxes alone is: beside an ordinary array, `{1}` included, it gives an ordinary array (sweep280
/// whole r14 bs1, B the box {4;9}: `=SUM(B*{1})` 13, `=SUM(B+SEQUENCE(2))` 16, `=SUM(N(B)+{1,2})`
/// 32, `=SUM(EDATE(B,{0,0}))` 26), while `=N(B)+B*0` is #VALUE! and its SUM 13.
fn over_box_marked(target: Target, arguments: &[CalcValue], lifted: &[usize], array: CalcArray) -> CalcArray {
    let kind = |index: &usize| lifted_array(&arguments[*index]);
    if lifted.iter().filter_map(kind).any(CalcArray::is_over_box) {
        return array.over_box();
    }
    let reads_itself = |index: usize| {
        target.0.parameter_class(index) != Some(ParameterClass::Value)
            || calc_catalogue::arguments::toolpak(target.0.spelling())
    };
    let taken_out = lifted.iter().any(|index| {
        kind(index).is_some_and(|array| array.is_boxed() && !array.is_value_boxed()) && reads_itself(*index)
    });
    if taken_out {
        array.over_box()
    } else if lifted.iter().filter_map(kind).any(CalcArray::is_boxed) {
        array.value_boxed()
    } else {
        array
    }
}

/// Whether argument `index` of `target` can only be a reference.
fn takes_only_a_reference(target: Target, index: usize) -> bool {
    target.0.entry_class(index) == Some(EntryClass::Reference)
        || target.0.parameter_class(index) == Some(ParameterClass::Reference)
}

/// Whether a formula gives a computed value, an array included, where `target` takes only a
/// reference. Excel then runs the call as if every parameter took one value: once per element of
/// every array, the criteria's ranges included, and each element is refused as a value is there
/// (Excel 16.0.20625, sweep280 reflift: `=SUBTOTAL(9,IF(TRUE,{1,2}))` spills two #VALUE!,
/// `=RANK({1;2},IF(TRUE,{1,2}))` and `=COUNTIF(IF(TRUE,{1,2}),{1;2})` two by two, and
/// `=COUNTIF(IF(TRUE,#N/A),A1:A2)` is #N/A over #N/A).
///
/// A formula Excel stores in the older form does so too (Excel 16.0.20625, sweep280:
/// `=TYPE(ROW(INDEX({1;2;3},1)))` is 64, the type of an array), except that the functions which
/// lift over their criteria themselves do not lift over the ranges there.
fn refused(target: Target, arguments: &[CalcValue]) -> bool {
    arguments.iter().enumerate().any(|(index, value)| {
        value.as_reference().is_none()
            && takes_only_a_reference(target, index)
            && !reference_array(value)
    })
}

/// Whether argument `index` of a call that is [`refused`] is lifted over, beside those
/// [`is_lifted`] names.
fn is_lifted_when_refused(
    target: Target,
    form: FormulaForm,
    index: usize,
    value: &CalcValue,
) -> bool {
    lifted_array(value).is_some()
        && !reference_array(value)
        && (takes_only_a_reference(target, index)
            || form == FormulaForm::Dynamic && kernel_lifts(target, index))
}

/// A range at an argument that takes one value, in a call that an array beside it repeats
/// ([`calc_catalogue::refuses_range_by_turns`]). Excel 16.0.20625 (sweep280 multi1 to multi6, order1
/// and rel2 to rel4, 2026-12-17) works the elements row by row and reads each element's arguments
/// in the function's own order:
/// - A range not read before is #VALUE!, which ends the run as any error does. From then on the
///   argument holds the range's cells as an array.
/// - A run that holds such an array runs the function once per cell of it, row by row. Its answer
///   is that of the first cell, and the argument keeps the last cell's value. The other cells' runs
///   show in what they do to the ranges they meet.
///
/// `=EDATE({1;2;3},A2:A4)` over 2, 3, 4 is #VALUE!|62|124. `=AMORLINC(A1:A3,45000,45200,{0;0;0;0},0,
/// E1:E3,0)` is #VALUE! twice and then the call on A3 and E3; with `{0;"x";0;0}` it is #VALUE!
/// three times and then the call on A3 and E1.
struct RangeTurn {
    index: usize,
    area: GridArea,
    read: RangeRead,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RangeRead {
    NotYet,
    Cells,
    LastCell,
}

/// The range `value` is, when argument `index` of `target` reads it as [`RangeTurn`] says.
fn range_by_turns(target: Target, index: usize, value: &CalcValue) -> Option<GridArea> {
    match value.core_ref() {
        CoreRef::Reference(reference) => match reference.areas() {
            [area] if area.cell_count() > 1 && refuses_range_by_turns(target, index) => Some(*area),
            _ => None,
        },
        _ => None,
    }
}

fn refuses_range_by_turns(target: Target, index: usize) -> bool {
    calc_catalogue::declaration(target.0.id())
        .is_some_and(|entry| calc_catalogue::refuses_range_by_turns(entry, index))
}

/// Whether `target`'s kernel lifts over argument `index` itself, as the conditional functions do
/// over their criteria.
fn kernel_lifts(target: Target, index: usize) -> bool {
    calc_catalogue::declaration(target.0.id())
        .and_then(|entry| entry.parameter(index))
        .is_some_and(|parameter| parameter.kernel_lifts)
}

/// The measured reference-origin policy of these binary functions (OxFunc-Evidence,
/// W111 MROUND/QUOTIENT reference controls).
fn rejects_multi_cell_reference(target: Target, index: usize) -> bool {
    target.0.traits().reject_multi_cell_reference
        || calc_catalogue::declaration(target.0.id())
            .is_some_and(|entry| calc_catalogue::rejects_multi_cell_reference(entry, index))
}

/// Whether `target` passes the elements of its argument `index`, an array, on without using them
/// (dc-n15y2, Excel 16.0.20625, batches c4-c6 and c11 of 2026-12-17): it moves or picks them
/// (`=INDEX(B2:E2*1,1,1)` is B2 where E2 is the formula's cell, as are TAKE, DROP, CHOOSECOLS,
/// CHOOSEROWS, EXPAND, WRAPROWS, WRAPCOLS, TRANSPOSE, FILTER's and SORTBY's data, TOCOL and TOROW
/// keeping every element, and every argument of VSTACK and HSTACK: batch c12 of 2026-12-18,
/// `=INDEX(VSTACK(B2:E2*1,1),2,1)` is 1), or it reads only the array's size (ROWS, COLUMNS, TYPE,
/// AREAS and ISREF: `=TYPE(B2:E2*1)` is 64). A single value is always read.
fn passes_unread(target: Target, arguments: &[CalcValue], index: usize) -> bool {
    let value = &arguments[index];
    if value.as_array().is_none() || value.callable_value().is_some() {
        return false;
    }
    let name = target.0.spelling();
    if matches!(name, "VSTACK" | "HSTACK") {
        return true;
    }
    if index != 0 {
        return false;
    }
    if matches!(name, "TOCOL" | "TOROW") {
        return arguments
            .get(1)
            .is_none_or(|ignore| ignore.is_missing() || ignore.as_number() == Some(0.0));
    }
    matches!(
        name,
        "INDEX"
            | "TAKE"
            | "DROP"
            | "CHOOSECOLS"
            | "CHOOSEROWS"
            | "EXPAND"
            | "WRAPROWS"
            | "WRAPCOLS"
            | "TRANSPOSE"
            | "FILTER"
            | "SORTBY"
            | "ROWS"
            | "COLUMNS"
            | "TYPE"
            | "AREAS"
            | "ISREF"
    )
}

/// What is left to do for one element of a lifted call that was given an element not read yet
/// (dc-6l85e): the call on that element, run when the element is used ([`Run::worked`]). The
/// copies of the element share it, so it runs once.
struct Deferred {
    target: Target,
    /// The element's arguments, those not read yet among them.
    arguments: Vec<CalcValue>,
    run: DeferredRun,
    result: std::sync::OnceLock<CalcValue>,
}

/// How a [`Deferred`] call runs.
enum DeferredRun {
    /// [`Run::eager`]; whether the call runs once per reference of an array of references.
    Eager { over_references: bool },
    /// Not at all: an array was too small for the element at this argument ([`padded`]).
    Padded(usize),
    /// [`Run::lazy_element`], with the references the element took from arrays of references.
    Lazy(Vec<CalcValue>),
}

impl Deferred {
    /// The element that stands for `target` on `arguments` until it is used.
    fn element(target: Target, arguments: &[CalcValue], run: DeferredRun) -> CalcValue {
        let cell = arguments
            .iter()
            .find_map(CalcValue::unread_cell)
            .expect("an argument not read yet");
        CalcValue::unread_with_work(
            cell,
            Arc::new(Deferred {
                target,
                arguments: arguments.to_vec(),
                run,
                result: std::sync::OnceLock::new(),
            }),
        )
    }
}

/// The element of a lifted call for which the array at argument `index` is too small. W111's
/// independent depreciation controls: a formed earlier error precedes padding, while a later
/// optional error and text coercion do not. Operators keep their separately measured padding policy.
fn padded(target: Target, element: &[CalcValue], index: usize) -> CalcValue {
    (target.0.notation() == calc_func::Notation::Call)
        .then(|| {
            element[..index].iter().find(|value| {
                value.callable_value().is_none() && matches!(value.core_ref(), CoreRef::Error(_))
            })
        })
        .flatten()
        .cloned()
        .unwrap_or_else(|| CalcValue::error(WorksheetErrorCode::NA))
}

/// Whether a lifted call's elements read what the ones before them left ([`SharedWeek`]).
fn runs_in_order(target: Target) -> bool {
    use calc_catalogue::ported::dates::{ISOWEEKNUM, WEEKNUM};
    [WEEKNUM, ISOWEEKNUM].contains(&target.0.id())
}

/// Reads the first element of `values`, row by row, that was not read yet ([`CalcValue::unread`]):
/// a function that is given one uses it, and fails as the read of its cell does (dc-n15y2).
fn read_unread<'a>(values: impl IntoIterator<Item = &'a CalcValue>) -> Result<(), EvalFault> {
    match values.into_iter().find_map(first_unread) {
        Some(cell) => Err(EvalFault::MissingInput { cell }),
        None => Ok(()),
    }
}

/// Whether `fault` asks for the cell of an element of `values` not read yet: a kernel used it
/// ([`calc_func::FunctionFault::UnreadElement`]).
fn asks_for_unread(fault: &EvalFault, values: &[CalcValue]) -> bool {
    let EvalFault::MissingInput { cell } = fault else {
        return false;
    };
    values.iter().any(|value| match value.core_ref() {
        CoreRef::Array(array) if value.callable_value().is_none() => {
            array.iter_row_major().any(|element| element.unread_cell() == Some(*cell))
        }
        _ => value.unread_cell() == Some(*cell),
    })
}

/// The cell of the first element of `value`, row by row, not read yet.
fn first_unread(value: &CalcValue) -> Option<CellKey> {
    match value.core_ref() {
        CoreRef::Array(array) if value.callable_value().is_none() => {
            array.iter_row_major().find_map(CalcValue::unread_cell)
        }
        _ => value.unread_cell(),
    }
}

/// How an eager call goes on when its arguments hold elements not read yet (dc-n15y2).
enum UnreadPlan {
    /// As the arguments are: none is held back, or the call passes those it is given on.
    AsGiven,
    /// On these arguments instead; with `search`, a result equal to its value (nothing found)
    /// reads its cell.
    Run {
        arguments: Vec<CalcValue>,
        search: Option<(CellKey, CalcValue)>,
        /// The positions of a result element by element that hold the elements not read yet.
        held: Option<Vec<(usize, CalcValue)>>,
    },
}

/// The functions that read their arguments in order, each array row by row, and stop at the
/// first error, which is their result (Excel 16.0.20625, batch c11 of 2026-12-17: with B2 #N/A and
/// E2 the formula's cell, `=AVERAGE(B2:E2*1)`, `=SUMPRODUCT({1,0,0,0},B2:E2*1)` and
/// `=TEXTJOIN(",",TRUE,B2:E2&"")` are #N/A, where `=COUNT(B2:E2*1)` reads every element).
/// Batch c12 of 2026-12-18 adds the others measured: with B2 #N/A, `=MIN(B2:E2*1)`,
/// `=VAR.S(B2:E2*1)`, `=PERCENTILE(B2:E2*1,0.5)` and `=NPV(0.1,B2:E2*1)` are #N/A and
/// `=IRR(B2:E2*1-5)` #VALUE!.
const STOP_AT_FIRST_ERROR: &[&str] = &[
    "SUM", "AVERAGE", "MAX", "PRODUCT", "AND", "OR", "XOR", "LARGE", "SMALL", "MEDIAN", "STDEV",
    "SUMPRODUCT", "TEXTJOIN", "CONCAT", "MMULT", "MIN", "MAXA", "MINA", "AVERAGEA", "VAR",
    "VAR.S", "VARP", "STDEV.S", "STDEV.P", "STDEVA", "GEOMEAN", "HARMEAN", "DEVSQ", "AVEDEV",
    "KURT", "SKEW", "SUMSQ", "PERCENTILE", "PERCENTILE.INC", "PERCENTILE.EXC", "QUARTILE",
    "QUARTILE.INC", "QUARTILE.EXC", "MODE", "NPV", "IRR",
];

/// The order statistics among them, which read their direct arguments, the selector among them,
/// before the values an array holds (calc-func's `nth`, `percentile` and `quartile`: LARGE's k,
/// PERCENTILE's p and QUARTILE's quart come before the array's errors, Excel 16.0.20625, sweep280
/// stats r3 order2: `=LARGE({1,#DIV/0!,3},NA())` and `=PERCENTILE.EXC({1,#DIV/0!,3},NA())` are
/// #N/A). The `.INC` and `.EXC` spellings run PERCENTILE's and QUARTILE's own reading.
const SELECTOR_FIRST: &[&str] = &[
    "LARGE", "SMALL", "PERCENTILE", "PERCENTILE.INC", "PERCENTILE.EXC", "QUARTILE",
    "QUARTILE.INC", "QUARTILE.EXC",
];

/// The functions whose kernel works out each element of an array on its own (`=T(B2:E2&"")`
/// spills, and `=INDEX(T(B2:E2&""),1,1)` is B2's text where E2 is the formula's cell, batch c12 of
/// 2026-12-18): an element not read yet stays one in the result.
const ELEMENT_BY_ELEMENT: &[&str] = &["N", "T"];

fn unread_plan(target: Target, arguments: &[CalcValue]) -> Result<UnreadPlan, EvalFault> {
    if arguments.iter().all(|value| first_unread(value).is_none()) {
        return Ok(UnreadPlan::AsGiven);
    }
    let name = target.0.spelling();
    if STOP_AT_FIRST_ERROR.contains(&name)
        && let Some(plan) = first_error_plan(arguments, SELECTOR_FIRST.contains(&name))?
    {
        return Ok(plan);
    }
    if let Some(plan) = search_plan(target, arguments)? {
        return Ok(plan);
    }
    if ELEMENT_BY_ELEMENT.contains(&target.0.spelling())
        && let [value] = arguments
        && let Some(array) = value.as_array().filter(|_| value.callable_value().is_none())
    {
        let held: Vec<(usize, CalcValue)> = array
            .iter_row_major()
            .enumerate()
            .filter(|(_, element)| element.unread_cell().is_some())
            .map(|(at, element)| (at, element.clone()))
            .collect();
        let cells = array
            .iter_row_major()
            .map(|element| match element.unread_cell() {
                Some(_) => CalcValue::empty(),
                None => element.clone(),
            })
            .collect();
        let given = CalcValue::array(array.with_cells(cells).expect("the same cells"));
        return Ok(UnreadPlan::Run { arguments: vec![given], search: None, held: Some(held) });
    }
    if let Some(plan) = compared_plan(target, arguments) {
        return plan;
    }
    read_unread(
        arguments
            .iter()
            .enumerate()
            .filter(|(index, _)| !passes_unread(target, arguments, *index))
            .map(|(_, value)| value),
    )?;
    Ok(UnreadPlan::AsGiven)
}

/// SORT, SORTBY and UNIQUE given an array holding elements not read yet: the call is given those
/// its comparisons do not reach, and reads one when a comparison reaches it (dc-n15y2, batches c6
/// and c11 of 2026-12-17: `=INDEX(SORT(B2:E2),1,1)` and `=INDEX(UNIQUE(B2:E2),1,1)` are B2 where
/// E2 is the formula's cell, one row having nothing to be compared with, and so is
/// `=INDEX(UNIQUE(B2:C3),1,1)` in C3 where B2 and B3 differ). SORT's data and SORTBY's data and
/// by_arrays go to the kernel as they are, and its comparison asks for an element not read yet
/// (calc-func arrays.rs `sorted_indices`, FunctionFault::UnreadElement), so that a later key is
/// read only where the earlier ones tie; their options are read. UNIQUE compares two lines element
/// by element up to the first difference; a pair of elements whose difference is not certain
/// ([`clearly_different`]) reads on. `None` when the call is none of them, or UNIQUE's option is
/// not a plain number: then every element is read.
fn compared_plan(target: Target, arguments: &[CalcValue]) -> Option<Result<UnreadPlan, EvalFault>> {
    let name = target.0.spelling();
    if matches!(name, "SORT" | "SORTBY") {
        // An array: a single value is always read.
        let compared = |index: usize, value: &CalcValue| {
            (index == 0 || name == "SORTBY" && index % 2 == 1)
                && value.as_array().is_some()
                && value.callable_value().is_none()
        };
        return Some(
            read_unread(
                arguments
                    .iter()
                    .enumerate()
                    .filter(|(index, value)| !compared(*index, value))
                    .map(|(_, value)| value),
            )
            .map(|()| UnreadPlan::AsGiven),
        );
    }
    if name != "UNIQUE" {
        return None;
    }
    let first = arguments.first()?;
    let array = first.as_array().filter(|_| first.callable_value().is_none())?;
    let number = |index: usize| -> Option<Option<f64>> {
        match arguments.get(index) {
            None => Some(None),
            Some(value) if value.is_missing() => Some(None),
            Some(value) => value
                .as_number()
                .or_else(|| value.as_logical().map(f64::from))
                .map(Some),
        }
    };
    if let Err(fault) = read_unread(&arguments[1..]) {
        return Some(Err(fault));
    }
    let by_col = number(1)?.is_some_and(|flag| flag != 0.0);
    let shape = array.shape();
    let (len, width) = if by_col {
        (shape.cols, shape.rows)
    } else {
        (shape.rows, shape.cols)
    };
    let at = |line: usize, position: usize| {
        let (row, col) = if by_col {
            (position, line)
        } else {
            (line, position)
        };
        array.get(row, col).expect("a cell of the array")
    };
    let needed = if len < 2 {
        None
    } else {
        let mut needed = None;
        'pairs: for i in 1..len {
            for j in 0..i {
                for k in 0..width {
                    let (x, y) = (at(j, k), at(i, k));
                    if let Some(cell) = x.unread_cell().or_else(|| y.unread_cell()) {
                        needed = Some(cell);
                        break 'pairs;
                    }
                    if clearly_different(x, y) {
                        break;
                    }
                }
            }
        }
        needed
    };
    Some(match needed {
        Some(cell) => Err(EvalFault::MissingInput { cell }),
        None => Ok(UnreadPlan::AsGiven),
    })
}

/// Whether UNIQUE certainly finds two elements different: two finite numbers, two logicals or two
/// errors that are not equal, or two of a number, a text, a logical and an error (batch c11 of
/// 2026-12-17: `=INDEX(UNIQUE(B2:C3),1,1)` in C3 is B2's #N/A where B3 is 5). Two texts may be
/// equal under its collation, and an empty cell or a callable is left to the comparison.
fn clearly_different(x: &CalcValue, y: &CalcValue) -> bool {
    if x.callable_value().is_some() || y.callable_value().is_some() {
        return false;
    }
    match (x.core_ref(), y.core_ref()) {
        (CoreRef::Number(a), CoreRef::Number(b)) => {
            a.is_finite()
                && b.is_finite()
                && !x.is_excel_overflow()
                && !y.is_excel_overflow()
                && a != b
        }
        (CoreRef::Logical(a), CoreRef::Logical(b)) => a != b,
        (CoreRef::Error(a), CoreRef::Error(b)) => a != b,
        (CoreRef::Number(_), CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Error(_))
        | (CoreRef::Text(_), CoreRef::Number(_) | CoreRef::Logical(_) | CoreRef::Error(_))
        | (CoreRef::Logical(_), CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Error(_))
        | (CoreRef::Error(_), CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Logical(_)) => true,
        _ => false,
    }
}

/// A function that stops at the first error: when an error comes before every element not read
/// yet, the call runs with that error in their place, and it is the result; otherwise the first of
/// them is read. The arguments are read in order, or with `direct_first` the values given directly
/// before those arrays hold ([`SELECTOR_FIRST`]).
fn first_error_plan(
    arguments: &[CalcValue],
    direct_first: bool,
) -> Result<Option<UnreadPlan>, EvalFault> {
    let held = |value: &CalcValue| {
        matches!(value.core_ref(), CoreRef::Array(_)) && value.callable_value().is_none()
    };
    let elements = |value: &CalcValue| -> Vec<CalcValue> {
        match value.core_ref() {
            CoreRef::Array(array) if held(value) => array.iter_row_major().cloned().collect(),
            _ => vec![value.clone()],
        }
    };
    let order: Vec<&CalcValue> = if direct_first {
        let (arrays, direct): (Vec<&CalcValue>, Vec<&CalcValue>) =
            arguments.iter().partition(|value| held(*value));
        direct.into_iter().chain(arrays).collect()
    } else {
        arguments.iter().collect()
    };
    let mut first = None;
    'scan: for value in order {
        for element in elements(value) {
            if let Some(cell) = element.unread_cell() {
                return Err(EvalFault::MissingInput { cell });
            }
            let error = matches!(element.core_ref(), CoreRef::Error(_));
            if element.callable_value().is_none() && error {
                first = Some(element);
                break 'scan;
            }
        }
    }
    let Some(error) = first else {
        return Ok(None);
    };
    let replaced = arguments
        .iter()
        .map(|value| match value.core_ref() {
            CoreRef::Array(array)
                if value.callable_value().is_none() && first_unread(value).is_some() =>
            {
                let cells = array
                    .iter_row_major()
                    .map(|element| match element.unread_cell() {
                        Some(_) => error.clone(),
                        None => element.clone(),
                    })
                    .collect();
                CalcValue::array(array.with_cells(cells).expect("the same cells"))
            }
            _ if value.unread_cell().is_some() => error.clone(),
            _ => value.clone(),
        })
        .collect();
    Ok(Some(UnreadPlan::Run { arguments: replaced, search: None, held: None }))
}

/// An exact search (MATCH 0, XMATCH and XLOOKUP exact or by wildcard, first or last to the other
/// end, VLOOKUP and HLOOKUP FALSE) stops at its match (Excel 16.0.20625, batch c11 of 2026-12-17:
/// with E2 the formula's cell, `=MATCH(3,B2:E2*1,0)` is 2 and `=HLOOKUP(20,B2:E2*1,1,FALSE)` 20).
/// The elements of its search line from the first not read yet on are given as values nothing
/// matches; a result that is "not found" then reads that element. The other elements of a table
/// and XLOOKUP's results are passed on; every other argument is read.
fn search_plan(target: Target, arguments: &[CalcValue]) -> Result<Option<UnreadPlan>, EvalFault> {
    let name = target.0.spelling();
    let number = |index: usize, default: f64| match arguments.get(index) {
        None => Some(default),
        Some(value) => value
            .as_number()
            .or_else(|| value.as_logical().map(|logical| if logical { 1.0 } else { 0.0 })),
    };
    // XMATCH's and XLOOKUP's match_mode and search_mode as their kernel reads them (calc-func
    // lookup.rs, `modes`): an omitted mode is its default, a blank one 0, any other number or
    // logical its whole-number floor, and a text of a sign and digits (`"0"`, `"-1"`) the number
    // it spells, as in every locale. A mode of another kind reads every element.
    let whole_text = |text: &calc_func::value::ExcelText| {
        let text = text.to_string_lossy();
        let (sign, digits) = match text.strip_prefix('-') {
            Some(digits) => (-1.0, digits),
            None => (1.0, text.strip_prefix('+').unwrap_or(&text)),
        };
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        calc_func::number_literal(digits).map(|number| sign * number)
    };
    let mode_number = |index: usize, default: f64| match arguments.get(index) {
        None => Some(default),
        Some(value) if value.is_missing() => Some(default),
        Some(value) if value.is_empty() => Some(0.0),
        Some(value) => match value.as_text() {
            Some(text) => whole_text(text),
            None => number(index, default).map(calc_func::whole_number_floor),
        },
    };
    // An exact, wildcard or regex match stops at the first hit in the search's order.
    let exact =
        |mode: Option<f64>| matches!(mode, Some(mode) if mode == 0.0 || mode == 2.0 || mode == 3.0);
    // The next smaller or larger stops at an exact match (batch c12 of 2026-12-18:
    // `=XMATCH(3,B2:E2*1,-1)` is 2 where E2 is the formula's cell): the call is asked for one, and
    // finding none it reads on.
    let nearest = |mode: Option<f64>| matches!(mode, Some(mode) if mode == -1.0 || mode == 1.0);
    let mode_at = match name {
        "XMATCH" => Some(2),
        "XLOOKUP" => Some(4),
        _ => None,
    };
    let ends = |search: Option<f64>| match search {
        Some(search) if search == 1.0 => Some(false),
        Some(search) if search == -1.0 => Some(true),
        _ => None,
    };
    // A search that bisects or walks reads only the elements it probes (batch c12 of 2026-12-18:
    // `=MATCH(3,B86:E86*1,-1)+B86` in E86 is 22, the walk stopping at the 3, and
    // `=XMATCH(3,B78:E78*1,0,-2)+B78` in E78 is 22): MATCH with match_type 1 or -1, XMATCH and
    // XLOOKUP with search_mode 2 or -2, VLOOKUP and HLOOKUP in approximate mode, and LOOKUP are
    // given their arrays as they are, and the kernel asks for an element not read yet when it
    // probes one (calc-func lookup.rs, FunctionFault::UnreadElement). A mode that is no plain
    // number reads every element, as before.
    let probes = match name {
        "MATCH" => matches!(number(2, 1.0), Some(mode) if mode != 0.0),
        "XMATCH" | "XLOOKUP" => {
            let search = if name == "XMATCH" { 3 } else { 5 };
            matches!(mode_number(search, 1.0), Some(search) if search == 2.0 || search == -2.0)
        }
        "VLOOKUP" | "HLOOKUP" => matches!(number(3, 1.0), Some(mode) if mode != 0.0),
        "LOOKUP" => true,
        _ => false,
    };
    if probes {
        let given = |index: usize| {
            index == 1
                || matches!(name, "XLOOKUP" | "LOOKUP")
                    && index == 2
                    && arguments[2].as_array().is_some()
        };
        read_unread(
            arguments
                .iter()
                .enumerate()
                .filter(|(index, _)| !given(*index))
                .map(|(_, value)| value),
        )?;
        return Ok(Some(UnreadPlan::AsGiven));
    }
    let reverse = match name {
        "MATCH" if arguments.len() == 3 && number(2, 1.0) == Some(0.0) => false,
        "XMATCH" | "XLOOKUP" => {
            // match_mode and search_mode: XMATCH's third and fourth, XLOOKUP's fifth and sixth.
            let (mode, search) = if name == "XMATCH" { (2, 3) } else { (4, 5) };
            if !(exact(mode_number(mode, 0.0)) || nearest(mode_number(mode, 0.0))) {
                return Ok(None);
            }
            match ends(mode_number(search, 1.0)) {
                Some(reverse) => reverse,
                None => return Ok(None),
            }
        }
        "VLOOKUP" | "HLOOKUP" if arguments.len() == 4 && number(3, 1.0) == Some(0.0) => false,
        _ => return Ok(None),
    };
    let Some(table) = arguments.get(1).filter(|value| value.callable_value().is_none()) else {
        return Ok(None);
    };
    let passed = |index: usize| {
        index == 1 || name == "XLOOKUP" && index == 2 && arguments[2].as_array().is_some()
    };
    read_unread(
        arguments
            .iter()
            .enumerate()
            .filter(|(index, _)| !passed(*index))
            .map(|(_, value)| value),
    )?;
    let Some(array) = table.as_array() else {
        return Ok(Some(UnreadPlan::AsGiven));
    };
    let shape = array.shape();
    let mut line: Vec<usize> = match name {
        "VLOOKUP" => (0..shape.rows).map(|row| row * shape.cols).collect(),
        "HLOOKUP" => (0..shape.cols).collect(),
        _ if shape.rows == 1 || shape.cols == 1 => (0..shape.rows * shape.cols).collect(),
        _ => {
            read_unread([table])?;
            return Ok(Some(UnreadPlan::AsGiven));
        }
    };
    if reverse {
        line.reverse();
    }
    let cells: Vec<CalcValue> = array.iter_row_major().cloned().collect();
    let Some(first) = line.iter().position(|at| cells[*at].unread_cell().is_some()) else {
        return Ok(Some(UnreadPlan::AsGiven));
    };
    let cell = cells[line[first]].unread_cell().expect("an element not read yet");
    let mut held = cells;
    for at in &line[first..] {
        held[*at] = CalcValue::unread(cell);
    }
    let mut given = arguments.to_vec();
    given[1] = CalcValue::array(array.with_cells(held).expect("the same cells"));
    if let Some(at) = mode_at
        && nearest(mode_number(at, 0.0))
    {
        given[at] = CalcValue::number(0.0);
    }
    let not_found = match arguments.get(3) {
        Some(fallback) if name == "XLOOKUP" && !fallback.is_missing() => fallback.clone(),
        _ => CalcValue::error(WorksheetErrorCode::NA),
    };
    Ok(Some(UnreadPlan::Run { arguments: given, search: Some((cell, not_found)), held: None }))
}

/// Whether `target` runs once per reference of an array of references in a formula of `form`.
fn lifts_over_references(target: Target, form: FormulaForm) -> bool {
    match form {
        FormulaForm::Legacy => target.0.legacy_lifts_over_references(),
        _ => target.0.traits().lift_dynamic_references,
    }
}

/// The functions that run once per reference of an array of references in a legacy formula
/// (dc-b1l, the catalogue's dcb1l_language rows, Excel 16.0.20527, 2026-10-30, over 1, 2, 3 in
/// E1:E3: `=SUM(SUBTOTAL(9,OFFSET(E1,{0;1},0,2)))` is 8, `=SUM(N(OFFSET(E1,{0;1;2},0)))` 6,
/// `=SUM(SUMIF(OFFSET(E1,{0;1},0,2),">1"))` 7, `=SUMPRODUCT(AREAS(OFFSET(E1,{0;1},0)))` 2). Any
/// other function given one takes its first reference (`=SUM(OFFSET(E1,{0,1,2},0))` is 1,
/// `=ROWS(...)` 1, `=ISREF(...)` TRUE, `=SUMPRODUCT(ROW(OFFSET(E1,{0;1},0)))` 1).

/// Whether `value` is an array holding a reference: OFFSET or INDIRECT lifted over an array
/// (dc-b1l).
fn reference_array(value: &CalcValue) -> bool {
    // A reference a group's cell holds is that cell's value, not one of an array of references
    // ([`CalcValue::group_cell_reference`]): `=ROWS(GROUPBY({"a";"b"},{1;3},LAMBDA(x,B1:C1),0,0))`
    // is 2 (Excel 16.0.20625, sweep280 money r11 GR1).
    lifted_array(value).is_some_and(|array| {
        array.iter_row_major().any(|element| {
            matches!(element.core_ref(), CoreRef::Reference(_)) && !element.is_group_cell_reference()
        })
    })
}

/// The functions that run once per reference of an array of references given where they take a
/// reference (dc-b1l, Excel 16.0.20527 through COM, 2026-10-30: `=SUBTOTAL(9,OFFSET(A1,{0;1;2},0,2))`
/// spills 3|5|7, `=SUMIF(OFFSET(A1,{0;1},0,3),">2")` 3|7, `=N(OFFSET(A1,{0;1;2},0))` 1|2|3, and
/// COUNTIF, AVERAGEIF, SUMIFS, AREAS, ROW, CELL, INDEX and T likewise).

/// The functions measured to take an array of references whole (dc-b1l, 2026-10-30): SUM,
/// AVERAGE and MAX read each reference's first cell (`=SUM(OFFSET(A1,{0;1;2},0,2))` is 6 over
/// 1..6 in A1:A6), COUNT counts none of them and COUNTA each, ROWS counts the array's rows and
/// ISREF is FALSE.

/// The one value of `array`, an array given on as one value or a box: what a call over its one
/// value worked out ([`CalcArray::seen_as_one_value`]), or else its first element.
fn one_value(array: &CalcArray) -> CalcValue {
    array
        .seen_as_one_value()
        .map(|seen| seen.clone().without_whole())
        .unwrap_or_else(|| first_element(array))
}

/// The first element of `array`, as one value (a blank as Empty).
fn first_element(array: &CalcArray) -> CalcValue {
    let value = array.get(0, 0).expect("a non-empty array");
    match value.core_ref() {
        CoreRef::Missing => CalcValue::empty(),
        _ => value.clone(),
    }
}

/// An array given on as one value ([`CalcArray::given_as_one_value`]: FILTER's fallback or
/// TRANSPOSE of an array taken out of a group's cell) as argument `index` of `target` reads it: an
/// operator, and a parameter that runs the call once per element, the whole array; a parameter
/// that takes an array whole its first element (Excel 16.0.20625, sweep280 money r11 OV1, OV2: with
/// t the one-value column 1;2;3, `=t*10`, `=ISNUMBER(t)`, `=ABS(t)` and `=N(t)` spill three
/// rows, while `=ROWS(SORT(t))`, `=ROWS(TAKE(t,5))`, `=ROWS(HSTACK(t,1))`, `=SUM(t)`,
/// `=COUNT(t)` and `=CONCAT(t)` see one value, 1, and `=MATCH(3,t,0)` is #N/A). Not this rule:
/// What the value is, when the function sees one value, is the array's own
/// ([`CalcArray::seen_as_one_value`]) or its first element; the whole array is then given back
/// too, for a function that returns an array ([`calc_catalogue::arguments::returns_array`]):
/// its call is worked out over both ([`Run::call_admitted`]).
fn one_value_admitted(
    target: Target,
    form: FormulaForm,
    index: usize,
    value: CalcValue,
) -> (CalcValue, Option<CalcValue>) {
    // What a call worked out over such an array is worked out over both again
    // ([`CalcValue::with_whole`]).
    if let Some(whole) = value.whole_face() {
        let whole = whole.clone();
        return (value.without_whole(), Some(whole));
    }
    match value.core_ref() {
        CoreRef::Array(array) if array.is_one_value() && value.callable_value().is_none() => {
            // What IFERROR or IFNA worked out an aggregate place reads whole ([`Run::over_one_value`]).
            if array.is_one_value_worked_out()
                && target.0.legacy_place(index).is_some_and(calc_func::LegacyPlace::aggregates)
                && !works_out_both(target, form, index, &value)
            {
                return (CalcValue::array(array.clone().ordinary()), None);
            }
            // IF, CHOOSE, IFERROR and the others that give an argument back pass it on as it is
            // (`=ROWS(IFERROR(t,0))` and `=ROWS(CHOOSE(1,t))` are 1).
            // MAP, BYROW, BYCOL, SCAN and REDUCE take the whole array as it is
            // ([`calc_catalogue::arguments::reads_one_value_whole`]).
            if chooses(target)
                || target.0.argument_demand() == ArgumentDemand::FallbackOnError
                || calc_catalogue::arguments::reads_one_value_whole(target.0.spelling())
            {
                return (value, None);
            }
            let whole = CalcValue::array(array.clone().ordinary());
            // A function that runs once per reference does so from its first such position
            // (`=T(t)` spills, `=AGGREGATE(14,6,t,1)` sees 1: sweep280 stats r9 grp2).
            // A place that takes only a reference (ISFORMULA's, FORMULATEXT's) runs once per element
            // of a computed array, but given one value standing for a whole array it is worked out
            // over both, as a function that returns an array is (Excel 16.0.20625, sweep280 whole r14
            // isf1, t standing for 5;2;6: `=LET(t,..,ISFORMULA(t))` spills three #VALUE! while
            // `=LET(t,..,ROWS(ISFORMULA(t)))` is #VALUE!, as `=ROWS(FORMULATEXT(t))` is, and
            // `=LET(a,{1;2;3},ROWS(ISFORMULA(a)))` is 3).
            let seen = || one_value(array);
            if let Some((seen, whole)) = read_as_reference(target, form, index, array) {
                return (seen, Some(whole));
            }
            if let Some(area) = per_reference_whole(target, index, array) {
                return (seen(), Some(area));
            }
            if works_out_both(target, form, index, &value) {
                return (seen(), Some(whole_read_where(target, index, array).unwrap_or(whole)));
            }
            // A place that reads an array whole and intersects a reference in a legacy formula
            // (TRANSPOSE's, TYPE's) reads what a reference operand gives, an array handed on as one
            // value, as the whole it stands for ([`CalcArray::given_on_by`]; sweep280 whole r14 nm1,
            // vf3, r15 ix2, t standing for 40;50;60;70: `=COLUMNS(TRANSPOSE(IF(TRUE,t)))` 4,
            // `=TYPE(IF(TRUE,t))` and `=TYPE(INDEX(t,1))` 64, while `=TYPE(t)` is 1 and
            // `=TYPE(XLOOKUP(60,t,t))` 16). The whole such an array stands for is a reference
            // where it holds the cells of a reference the call gave over the whole
            // ([`whole_reference`]): that reference is read, as a reference operand is (cfr2
            // fx-fn-178-1, U standing for 3;1;4: `=TYPE(INDIRECT("A"&COUNT(U)))` is 1, the type of
            // A3, not 64).
            if array.is_one_value_handed_on()
                && target.0.legacy_place(index).is_some_and(|place| place.aggregates() && place.intersects_reference(false))
            {
                return (whole_reference(array).unwrap_or(whole), None);
            }
            if target.0.notation() != calc_func::Notation::Call || runs_per_element(target, form, index, &whole) {
                (whole, None)
            } else {
                (seen(), Some(whole_read_where(target, index, array).unwrap_or(whole)))
            }
        }
        _ => (value, None),
    }
}

/// The faces of `operand` of a reference operator ([`Run::reference_operator`]): the one value's
/// reference and the whole's, where the operand carries the whole's reference
/// ([`CalcValue::with_whole`]) or is an array given on as one value seen as such a reference (the
/// cells of an area, [`Run::both_faces`]).
fn reference_faces(operand: &CalcValue) -> Option<(CalcValue, CalcValue)> {
    let carried = |value: &CalcValue| {
        let whole = value.whole_face().filter(|whole| whole.as_reference().is_some())?.clone();
        value.as_reference().is_some().then(|| (value.clone().without_whole(), whole))
    };
    if operand.callable_value().is_some() {
        return None;
    }
    match operand.as_array() {
        Some(array) if array.is_one_value() => array.seen_as_one_value().and_then(carried),
        Some(_) => None,
        None => carried(operand),
    }
}

/// `seen`, a call's answer over the one values, carrying `whole`, its answer over the whole arrays,
/// where both are references ([`Run::over_whole_and_one_value`]); anything else as it is.
fn carrying_whole_reference(seen: CalcValue, whole: CalcValue) -> CalcValue {
    let reference = |value: &CalcValue| value.as_reference().is_some() && value.callable_value().is_none();
    if reference(&seen) && reference(&whole) {
        seen.without_whole().with_whole(whole.without_whole())
    } else {
        seen
    }
}

/// What a place that takes one reference, `index` of `target`, reads over the whole of `array`, the
/// cells of a reference held as an area that INDIRECT, OFFSET or INDEX gave over the whole, which the
/// one value carries ([`Run::over_both_faces`]): that reference, as it reads the one value's
/// reference over the one value, so that the call shows where the whole's cells are. A place that
/// runs once per reference reads both areas as any call reads both faces ([`per_reference_whole`]),
/// and no place reads where the cells are over what was worked out element by element. Excel
/// 16.0.20625, U standing for 3;1;4, A1:A5 holding 10..50: cfr2 fx-fn-178-1:
/// `=ROW(INDIRECT("A"&COUNT(U)))` is 3, `=CELL("address",..)` of it $A$3, `=OFFSET(..,0,2)` C3's
/// 300 and `=ROW(OFFSET(A1,0,0,COUNT(U)))` spills 1;2;3, while `=ROWS(OFFSET(A1,0,0,COUNT(U)))` is
/// 1; fx-fn-ff0-2, fx-fn-29j-1: `=COLUMN(OFFSET(A1:A1,0,COUNT(U)))` is 4,
/// `=COLUMN(OFFSET(A1:B1,0,COUNT(U)))` spills 4|5, `=COLUMN(OFFSET(A1,0,0,1,COUNT(U)))` 1|2|3 and
/// `=COLUMN(INDIRECT("R1C"&COUNT(U),FALSE))` 3, while `=COLUMN(OFFSET(A1,0,COUNT(U)))`, from a
/// cell, is the one value's 2.
///
/// A place that reads a reference as well as a value reads that reference over the whole too, as it
/// reads the one value's reference over the one value: Excel works the call out over the whole on
/// the reference INDIRECT, OFFSET or INDEX gave there, not on its cells. So what INDEX gives over the
/// whole is a reference into it, and ISREF of the whole is TRUE (Excel 16.0.20625, cfr2 fx-fn-ff0-3,
/// A1:A5 holding 10..50: `=ROW(INDEX(INDIRECT("A1:A"&COUNT(U)),COUNT(U)))` is 3,
/// `=CELL("address",INDEX(INDIRECT("A1:C"&COUNT(U)),COUNT(U),2))` $B$3, and
/// `=ISREF(INDIRECT("A1:A"&COUNT(U)))&CELL("row",A1)`, which shows the whole's answer, TRUE1).
fn whole_read_where(target: Target, index: usize, array: &CalcArray) -> Option<CalcValue> {
    let reads_reference = takes_only_a_reference(target, index)
        || target.0.parameter_class(index) == Some(ParameterClass::ValueOrReference);
    (reads_reference && !runs_once_per_reference(target, index)).then(|| whole_reference(array)).flatten()
}

/// Whether `index` of `target` is a place that runs once per reference (COUNTIF's range,
/// SUBTOTAL's, [`calc_func::LegacyPlace::lifts_references`]).
fn runs_once_per_reference(target: Target, index: usize) -> bool {
    target.0.legacy_place(index).is_some_and(calc_func::LegacyPlace::lifts_references)
}

/// What a place that runs once per reference and takes only a reference, `index` of `target`,
/// reads over the whole of `array`, the cells of a reference held as an area that INDIRECT, OFFSET
/// or INDEX gave over the whole ([`whole_reference`]), where the one value is a reference: the
/// whole's area. Given references on both faces the call is not refused, so it is worked out over
/// the one value's area and over the whole's as SUM is over the one value and the whole's cells
/// ([`Run::over_both_faces`]), and it shows the one value's answer. Excel 16.0.20625, cfr2
/// fx-fn-178-1, U standing for 3;1;4, A1:A6 holding 10..60: `=SUBTOTAL(9,INDIRECT("A1:A"&COUNT(U)))`
/// is 10, `=COUNTIF(INDIRECT("A1:A"&COUNT(U)),">0")` 1 and `=SUM(INDIRECT("A1:A"&COUNT(U)))` 10,
/// over A1:A1.
fn per_reference_whole(target: Target, index: usize, array: &CalcArray) -> Option<CalcValue> {
    let seen_is_reference = array.seen_as_one_value().is_some_and(|seen| seen.as_reference().is_some());
    (seen_is_reference && takes_only_a_reference(target, index) && runs_once_per_reference(target, index))
        .then(|| whole_reference(array))
        .flatten()
}

/// The faces argument `index` of `target` is given for `array`, the cells of a reference held as an
/// area that INDIRECT, OFFSET, INDEX or TRIMRANGE gave over the whole ([`whole_reference`]), where
/// the call runs once per element and reads the argument itself ([`reads_itself`]: N's, T's, a
/// ToolPak function's): the one value's reference and the whole's, as it is given such a reference
/// held as a cell ([`Run::both_faces`]), so that it reads the reference, not the array of its cells,
/// and shows the one value's answer. A value place reads each reference as it reads any reference
/// given it ([`Run::admit_arguments`]). A place that takes only a reference (ROW's, CELL's) reads
/// where the whole's cells are instead ([`whole_read_where`]), and any other value place (ABS's, an
/// operator's) the whole's cells. Excel 16.0.20625, cfr2 fx-fn-u6l-6, U standing for 3;1;4, A1:A6
/// holding 10..60: `=N(OFFSET(A1:A1,COUNT(U),0))` is A2's 20, while `=OFFSET(A1:A1,COUNT(U),0)`,
/// `=ABS(..)` of it and `..+0` are A4's 40, and `=ROW(..)` of it 4; cfr2 fx-fn-pxt-3, A1:A5
/// holding 10..50: `=QUOTIENT(INDIRECT("A"&COUNT(U)),1)`, its `+0`, `=SUM(..)` of it and
/// `=QUOTIENT(INDIRECT("A1:A"&COUNT(U)),1)` are A1's 10 and `=ROWS(..)` of it 1, while
/// `=ABS(INDIRECT("A"&COUNT(U)))` is A3's 30; cfr2 B15-arrays, A3 holding TRUE and A8 80:
/// `=QUOTIENT(TRIMRANGE(OFFSET(A1,SUM(U)-1,0)),1)` is QUOTIENT of A3, #VALUE!.
///
/// Only a reference operand hands such a reference on ([`CalcArray::is_one_value_handed_on`]:
/// INDIRECT, OFFSET, INDEX, TRIMRANGE, and IF or CHOOSE passing one on). A call that is a value
/// which may hold a reference (TAKE, DROP, XLOOKUP, [`calc_func::ResultForm::MayBeReference`])
/// gives an array through a reference, worked out over both faces with the whole's cells shown
/// ([`works_out_both`]), as TRANSPOSE shows such a call's first element but spills a reference
/// operand's array. Excel 16.0.20625, cfr2 B15-arrays, A3 holding TRUE and A8 80:
/// `=QUOTIENT(TAKE(OFFSET(A1,SUM(U)-1,0),1),1)` and `=QUOTIENT(DROP(OFFSET(A1,SUM(U)-1,0),0),1)`
/// are A8's 80.
fn read_as_reference(target: Target, form: FormulaForm, index: usize, array: &CalcArray) -> Option<(CalcValue, CalcValue)> {
    if !reads_itself(target, index) || takes_only_a_reference(target, index) || !array.is_one_value_handed_on() {
        return None;
    }
    let whole = whole_reference(array)?;
    if !runs_per_element(target, form, index, &CalcValue::array(array.clone().ordinary())) {
        return None;
    }
    let seen = array.seen_as_one_value()?.clone().without_whole();
    seen.as_reference().is_some().then_some((seen, whole.without_whole()))
}

/// The reference `array` holds the cells of: what INDIRECT, OFFSET or INDEX gave over the whole of
/// an array given on as one value, which the one value carries ([`Run::both_faces`]); `None` for an
/// array worked out element by element or one that holds no reference's cells.
fn whole_reference(array: &CalcArray) -> Option<CalcValue> {
    let whole = array.seen_as_one_value()?.whole_face()?;
    (whole.as_reference().is_some() && !array.is_one_value_worked_out()).then(|| whole.clone())
}

/// Whether argument `index` of `target` runs the call once per element of `whole`: an operator's, a
/// parameter the call is lifted at, one of a function that runs once per reference, and a place that
/// takes only a reference (which runs once per element of a computed array).
fn runs_per_element(target: Target, form: FormulaForm, index: usize, whole: &CalcValue) -> bool {
    let traits = target.0.traits();
    target.0.notation() != calc_func::Notation::Call
        || takes_only_a_reference(target, index)
        || is_lifted(target, form, index, whole)
        || traits.lift_dynamic_references && index >= usize::from(traits.lift_references_from)
}

/// Whether `value`, an array given on as one value at argument `index` of `target`, is worked out
/// over both its faces, its whole, which spills, and its one value, which a function reading the
/// result sees ([`Run::over_whole_and_one_value`]): at a place that takes only a reference, and, for
/// an array given on through a reference ([`CalcArray::given_on_by`]), where the call runs once per
/// element and reads the argument itself (N, T, ISEVEN, MATCH's match_type, a ToolPak function), or
/// where any call runs once per element of what such a place worked out. Excel 16.0.20625, sweep280
/// whole r14 vf1, vf2, vf3, t standing for 2;7;4 or 6;1;3;8: `=ROWS(N(IF(TRUE,t)))`,
/// `=LET(t,..,ROWS(QUOTIENT(t,1)))`, `=ROWS(ISODD(TAKE(t,3)))` and `=ROWS(N(IF(TRUE,t))*2)` are 1
/// while `=SUM(N(IF(TRUE,t))*2)` is 26 and `=LET(t,..,QUOTIENT(t,1))` spills; `=ROWS(N(SORT(t)))`
/// and `=ROWS(QUOTIENT(TRANSPOSE(..),1))` are 3; `=LET(t,..,ROWS(ABS(t)))` is 4.
fn works_out_both(target: Target, form: FormulaForm, index: usize, value: &CalcValue) -> bool {
    let Some(array) = value.as_array().filter(|array| array.is_one_value() && value.callable_value().is_none()) else {
        return false;
    };
    if chooses(target)
        || target.0.argument_demand() == ArgumentDemand::FallbackOnError
        || calc_catalogue::arguments::reads_one_value_whole(target.0.spelling())
    {
        return false;
    }
    if takes_only_a_reference(target, index) {
        return per_reference_whole(target, index, array).is_none();
    }
    if read_as_reference(target, form, index, array).is_some() {
        return false;
    }
    let whole = CalcValue::array(array.clone().ordinary());
    array.is_one_value_through_reference()
        && runs_per_element(target, form, index, &whole)
        && (reads_itself(target, index) || array.is_one_value_worked_out())
}

/// Whether argument `index` of `target` reads the argument itself rather than only its value: a
/// place that takes a reference as well as a value (N's, T's, MATCH's match_type), and every value
/// place of an Analysis ToolPak function ([`calc_catalogue::arguments::toolpak`]).
fn reads_itself(target: Target, index: usize) -> bool {
    target.0.parameter_class(index) != Some(ParameterClass::Value)
        || calc_catalogue::arguments::toolpak(target.0.spelling())
}

/// `value` as `target` gives it on: an array given on as one value, unchanged or worked out by an
/// array function, marked by the call's result form ([`CalcArray::given_on_by`]): through a reference
/// when the call may give one (TAKE, DROP, XLOOKUP, INDEX, SWITCH, IFS), handed on when Excel reads
/// the call as a reference operand (INDEX). What a call worked out per element keeps its own marks.
fn given_on(target: Target, value: CalcValue) -> CalcValue {
    match value.as_array() {
        Some(array) if array.is_one_value() && !array.is_one_value_worked_out() && value.callable_value().is_none() => {
            let form = target.0.result_form();
            CalcValue::array(array.clone().given_on_by(form.may_be_reference_or_callable(), form.is_reference_operand()))
        }
        _ => value,
    }
}

/// Whether `target` is INDEX picking a whole row or column of its array: given a row number only, or
/// a 0 for the row or the column number. Such an INDEX is worked out over the whole array and over
/// the one value as a function that returns an array is ([`Run::over_whole_and_one_value`]):
/// Excel 16.0.20625, sweep280 whole r11 ix1, with t the one-value column 6;2;9;4:
/// `=INDEX(t,4)` is 4, `=INDEX(t,0,1)` and `=INDEX(t,0)` spill 6;2;9;4, `=INDEX(t,2,0)` is 2 and
/// `=INDEX(HSTACK(t,1),3)` spills 9 | #N/A, while `=SUM(INDEX(t,2))` and `=ROWS(INDEX(t,3))` are
/// #REF! (the one value read at 2 and 3) and `=INDEX(t,2,1)`, one element, #REF!.
fn index_picks_row_or_column(target: Target, arguments: &[CalcValue]) -> bool {
    let zero = |index: usize| arguments.get(index).and_then(CalcValue::as_number) == Some(0.0);
    let column_left_out = arguments.get(2).is_none_or(|value| matches!(value.core_ref(), CoreRef::Missing));
    target.0.spelling() == "INDEX" && (column_left_out || zero(1) || zero(2))
}

/// Whether `value` is an array an operator or a lifted call worked out element by element
/// ([`CalcArray::computed_for_group_index`]). Beside such an argument, or in a call that runs once
/// per element of another argument, an array given on as one value is read whole; beside an array
/// constant, a range, a LET name holding a constant, an array a function such as VSTACK, SEQUENCE
/// or TRANSPOSE built from constants, or another one-value array, it is read as its one value
/// (Excel 16.0.20625, sweep280 whole r10 vs6, vs7: with t the one-value column 3;9;5,
/// `=SUMPRODUCT(t,{1;1;1}*1)` is 17 and `=SUMPRODUCT(t,{1;1;1})` #VALUE!,
/// `=ROWS(FILTER(t,{1;0;1}+0))` 2 and `=ROWS(FILTER(t,VSTACK(TRUE,FALSE,TRUE)))` #VALUE!,
/// `=SUM(CHOOSEROWS(t,{2;3}*1))` 14 and `=SUM(CHOOSEROWS(t,{2;3}))` #VALUE!,
/// `=SUM(XLOOKUP(5,t,t*2))` 10, `=SUM(INDEX(t,{2;3}))` 14 and `=SUM(XLOOKUP({5;9},t,{7;8;6}))` 14).
fn worked_out(value: &CalcValue) -> bool {
    value.callable_value().is_none()
        && value.as_array().is_some_and(CalcArray::is_computed_for_group_index)
}

/// The element a call lifted over an array is given for an element that is itself an array
/// (a GROUPBY result's cell, dc-h9u): in a dynamic-array formula an operator gives #VALUE! there
/// (Excel 16.0.20527: `=GROUPBY(k,v,LAMBDA(x,{7,8}),0,0)*2` is #VALUE! in each such cell); a
/// function, and an operator in a legacy formula, take the held array's first element
/// (`=ISNUMBER(GROUPBY(...))` is TRUE there, legacy `=INDEX(GROUPBY(k,v,LAMBDA(x,x))*2,1,2)` is 2);
/// `None` for any other element, which is given as it is.
fn held_array_element(
    target: Target,
    form: FormulaForm,
    value: &CalcValue,
) -> Option<Result<CalcValue, CalcValue>> {
    let CoreRef::Array(held) = value.core_ref() else {
        return None;
    };
    if value.callable_value().is_some() {
        return None;
    }
    Some(match (target.0.notation(), form) {
        (calc_func::Notation::Call, _) | (_, FormulaForm::Legacy) => Ok(first_element(held)),
        _ => Err(CalcValue::error(WorksheetErrorCode::Value)),
    })
}

/// The array `value` is, when it is a plain array (not a LAMBDA value).
/// A call's array `value` with the mark of an array worked out element by element
/// ([`CalcArray::computed_for_group_index`]) when one of its `arguments` has it: an array
/// function, TRANSPOSE, FILTER (its array or its include), IF and CHOOSE over an array pass it on
/// (Excel 16.0.20625, sweep280 money r9 GB2, GB3: INDEX of a group's cell spills
/// LAMBDA(x,SORT({8,7}*1,,,TRUE)), VSTACK({7,8}*1), TAKE({7,8}*1,1), FILTER({7,8},{1,1}*1),
/// FILTER(x,x<0,{7,8}) and IF(x>0,{7,8}), and shows the first element of SORT({8,7},,,TRUE),
/// VSTACK(7,8), FILTER({7,8},{1,1}), IF({1,0},7,8) and CHOOSE({1,2},7,8)).
/// Whether `target` only chooses among its arguments, which IF and CHOOSE do by their condition or
/// index and IFS and SWITCH by their pairs: lifted, it gives the arrays it chose with their mark
/// ([`passed_on`]; Excel 16.0.20625, sweep280 money r9 GB3, GB4: INDEX of a group's cell shows the
/// first element of LAMBDA(x,IF({1,0},7,8)), CHOOSE({1,2},7,8), SWITCH({1,2},1,7,2,8) and
/// IFS({TRUE,TRUE},{7,8}), and spills IF(x>0,{7,8})).
fn chooses(target: Target) -> bool {
    target.0.argument_demand() == ArgumentDemand::BranchOnCondition
        || target.0.traits().paired_result != calc_func::PairedResult::None
}

/// `value` as `target` gives it: the array of a function that is not one that only [`chooses`],
/// marked as worked out element by element. IFERROR and IFNA give their own array, also when it is
/// the fallback given whole (Excel 16.0.20625, sweep280 money r9 GB4: INDEX of a group's cell
/// spills LAMBDA(x,IFNA({7,8},0)), IFERROR(B1:C1,0), IFNA(NA(),{7,8}) and IFERROR(1/0,{7,8})).
fn own_array(target: Target, value: CalcValue) -> CalcValue {
    if chooses(target) { value } else { new_array(value) }
}

/// Whether `value` is an array given on as one value that a chooser works out over both faces:
/// not what IFERROR or IFNA worked out, which IF, CHOOSE and a LET name hand on whole ([`handed_on`]).
fn chosen_one_value(value: &CalcValue) -> bool {
    value.callable_value().is_none()
        && value.as_array().is_some_and(|array| array.is_one_value() && !array.is_one_value_worked_out())
}

/// `arguments` with each array given on as one value ([`chosen_one_value`]) as its one value
/// (`seen`) or as its whole array.
fn one_value_faces(arguments: &[CalcValue], seen: bool) -> Vec<CalcValue> {
    arguments
        .iter()
        .map(|value| match value.as_array() {
            Some(array) if chosen_one_value(value) && seen => {
                one_value(array)
            }
            Some(array) if chosen_one_value(value) => CalcValue::array(array.clone().ordinary()),
            _ => value.clone(),
        })
        .collect()
}

/// `seen`, a call's answer over the one values, carrying `whole`, its answer over the whole arrays
/// ([`CalcValue::with_whole`]): an array the call gave over the whole is given on as one value of
/// which a function reads `seen` ([`shown_with_seen`]), as a function that returns an array gives it.
fn with_whole_face(seen: CalcValue, whole: CalcValue, order: &OneValueOrder) -> CalcValue {
    let seen = seen.without_whole();
    let whole = match whole.whole_face() {
        Some(face) => face.clone(),
        None => whole,
    };
    match (seen.as_array(), whole.as_array()) {
        (_, Some(_)) if whole.callable_value().is_none() => shown_with_seen(whole, seen, order),
        (None, None) => seen.with_whole(whole),
        _ => seen,
    }
}

/// `shown`, a call's answer over the whole arrays, given on as one value of which a function reads
/// `seen`, its answer over the one values.
fn shown_with_seen(shown: CalcValue, seen: CalcValue, order: &OneValueOrder) -> CalcValue {
    match shown.as_array() {
        Some(array) if shown.callable_value().is_none() => {
            CalcValue::array(array.clone().ordinary().given_as_one_value_seen_as(seen, order.next()))
        }
        _ => shown,
    }
}

/// What a LAMBDA's call gives: a value worked out over one value standing for a whole array as a
/// function that returns an array gives it, shown as its answer over the whole and read as its
/// one value's ([`CalcValue::with_whole`]; Excel 16.0.20625, sweep280 whole r15 sw1, sw2, U
/// standing for 3;1;4: `=LAMBDA(y,y+1)(SUM(U))` 9, `=LET(f,LAMBDA(y,y*2),f(SUM(U)))` 16,
/// `=MAP({1},LAMBDA(v,SUM(U)))` and `=SCAN(0,{1},LAMBDA(a,v,SUM(U)))` 8, while `=LET(x,SUM(U),x)`
/// is 3).
fn lambda_given(value: CalcValue, order: &OneValueOrder) -> CalcValue {
    match value.whole_face() {
        Some(whole) => {
            let whole = whole.clone();
            CalcValue::array(CalcArray::from_scalar(whole).given_as_one_value_seen_as(value.without_whole(), order.next()))
        }
        None => value,
    }
}

/// Of `values`, the array given on as one value made first ([`CalcArray::made_as`]).
fn earliest_one_value(values: &[CalcValue]) -> Option<&CalcArray> {
    values
        .iter()
        .filter(|value| value.callable_value().is_none())
        .filter_map(CalcValue::as_array)
        .filter(|array| array.is_one_value())
        .min_by_key(|array| array.made())
}

/// `value`, a call's answer worked out over `source`, an array given on as one value, as the
/// same one value given on: made when `source` was ([`CalcArray::made_as`]).
fn made_as(value: CalcValue, source: Option<&CalcArray>) -> CalcValue {
    match (value.as_array(), source) {
        (Some(array), Some(source)) if value.callable_value().is_none() && array.is_one_value() => {
            CalcValue::array(array.clone().made_as(source))
        }
        _ => value,
    }
}

/// Whether `value` is an array given on as one value ([`CalcArray::is_one_value`]).
fn given_on_as_one_value(value: &CalcValue) -> bool {
    value.callable_value().is_none() && value.as_array().is_some_and(CalcArray::is_one_value)
}

/// `value` as IF, CHOOSE or a LET name hands it on: what IFERROR or IFNA worked out over an array
/// given on as one value ([`CalcArray::worked_out_as_one_value`]) as the whole array (Excel
/// 16.0.20625, sweep280 whole r10 ie4, X = IFERROR(TAKE(t,-2),0) with t standing for 7;1;9:
/// `=ROWS(X)` 1 but `=ROWS(IF(TRUE,X))`, `=ROWS(CHOOSE(1,X))` and `=LET(z,X,ROWS(z))` 2), anything
/// else as it is.
///
/// A box is handed on as the reference to its cells it stands for, and so is an array worked out
/// over one with no one value, boxed; a value box is one value, its first element (Excel
/// 16.0.20625, sweep280 whole r14 fg1, fg2, op1, op2, with B the box {9;4}, {7;2} or {6;5}:
/// `=IF(TRUE,N(B))` 9, `=COUNTA(IF(TRUE,N(B))+0)` 1, `=N(IF(TRUE,N(B)))` #VALUE!,
/// `=SUM(LET(r,N(B),r))` 9 and `=TYPE(LET(r,N(B),r))` 1, while `=ROWS(IF(TRUE,B+0))` and
/// `=LET(v,B+0,ROWS(v))` are 1).
///
/// A reference written in the formula is handed on as an ordinary one, while a written whole
/// number keeps its mark ([`CalcValue::written_reference`]; sweep280 whole r16 rf3:
/// `=XLOOKUP(COUNT(U),LET(r,B1:B6,r),A1:A6)` is what it gives over U's whole array).
fn handed_on(value: CalcValue) -> CalcValue {
    if value.as_reference().is_some() {
        return value.worked_out();
    }
    match value.as_array() {
        // What IFERROR or IFNA gave back is worked out where IF, CHOOSE or a LET name take it
        // ([`given_back`]).
        Some(array) if array.is_given_back() && value.callable_value().is_none() => {
            CalcValue::array(array.clone().taken_where(false))
        }
        Some(array) if array.is_one_value_worked_out() && value.callable_value().is_none() => {
            CalcValue::array(array.clone().ordinary())
        }
        Some(array) if array.is_one_value() && value.callable_value().is_none() => {
            CalcValue::array(array.clone().given_on_by(true, true))
        }
        Some(array) if array.is_over_box() && value.callable_value().is_none() => {
            CalcValue::array(array.clone().boxed())
        }
        Some(array) if array.is_value_boxed() && value.callable_value().is_none() => first_element(array),
        _ => value,
    }
}

/// `value` as SWITCH or IFS give it on when they chose it: a box, or an array worked out over one
/// with no one value, as the array it holds; a value box as one value standing for its array
/// ([`CalcArray::given_as_one_value`]). Excel 16.0.20625, sweep280 whole r14 fg1, fg2, op2, with B
/// the box {7;2} or {6;5}: `=SWITCH(1,1,B)` and `=IFS(TRUE,B)` spill 7;2 and `=COUNTA(..+0)` of
/// them is 2, `=SWITCH(1,1,N(B))` and `=IFS(TRUE,N(B))` spill, while `=SWITCH(1,1,B+0)` spills 6;5
/// and `=COUNTA(..)` of it is 1.
fn switched_on(value: CalcValue, order: &OneValueOrder) -> CalcValue {
    match value.as_array() {
        Some(array) if array.is_value_boxed() && value.callable_value().is_none() => {
            CalcValue::array(array.clone().ordinary().given_as_one_value(order.next()))
        }
        Some(array) if (array.is_boxed() || array.is_over_box()) && value.callable_value().is_none() => {
            CalcValue::array(array.clone().ordinary())
        }
        _ => value,
    }
}

/// `value` as a LAMBDA's parameter holds it: a box, a value box or an array worked out over a box
/// as the array it holds (Excel 16.0.20625, sweep280 whole r13 bx1, r14 nm1, op2, with B the box
/// {4;3}, {8;5} or {6;5}: `=LAMBDA(v,N(v))(B)` spills 4;3, `=LAMBDA(x,x)(N(B))` spills 8;5,
/// `=LAMBDA(x,COUNTA(x))(B+0)` and `=LAMBDA(x,COUNTA(x))(N(B))` are 2).
///
/// A reference written in the formula is held as an ordinary one, as a LET name holds it
/// ([`handed_on`]; Excel 16.0.20625, cfr2 fx-fn-b9u-2, A1:A6 and B1:B6 constants:
/// `=ROWS(-FORMULATEXT(LAMBDA(r,XLOOKUP(2,r,A1:A2))(B1:B2)))` is #N/A, XLOOKUP's match an area of
/// one cell, as over `LET(r,B1:B2,r)`).
fn bound_whole(value: CalcValue) -> CalcValue {
    if value.as_reference().is_some() {
        return value.worked_out();
    }
    match value.as_array() {
        // What IFERROR or IFNA gave back is worked out at a parameter ([`given_back`]; Excel
        // 16.0.20625, sweep280 whole r16 fc2: `=ROWS(FILTER(t,LAMBDA(z,z)(IFERROR({1;0;1},0))))` 2).
        Some(array) if array.is_given_back() && value.callable_value().is_none() => {
            CalcValue::array(array.clone().taken_where(false))
        }
        Some(array) if (array.is_boxed() || array.is_over_box()) && value.callable_value().is_none() => {
            CalcValue::array(array.clone().ordinary())
        }
        _ => value,
    }
}

/// A value box ([`CalcArray::value_boxed`]) at argument `index` of `target`: at an aggregate place
/// of a call that runs once, not per element, and returns no array, its first element; elsewhere
/// as it is (Excel 16.0.20625, sweep280 whole r14 op1, op2, with B the box {8;3} or {6;5}:
/// `=SUM(B+0)` 8, `=COUNTA(B+0)` 1, `=MAX(B+0)` 6, `=CONCAT(B+0)` 6 and `=MATCH(5,B+0,0)` #N/A,
/// while `=SUMPRODUCT(B+0)`, `=SUM(TAKE(B+0,2))` and `=SUM(VSTACK(B+0))` are 11 and
/// `=XMATCH(5,B+0)` 2).
fn value_box_admitted(target: Target, form: FormulaForm, index: usize, value: CalcValue) -> CalcValue {
    let Some(array) = value.as_array().filter(|array| array.is_value_boxed() && value.callable_value().is_none())
    else {
        return value;
    };
    let aggregates = target.0.legacy_place(index).is_some_and(calc_func::LegacyPlace::aggregates);
    let per_element = is_lifted(target, form, index, &value) || target.0.traits().lift_dynamic_references;
    if aggregates && !per_element && !calc_catalogue::arguments::returns_array(target.0.spelling()) {
        first_element(array)
    } else {
        value
    }
}

/// `value` as IFERROR or IFNA give it on when it is not an error they catch: a box, as the one
/// value it is, its first element (Excel 16.0.20625, sweep280 whole r14 nm1, op2:
/// `=ROWS(IFERROR(B,0))` 1, `=COUNTA(IFERROR(B+0,0))` 1); an array worked out over a box with no
/// one value comes back from their run over its elements as a value box ([`Run::lazy_finish`]).
fn fallback_handed_on(value: CalcValue) -> CalcValue {
    match value.as_array() {
        Some(array) if array.is_boxed() && value.callable_value().is_none() => one_value(array),
        _ => value,
    }
}

/// `value`, what IFERROR or IFNA worked out running once per element over arrays none of which was
/// worked out element by element or is a range: the array they were given back, marked so that
/// the place that takes it decides ([`CalcArray::given_back`]). A place that takes an array reads
/// it as the array they were given, any other as worked out element by element, where Excel runs
/// them once per element (Excel 16.0.20625, sweep280 whole r16 fc1, fc2, t a one-value column
/// standing for 5;3;9 or 6;2;7: `=ROWS(FILTER(t,IFERROR({1;0;1},0)))`, `..IFNA({1;0;1},0)..`,
/// `..VSTACK(IFERROR(..))..`, `..SORT(IFERROR(..))..`, `..INDEX(IFERROR(..),0,1)..`,
/// `..IFERROR(SEQUENCE(3),0)..`, `=SUMPRODUCT(t,IFNA({1;1;1},0))` and `=ROWS(SORTBY(t,IFERROR(
/// {3;1;2},0)))` #VALUE!, `=SUM(XLOOKUP(3,t,IFERROR({4;5;6},0)))` #N/A, `=ROWS(VSTACK(t,
/// IFERROR({1;2},0)))` 3; but `..IFERROR(A1:A3,0)..`, `..IFERROR({1;0;1}*1,0)..`, `..IF(TRUE,
/// IFERROR(..))..`, `..CHOOSE(1,..)..`, `..IFS(TRUE,..)..`, `..SWITCH(1,1,..)..`, `..LET(z,..,z)..`,
/// `..LAMBDA(z,z)(..)..` and `..IFERROR(IFERROR({1;0;1},0),0)..` 2, `=SUM(CHOOSEROWS(t,IFNA({1;3},
/// 0)))` 13 and `=SUM(XLOOKUP(2,t,{4;5;6},IFERROR({1;2},0)))` 5 (if_not_found an aggregate place).
/// In a group's LAMBDA, INDEX spills `IFERROR({7,8},0)`, `IF(TRUE,IFNA({7,8},0))`,
/// `LET(y,IFNA({7,8},0),y)` and `IFS(TRUE,IFNA({7,8},0))` and shows the first element of
/// `VSTACK(IFNA({7,8},0))`, `TAKE(IFERROR({7,8},0),1)` and `SORT(IFNA({8,7},0))`.
fn given_back(value: CalcValue) -> CalcValue {
    match value.as_array() {
        Some(array) if value.callable_value().is_none() => CalcValue::array(array.clone().given_back()),
        _ => value,
    }
}

/// `value` at argument `index` of `target`, an eager call: what IFERROR or IFNA gave back
/// ([`given_back`]) as the place takes it.
fn given_back_admitted(target: Target, index: usize, value: CalcValue) -> CalcValue {
    match value.as_array() {
        Some(array) if array.is_given_back() && value.callable_value().is_none() => {
            let takes_array = target.0.legacy_place(index).is_some_and(calc_func::LegacyPlace::takes_array);
            CalcValue::array(array.clone().taken_where(takes_array))
        }
        _ => value,
    }
}

/// `value`, an array (not a LAMBDA value) marked as worked out element by element.
fn new_array(value: CalcValue) -> CalcValue {
    match value.as_array() {
        Some(array) if value.callable_value().is_none() => {
            CalcValue::array(array.clone().computed_for_group_index())
        }
        _ => value,
    }
}

fn passed_on(arguments: &[CalcValue], value: CalcValue) -> CalcValue {
    // An argument still marked as IFERROR's or IFNA's array given back sits where no array is
    // taken (an eager call's places resolved it, [`given_back_admitted`]): it is worked out there.
    let marked = |value: &CalcValue| {
        value.callable_value().is_none()
            && value.as_array().is_some_and(|array| array.is_computed_for_group_index() || array.is_given_back())
    };
    match value.as_array() {
        Some(array) if value.callable_value().is_none() && arguments.iter().any(marked) => {
            CalcValue::array(array.clone().computed_for_group_index())
        }
        _ => value,
    }
}

fn lifted_array(value: &CalcValue) -> Option<&CalcArray> {
    if value.callable_value().is_some() {
        return None;
    }
    value.as_array()
}

/// One element's result of a lifted call, as the array of results holds it. Excel takes the
/// first cell of an array-valued kernel result (OxFunc-Evidence's recorded Formula2 calls:
/// w111typed-00286-textsplit-arg1-row-array and w090-successor-00187-munit-arg1). The lifted
/// arguments determine the output shape; each kernel result does not add another dimension.
fn lifted_element(value: CalcValue) -> CalcValue {
    match value.core_ref() {
        // dc-b1l: OFFSET or INDIRECT's reference results stay references for their consumer.
        CoreRef::Array(array) if value.callable_value().is_none() => first_element(array),
        // A left-out argument chosen for an element is 0 (Excel 16.0.20625, sweep280 omit4:
        // `=IF({TRUE,FALSE},,5)&"x"` is 0x|5x, where `=IF(TRUE,,5)&"x"` is x).
        CoreRef::Missing => CalcValue::number(0.0),
        _ => value,
    }
}

/// Reference text bound for one eager call, INDIRECT's, in the evaluated formula's workbook
/// context, with every area it resolved kept for the observer. A lazy call is given none: no lazy
/// entry resolves reference text, and its arguments' own calls are given their own.
struct TextBinding<'c, 'r> {
    catalog: &'c dyn ReferenceCatalog,
    reader: &'c SharedReader<'r>,
    anchor: FormulaAnchor,
    resolved: Vec<GridArea>,
}

impl ReferenceText for TextBinding<'_, '_> {
    fn resolve(&mut self, text: &[u16], a1: bool) -> TextReference {
        let notation = if a1 {
            ReferenceNotation::A1
        } else {
            ReferenceNotation::R1C1
        };
        let bound = bind_text_with_spill(text, notation, self.anchor, self.catalog, |at| {
            self.reader.text_spill(at)
        });
        if let TextReference::Area(area) = bound {
            self.resolved.push(area);
        }
        // dc-ylr: text naming another workbook names a closed one, whose cells INDIRECT does not
        // read: Excel 16.0.20527 gives INDIRECT("'C:\dir\[src.xlsx]Sheet1'!A1") #REF! with that
        // workbook closed (2026-10-30).
        if bound == TextReference::NotModelled && names_another_workbook(text) {
            return TextReference::Invalid;
        }
        bound
    }
}

/// Whether reference text (UTF-16 code units) names another workbook: a qualifier holding `[`,
/// quoted (`'[Book2]Sheet1'!A1`) or not (`[Book2]Sheet1!A1`, `[1]!Name`).
fn names_another_workbook(text: &[u16]) -> bool {
    let text = String::from_utf16_lossy(text);
    let text = text.trim_start();
    let qualifier = match text.strip_prefix('\'') {
        Some(quoted) => quoted.split('\'').next().unwrap_or_default(),
        None => text.split('!').next().unwrap_or_default(),
    };
    text.contains('!') && qualifier.contains('[')
}

/// What calling a value gives which is no function: a number or a text is #VALUE!, a reference, a
/// logical or an omitted argument #REF!, an error itself, and an array is called element by element,
/// where a function it holds is #REF! too and a logical #VALUE! (Excel 16.0.20625, sweep280 callit, 2026-12-17:
/// `=LET(f,5,f(3))` is #VALUE!, `=LET(f,TRUE,f(3))`, `=A1(3)` and `=LET(f,,f(3))` #REF!,
/// `=LET(f,{1,2},f(3))` spills two #VALUE!, `=LET(f,VSTACK(SUM,MAX),f(3))` two #REF! and
/// `=INDEX(VSTACK(SUM,MAX),2)(3,4)` is #REF!).
fn call_of_no_function(callee: &CalcValue) -> CalcValue {
    match callee.core_ref() {
        _ if callee.callable_value().is_some() => CalcValue::error(WorksheetErrorCode::Ref),
        CoreRef::Error(_) => callee.clone(),
        CoreRef::Reference(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing => {
            CalcValue::error(WorksheetErrorCode::Ref)
        }
        CoreRef::Array(array) => CalcArray::new(
            array.shape(),
            array
                .iter_row_major()
                .map(|element| match element.core_ref() {
                    CoreRef::Logical(_) => CalcValue::error(WorksheetErrorCode::Value),
                    _ => call_of_no_function(element),
                })
                .collect(),
        )
        .map_or_else(|| CalcValue::error(WorksheetErrorCode::Value), CalcValue::array),
        _ => CalcValue::error(WorksheetErrorCode::Value),
    }
}

/// The caller of LAMBDA values for one eager call's kernel ([`calc_func::CallableInvoker`]): each
/// call runs the LAMBDA's body in this evaluation, as a call written in the formula does. The
/// first fault stops every further call; the kernel's call is then discarded and the fault
/// reported.
struct Callables<'b, 'a, 'r> {
    run: &'b mut Run<'a, 'r>,
    fault: Option<EvalFault>,
    pending: &'b mut Option<Box<PendingBlock>>,
    remaining: usize,
    /// The function whose kernel calls back.
    caller: &'static str,
    /// How many LAMBDA runs it has started.
    iterations: &'b mut usize,
    /// The plan of each criterion's formula the D function has asked for.
    criteria: Vec<(CellKey, Arc<CompiledPlan>)>,
}

impl Callables<'_, '_, '_> {
    /// One slice of a helper's call; `value_result` reads a reference result as its values.
    fn slice(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
        value_result: bool,
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        if self.fault.is_some() {
            return Err(CallAbandoned);
        }
        let result = (|| {
            if self.pending.is_none() {
                if self.remaining == 0 {
                    return Ok(None);
                }
                match self.run.prepare_closure(callable, arguments.to_vec())? {
                    ClosureCall::Value(value) => return Ok(Some(value)),
                    ClosureCall::Block(mut call) => {
                        call.lambda = Some(LambdaMark {
                            caller: Some(self.caller),
                            iteration: *self.iterations,
                        });
                        *self.iterations += 1;
                        *self.pending = Some(call);
                    }
                }
            }
            if !self
                .run
                .child_slice(self.pending, &mut self.remaining, value_result)?
            {
                return Ok(None);
            }
            let value = self.run.stack.pop().expect("helper child result");
            Ok(Some(value))
        })();
        result.map_err(|fault| {
            self.fault = Some(fault);
            CallAbandoned
        })
    }
}

impl CallableInvoker for Callables<'_, '_, '_> {
    fn criterion(
        &mut self,
        cell: CellKey,
        records: GridArea,
        record: u32,
        label: &calc_func::LabelColumn<'_>,
        status: &calc_func::FloatStatus,
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        if self.fault.is_some() {
            return Err(CallAbandoned);
        }
        let plan = match self.criteria.iter().find(|(held, _)| *held == cell) {
            Some((_, plan)) => Arc::clone(plan),
            None => {
                let Some(formula) = self.run.catalog.and_then(|catalog| catalog.cell_formula(cell))
                else {
                    return Ok(None);
                };
                let down = records.first().row() as i32 - cell.row() as i32;
                let labels = |name: &[u16]| {
                    Ok(label(name)?.map(|column| ReferenceOperand {
                        sheet: SheetTarget::Sheet(records.sheet()),
                        shape: ReferenceShape::Cell(CellRef {
                            row: AxisRef::Relative(down),
                            column: AxisRef::Absolute(records.first().column() + column as u32),
                        }),
                    }))
                };
                match super::compile::compile_criterion(&formula, self.run.functions, &labels) {
                    Ok(plan) => {
                        self.criteria.push((cell, Arc::clone(&plan)));
                        plan
                    }
                    Err(_) => {
                        self.fault = Some(not_modelled_by(
                            "a D function's criterion that does not compile",
                            "dc-bto1m",
                        ));
                        return Err(CallAbandoned);
                    }
                }
            }
        };
        self.run.criterion(&plan, cell, records, record, status).map(Some).map_err(|fault| {
            self.fault = Some(fault);
            CallAbandoned
        })
    }

    fn call_slice(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        self.slice(callable, arguments, true)
    }

    fn call_slice_keeping_reference(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        self.slice(callable, arguments, false)
    }

    fn took_element_value(&mut self) -> bool {
        self.run.element_read.replace(false)
    }
    fn call(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, CallAbandoned> {
        if self.fault.is_some() {
            return Err(CallAbandoned);
        }
        let value = self
            .run
            .call_closure(callable, arguments.to_vec())
            .and_then(|value| match value.core_ref() {
                // A LAMBDA's value that is a reference reaches the helper as its value: one
                // cell's value, or the array of a larger range's values.
                CoreRef::Reference(reference) => match reference.areas() {
                    [area] if area.cell_count() == 1 => self.run.reader.value_of(reference),
                    _ => self.run.reader.values_of(reference),
                },
                _ => Ok(value),
            });
        match value {
            Ok(value) => Ok(value),
            Err(fault) => {
                self.fault = Some(fault);
                Err(CallAbandoned)
            }
        }
    }
}

/// The evaluated arguments of an eager call.
struct Evaluated<'v>(&'v [CalcValue]);

impl PreparedArguments for Evaluated<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn argument(&mut self, index: usize) -> CalcValue {
        self.0[index].clone()
    }
}

/// `value`, not read from a cell, with each text over 255 UTF-16 code units in it as #VALUE!
/// ([`calc_catalogue::arguments::bounds_computed_text`]); a reference is left as it is.
fn bounded_text(value: CalcValue) -> CalcValue {
    let long = |value: &CalcValue| matches!(value.core_ref(), CoreRef::Text(text) if text.len_utf16_code_units() > 255);
    match value.core_ref() {
        _ if value.callable_value().is_some() => value,
        CoreRef::Array(array) if array.iter_row_major().any(long) => {
            let cells = array.iter_row_major().map(|cell| {
                if long(cell) { CalcValue::error(WorksheetErrorCode::Value) } else { cell.clone() }
            });
            CalcValue::array(CalcArray::new(array.shape(), cells.collect()).expect("the same shape"))
        }
        _ if long(&value) => CalcValue::error(WorksheetErrorCode::Value),
        _ => value,
    }
}

/// A lazy kernel can select a missing argument without entering its block. The
/// enclosing cursor then runs that block and retains its result across every wait.
struct PendingArguments<'a> {
    values: &'a [Option<CalcValue>],
    wanted: Option<usize>,
}
impl PreparedArguments for PendingArguments<'_> {
    fn count(&self) -> usize {
        self.values.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        match &self.values[index] {
            Some(value) => value.clone(),
            None => {
                self.wanted.get_or_insert(index);
                CalcValue::error(ABANDONED)
            }
        }
    }
    // The first argument is worked out before the kernel's first entry; any other one only when
    // an entry asks for it.
    fn selected_before(&self, index: usize) -> bool {
        index > 0 && self.values[index].is_some()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::{
        EvalScratch, EvaluationObserver, EvaluationReport, ExecutedCall, PlanCache, compile,
        instantiate,
    };
    use crate::parse_formula;
    use crate::reference::{
        CellRun, FormulaAnchor, ReferenceCatalog, ReferenceNotation, ReferenceReader,
    };
    use calc_func::value::{ExcelText, IdAllocator, SheetId};
    use std::ops::ControlFlow;

    /// An order statistic reads its selector before the values its array holds (calc-func's
    /// `percentile`): with B2:D2 1 and E2 the formula's cell, `=PERCENTILE.INC(B2:E2*1,NA())` is
    /// the selector's #N/A without reading E2, where `=SUM(B2:E2*1,NA())` reads E2 first.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_order_statistic_reads_its_selector_before_its_array() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let e2 = CellKey::new(ids.issue().unwrap(), 2, 5).unwrap();
        let one = CalcValue::number(1.0);
        let array = CalcArray::from_rows(vec![vec![
            one.clone(),
            one.clone(),
            one,
            CalcValue::unread(e2),
        ]])
        .unwrap();
        let na = CalcValue::error(WorksheetErrorCode::NA);
        let arguments = [CalcValue::array(array), na.clone()];
        let Ok(Some(UnreadPlan::Run { arguments: given, .. })) = first_error_plan(&arguments, true)
        else {
            panic!("the selector's error is the result");
        };
        let held = given[0].as_array().unwrap();
        assert_eq!(held.get(0, 3), Some(&na));
        assert_eq!(given[1], na);
        assert!(matches!(
            first_error_plan(&arguments, false),
            Err(EvalFault::MissingInput { cell }) if cell == e2
        ));
    }

    struct NoSheets;

    impl ReferenceCatalog for NoSheets {
        fn defined_name(
            &self,
            _: &str,
            _: crate::reference::NameScope,
        ) -> crate::reference::NameDefinition {
            crate::reference::NameDefinition::Unknown
        }

        fn table(&self, name: &str) -> crate::reference::TableLookup {
            let _ = name;
            crate::reference::TableLookup::NotModelled
        }

        fn table_containing(
            &self,
            cell: calc_func::value::CellKey,
        ) -> crate::reference::TableLookup {
            let _ = cell;
            crate::reference::TableLookup::NotModelled
        }

        fn sheet_span(
            &self,
            first: calc_func::value::SheetId,
            last: calc_func::value::SheetId,
        ) -> Option<Vec<calc_func::value::SheetId>> {
            let _ = (first, last);
            None
        }

        fn unknown_calls_are_names(&self) -> bool {
            false
        }

        fn workbook_name(&self) -> Option<&str> {
            None
        }

        fn external_sheet(
            &self,
            book: &crate::reference::ExternalBookRef,
            sheet: &str,
        ) -> Option<calc_func::value::SheetId> {
            let _ = (book, sheet);
            None
        }

        fn external_function_target(
            &self,
            book: &crate::reference::ExternalBookRef,
        ) -> Option<String> {
            let _ = book;
            None
        }

        fn sheet_named(&self, _: &str) -> Option<SheetId> {
            None
        }
    }

    /// Every cell holds the same value.
    struct Everywhere(CalcValue, usize);

    impl ReferenceReader for Everywhere {
        fn can_reuse_reads(&self) -> bool {
            true
        }

        fn read_denial(&self) -> Option<crate::ReadDenial> {
            None
        }

        fn read_fact(&mut self, _fact: crate::FactRead) {}

        fn spill_extent(&mut self, _: calc_func::value::CellKey) -> crate::reference::SpillExtent {
            crate::reference::SpillExtent::NotModelled
        }

        fn subtotal_exclusions(
            &mut self,
            _: calc_func::value::GridArea,
        ) -> Option<calc_func::SubtotalExclusions> {
            None
        }

        fn read_area(
            &mut self,
            _request: crate::ReadRequest,
            area: GridArea,
            sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
        ) {
            self.1 += 1;
            for _ in 0..area.cell_count() {
                if sink(CellRun::Values(std::slice::from_ref(&self.0))).is_break() {
                    return;
                }
            }
        }
    }

    /// Verifies that `calc_catalogue::parameter_lifting` agrees with CalcFml's pre-kernel
    /// argument preparation (`admit_arguments`, `admit` and `lift_operand`) across all held
    /// entries, positions, modes and origins.
    ///
    /// Scope: this check proves agreement with CalcFml's pre-kernel admission, not directly with
    /// Excel for kernel-lifted functions. For parameters marked `Parameter::kernel_lifts` (such as
    /// COUNTIF/SUMIF/AVERAGEIF and `*IFS` criteria), pre-kernel admission passes `Array` and
    /// `Range` operands through `Whole` while `parameter_lifting` reports `Elementwise`; actual
    /// kernel lifting is exercised end-to-end by `catalogue_lifting_tracks_kernel_lifted_parameters`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn catalogue_lifting_matches_argument_preparation() {
        use super::super::legacy::Place;
        use calc_catalogue::{Implementation, LegacyContext, Lifting, LiftingMode, LiftingOrigin};
        use calc_func::Notation;

        let anchor = observed_anchor();
        let at = anchor.cell();
        let next = CellKey::new(at.sheet(), at.row() + 1, at.column()).unwrap();
        let range = ReferenceLike::from_areas(vec![GridArea::new(at, next).unwrap()]).unwrap();
        let array = |a, b| CalcValue::array(CalcArray::from_rows(vec![vec![a], vec![b]]).unwrap());
        let cases = [
            (
                LiftingOrigin::Array,
                array(CalcValue::number(1.0), CalcValue::number(2.0)),
            ),
            (LiftingOrigin::Range, CalcValue::reference(range)),
            (
                LiftingOrigin::ReferenceArray,
                array(
                    CalcValue::reference(ReferenceLike::cell(at)),
                    CalcValue::reference(ReferenceLike::cell(next)),
                ),
            ),
        ];
        let mut count = 0;
        for (mode, form, place) in [
            (LiftingMode::Dynamic, FormulaForm::Dynamic, Place::Value),
            (
                LiftingMode::Legacy(LegacyContext::Value),
                FormulaForm::Legacy,
                Place::Value,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Aggregate),
                FormulaForm::Legacy,
                Place::Aggregate,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Array),
                FormulaForm::Legacy,
                Place::Array,
            ),
            (
                LiftingMode::Legacy(LegacyContext::ArrayAggregate),
                FormulaForm::Legacy,
                Place::ArrayAggregate,
            ),
            (
                LiftingMode::Legacy(LegacyContext::Unknown),
                FormulaForm::Legacy,
                Place::Unknown,
            ),
        ] {
            let plan = crate::compile_with(
                &parse_formula("=1"),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                form,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut cells = Everywhere(CalcValue::number(99.0), 0);
            let reader =
                SharedReader::new(&mut cells, None, at, None, crate::ReadRequest::DEPENDENCY);
            let mut scratch = EvalScratch::new();
            let run = Run {
                held: None,
                element_read: &scratch.element_read,
                criterion: false,
                float_status: None,
                one_values: &scratch.one_values,
                current_name: None,
                name_blocks: Vec::new(),
                instance: &instance,
                stack: &mut scratch.stack,
                calls: &mut scratch.calls,
                locals: &mut scratch.locals,
                arguments: &mut scratch.arguments,
                base: 0,
                depth: 0,
                budget: 0,
                block_base: 0,
                numeric: &NumericMode::Fast,
                reader: &reader,
                random: None,
                week: None,
                catalog: None,
                functions: None,
                read_policy: crate::ReadPolicy::DependencyWithinCommand,
                invocation: None,
                external_inputs: None,
                rtd_connector: None,
                user_view: None,
                reference_handles: None,
                observation_reader: None,
                function_diagnostics: None,
                user_function_effects: None,
                observer: None,
                conditional: None,
            };
            let mut admitted = Vec::new();
            for entry in calc_catalogue::declarations()
                .filter(|entry| entry.implementation() == Implementation::Held)
            {
                let target = Target(calc_func::catalogue().resolve(entry.id()).unwrap());
                let demand = target.0.argument_demand();
                let lazy = demand.is_lazy();
                let lifted_admission = if form == FormulaForm::Dynamic {
                    Admission::Lift
                } else {
                    place.admission()
                };
                let admission = match (form, entry.notation()) {
                    (FormulaForm::Legacy, Notation::Call) => place
                        .argument(entry.spelling(), 0, Some(ParameterClass::Value), lazy)
                        .admission(),
                    _ => lifted_admission,
                };
                let selector_lifts = demand == ArgumentDemand::BranchOnCondition
                    && run
                        .admit(target, 0, cases[0].1.clone(), admission)
                        .is_ok_and(|value| is_lifted(target, form, 0, &value));
                for index in 0..entry.arity().max {
                    run.stack.resize(index + 1, CalcValue::number(0.0));
                    for (origin, raw) in &cases {
                        let implicit = !lazy
                            && form == FormulaForm::Legacy
                            && *origin == LiftingOrigin::Range
                            && super::super::legacy::intersects_reference(
                                place,
                                entry.spelling(),
                                index,
                            );
                        run.stack[index] = if implicit {
                            refops::implicit(raw, at)
                        } else {
                            raw.clone()
                        };
                        let classify = |lifted: bool, value: &CalcValue| {
                            if lifted {
                                let uses_reference = !lazy
                                    && *origin == LiftingOrigin::ReferenceArray
                                    && (target.0.parameter_class(index)
                                        != Some(ParameterClass::Value)
                                        || lifts_over_references(target, form));
                                return if uses_reference {
                                    Lifting::PerReference
                                } else {
                                    Lifting::Elementwise
                                };
                            }
                            if implicit {
                                return Lifting::Intersect;
                            }
                            match (origin, value.core_ref()) {
                                (LiftingOrigin::Range, CoreRef::Error(_)) => Lifting::Rejected,
                                (
                                    LiftingOrigin::Range | LiftingOrigin::Array,
                                    CoreRef::Number(_),
                                ) => Lifting::Intersect,
                                (
                                    LiftingOrigin::ReferenceArray,
                                    CoreRef::Reference(_) | CoreRef::Number(_),
                                ) => Lifting::FirstReference,
                                _ => Lifting::Whole,
                            }
                        };
                        let actual = if lazy {
                            run.admit(target, index, raw.clone(), admission)
                                .map(|value| {
                                    if index == 0 || demand == ArgumentDemand::FallbackOnError {
                                        classify(is_lifted(target, form, index, &value), &value)
                                    } else if selector_lifts {
                                        match run.lift_operand(value, lifted_admission) {
                                            Ok(value) if lifted_array(&value).is_some() => {
                                                Lifting::ElementwiseWhenLifted
                                            }
                                            Err(EvalFault::AreaAsValue { .. }) => {
                                                Lifting::RefusedWhenLifted
                                            }
                                            other => {
                                                panic!("unexpected branch admission: {other:?}")
                                            }
                                        }
                                    } else {
                                        Lifting::Whole
                                    }
                                })
                        } else if entry.traits().paired_result
                            != calc_catalogue::PairedResult::None
                        {
                            // IFS and SWITCH read an argument or leave it by what the conditions
                            // say (`read_selectors`); the table says how one that is read is taken.
                            run.admit(target, index, run.operand(target, index), admission)
                                .map(|value| {
                                    classify(is_lifted(target, form, index, &value), &value)
                                })
                        } else {
                            admitted.clear();
                            run.admit_arguments(target, 0, index + 1, admission, &mut admitted)
                                .map(|(lifted, _, _)| classify(lifted, &admitted[index]))
                        };
                        let actual = match actual {
                            Ok(actual) => actual,
                            Err(EvalFault::AreaAsValue { .. } | EvalFault::NotModelled { .. }) => {
                                Lifting::Unmeasured
                            }
                            Err(fault) => panic!("unexpected admission fault: {fault:?}"),
                        };
                        let expected = if entry
                            .parameter(index)
                            .is_some_and(|parameter| parameter.kernel_lifts)
                            && actual == Lifting::Whole
                        {
                            // Pre-kernel CalcFml admission passed the operand whole; the kernel
                            // lifts it elementwise in dynamic and measured legacy array/aggregate-array
                            // contexts, while legacy scalar, aggregate-range, and unknown contexts
                            // stay unmeasured (dc-b1l).
                            match (mode, *origin) {
                                (LiftingMode::Dynamic, LiftingOrigin::Array | LiftingOrigin::Range)
                                | (
                                    LiftingMode::Legacy(LegacyContext::Array),
                                    LiftingOrigin::Array | LiftingOrigin::Range,
                                )
                                | (
                                    LiftingMode::Legacy(LegacyContext::Aggregate),
                                    LiftingOrigin::Array,
                                ) => Lifting::Elementwise,
                                // The CUBE functions run once per reference too (Excel
                                // 16.0.20625, sweep280 cube1, 2026-12-17).
                                (LiftingMode::Dynamic, LiftingOrigin::ReferenceArray)
                                    if entry.held_references(index)
                                        != calc_catalogue::HeldReferences::Refuse =>
                                {
                                    Lifting::Elementwise
                                }
                                _ => Lifting::Unmeasured,
                            }
                        } else {
                            actual
                        };
                        assert_eq!(
                            calc_catalogue::parameter_lifting(entry, index, mode, *origin),
                            Some(expected),
                            "{} argument {} at {mode:?} with {origin:?} (pre-kernel admission: {actual:?})",
                            entry.spelling(),
                            index + 1,
                        );
                        count += 1;
                        run.stack[index] = CalcValue::number(0.0);
                    }
                }
            }
        }
        println!("Compared {count} parameter lifting decisions.");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn catalogue_lifting_tracks_kernel_lifted_parameters() {
        use calc_catalogue::{
            LegacyContext, Lifting, LiftingMode, LiftingOrigin, named, parameter_lifting,
        };
        use std::collections::BTreeMap;

        struct SheetGrid {
            cells: BTreeMap<(u32, u32), CalcValue>,
        }

        impl ReferenceReader for SheetGrid {
            fn can_reuse_reads(&self) -> bool {
                true
            }
            fn read_denial(&self) -> Option<crate::ReadDenial> {
                None
            }
            fn read_fact(&mut self, _fact: crate::FactRead) {}
            fn spill_extent(
                &mut self,
                _: calc_func::value::CellKey,
            ) -> crate::reference::SpillExtent {
                crate::reference::SpillExtent::NotModelled
            }
            fn subtotal_exclusions(
                &mut self,
                _: calc_func::value::GridArea,
            ) -> Option<calc_func::SubtotalExclusions> {
                None
            }
            fn read_area(
                &mut self,
                _request: crate::ReadRequest,
                area: GridArea,
                sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
            ) {
                let empty = CalcValue::empty();
                for row in area.first().row()..=area.last().row() {
                    for col in area.first().column()..=area.last().column() {
                        let cell = self.cells.get(&(row, col)).unwrap_or(&empty);
                        if sink(CellRun::Values(std::slice::from_ref(cell))).is_break() {
                            return;
                        }
                    }
                }
            }
        }

        // Data table:
        // A1:A4 = 10, 20, 30, 40 (values)
        // B1:B4 = "a", "b", "a", "b" (category 1)
        // C1:C4 = 1, 1, 2, 2 (category 2)
        // D1:D4 = "x", "x", "x", "y" (category 3, for 3rd repeated *IFS pair)
        // E1:E2 = "a", "b" (vertical criteria range)
        // F1:G1 = 1, 2 (horizontal criteria range)
        let mut cells = BTreeMap::new();
        for (row, (a, b, c, d)) in [
            (1u32, (10.0, "a", 1.0, "x")),
            (2, (20.0, "b", 1.0, "x")),
            (3, (30.0, "a", 2.0, "x")),
            (4, (40.0, "b", 2.0, "y")),
        ] {
            cells.insert((row, 1), CalcValue::number(a));
            cells.insert((row, 2), CalcValue::text(ExcelText::from_interop_assignment(b)));
            cells.insert((row, 3), CalcValue::number(c));
            cells.insert((row, 4), CalcValue::text(ExcelText::from_interop_assignment(d)));
        }
        cells.insert((1, 5), CalcValue::text(ExcelText::from_interop_assignment("a")));
        cells.insert((2, 5), CalcValue::text(ExcelText::from_interop_assignment("b")));
        cells.insert((1, 6), CalcValue::number(1.0));
        cells.insert((1, 7), CalcValue::number(2.0));

        let eval = |formula: &str, form: FormulaForm| -> CalcValue {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 10, 10).unwrap());
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                form,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = SheetGrid {
                cells: cells.clone(),
            };
            let mut scratch = EvalScratch::new();
            evaluate(
                EvalFrame::new(&instance, &mut scratch),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    None,
                    crate::ReadRequest::DEPENDENCY,
                ),
            )
            .unwrap_or_else(|fault| panic!("{formula} ({form:?}) faulted: {fault:?}"))
        };
        let row_array = |values: &[CalcValue]| {
            CalcValue::array(CalcArray::from_rows(vec![values.to_vec()]).unwrap())
        };
        let col_array = |values: &[CalcValue]| {
            CalcValue::array(
                CalcArray::from_rows(values.iter().cloned().map(|v| vec![v]).collect()).unwrap(),
            )
        };
        let n = CalcValue::number;
        let div0 = || CalcValue::error(WorksheetErrorCode::Div0);

        // Single-criterion functions: array and multi-cell range criteria lift elementwise.
        assert_eq!(
            eval(r#"=COUNTIF(A1:A4,{">15","<25"})"#, FormulaForm::Dynamic),
            row_array(&[n(3.0), n(2.0)]),
        );
        assert_eq!(
            eval("=COUNTIF(B1:B4,E1:E2)", FormulaForm::Dynamic),
            col_array(&[n(2.0), n(2.0)]),
        );
        assert_eq!(
            eval(r#"=SUMIF(B1:B4,{"a","b"},A1:A4)"#, FormulaForm::Dynamic),
            row_array(&[n(40.0), n(60.0)]),
        );
        assert_eq!(
            eval("=SUMIF(B1:B4,E1:E2,A1:A4)", FormulaForm::Dynamic),
            col_array(&[n(40.0), n(60.0)]),
        );
        assert_eq!(
            eval(r#"=AVERAGEIF(B1:B4,{"a","z"},A1:A4)"#, FormulaForm::Dynamic),
            row_array(&[n(20.0), div0()]),
        );
        assert_eq!(
            eval("=AVERAGEIF(B1:B4,E1:E2,A1:A4)", FormulaForm::Dynamic),
            col_array(&[n(20.0), n(30.0)]),
        );

        // *IFS family: named criteria pairs AND repeated group positions (3rd pair: COUNTIFS
        // arg 6 / index 5, SUMIFS/AVERAGEIFS/MAXIFS/MINIFS arg 7 / index 6), plus 2D/mismatched
        // shapes and range criteria.
        assert_eq!(
            eval(
                r#"=COUNTIFS(B1:B4,"a",C1:C4,1,D1:D4,{"x","y"})"#,
                FormulaForm::Dynamic,
            ),
            row_array(&[n(1.0), n(0.0)]),
        );
        assert_eq!(
            eval(
                r#"=SUMIFS(A1:A4,B1:B4,"b",C1:C4,">0",D1:D4,{"x","y"})"#,
                FormulaForm::Dynamic,
            ),
            row_array(&[n(20.0), n(40.0)]),
        );
        assert_eq!(
            eval(
                r#"=AVERAGEIFS(A1:A4,B1:B4,"a",C1:C4,">0",D1:D4,{"x","y"})"#,
                FormulaForm::Dynamic,
            ),
            row_array(&[n(20.0), div0()]),
        );
        assert_eq!(
            eval(
                r#"=MAXIFS(A1:A4,B1:B4,"b",C1:C4,">0",D1:D4,{"x","y"})"#,
                FormulaForm::Dynamic,
            ),
            row_array(&[n(20.0), n(40.0)]),
        );
        assert_eq!(
            eval(
                r#"=MINIFS(A1:A4,B1:B4,"b",C1:C4,">0",D1:D4,{"x","y"})"#,
                FormulaForm::Dynamic,
            ),
            row_array(&[n(20.0), n(40.0)]),
        );
        // A column of criteria against a row of criteria fills a table (Excel 16.0.20625, 2026-12-16).
        assert_eq!(
            eval("=SUMIFS(A1:A4,B1:B4,E1:E2,C1:C4,F1:G1)", FormulaForm::Dynamic),
            CalcValue::array(
                CalcArray::from_rows(vec![vec![n(10.0), n(30.0)], vec![n(20.0), n(40.0)]]).unwrap()
            ),
        );
        // Legacy aggregate-array and array-context calls receive the kernel-lifted array intact.
        assert_eq!(
            eval(r#"=SUM(COUNTIF(A1:A4,{">15","<25"}))"#, FormulaForm::Legacy),
            n(5.0),
        );
        assert_eq!(
            eval(
                r#"=SUMPRODUCT(COUNTIF(A1:A4,{">15","<25"}))"#,
                FormulaForm::Legacy,
            ),
            n(5.0),
        );
        assert_eq!(
            eval("=SUMPRODUCT(SUMIF(B1:B4,E1:E2,A1:A4))", FormulaForm::Legacy),
            n(100.0),
        );

        // Catalogue table agrees across all 6 modes and all 3 origins on every tested criterion
        // and alternating range position, including repeated group positions beyond the named
        // parameter list.
        for (spelling, range_indices, criterion_indices, legacy_lifts_refs) in [
            ("COUNTIF", &[0usize][..], &[1usize][..], true),
            ("SUMIF", &[0, 2][..], &[1][..], true),
            ("AVERAGEIF", &[0, 2][..], &[1][..], false),
            ("COUNTIFS", &[0, 2, 4, 6][..], &[1, 3, 5, 7][..], false),
            ("SUMIFS", &[0, 1, 3, 5][..], &[2, 4, 6, 8][..], false),
            ("AVERAGEIFS", &[0, 1, 3, 5][..], &[2, 4, 6, 8][..], false),
            ("MAXIFS", &[0, 1, 3, 5][..], &[2, 4, 6, 8][..], false),
            ("MINIFS", &[0, 1, 3, 5][..], &[2, 4, 6, 8][..], false),
        ] {
            let entry = named(spelling).unwrap();
            let legacy_ref = if legacy_lifts_refs {
                Lifting::PerReference
            } else {
                Lifting::FirstReference
            };
            for (mode, crit_array, crit_range, ref_array) in [
                (
                    LiftingMode::Dynamic,
                    Lifting::Elementwise,
                    Lifting::Elementwise,
                    Lifting::PerReference,
                ),
                (
                    LiftingMode::Legacy(LegacyContext::Value),
                    Lifting::Unmeasured,
                    Lifting::Intersect,
                    legacy_ref,
                ),
                (
                    LiftingMode::Legacy(LegacyContext::Aggregate),
                    Lifting::Elementwise,
                    Lifting::Intersect,
                    legacy_ref,
                ),
                (
                    LiftingMode::Legacy(LegacyContext::Array),
                    Lifting::Elementwise,
                    Lifting::Elementwise,
                    legacy_ref,
                ),
                (
                    LiftingMode::Legacy(LegacyContext::ArrayAggregate),
                    Lifting::Unmeasured,
                    Lifting::Intersect,
                    legacy_ref,
                ),
                (
                    LiftingMode::Legacy(LegacyContext::Unknown),
                    Lifting::Unmeasured,
                    Lifting::Intersect,
                    legacy_ref,
                ),
            ] {
                // Only a reference is taken here, so the function runs once for each element of a
                // computed array (Excel 16.0.20625, sweep280 reflift, reflift2 and onecell).
                for &index in range_indices {
                    for (origin, want) in [
                        (LiftingOrigin::Array, Lifting::Elementwise),
                        (LiftingOrigin::Range, Lifting::Whole),
                        (LiftingOrigin::ReferenceArray, ref_array),
                    ] {
                        assert_eq!(
                            parameter_lifting(entry, index, mode, origin),
                            Some(want),
                            "{spelling} range position {} at {mode:?} / {origin:?}",
                            index + 1,
                        );
                    }
                }
                for &index in criterion_indices {
                    for (origin, want) in [
                        (LiftingOrigin::Array, crit_array),
                        (LiftingOrigin::Range, crit_range),
                        (LiftingOrigin::ReferenceArray, ref_array),
                    ] {
                        assert_eq!(
                            parameter_lifting(entry, index, mode, origin),
                            Some(want),
                            "{spelling} criterion position {} at {mode:?} / {origin:?}",
                            index + 1,
                        );
                    }
                }
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn catalogue_lifting_tracks_lazy_selectors() {
        use calc_catalogue::{Lifting, LiftingMode, LiftingOrigin, named, parameter_lifting};

        let cases = [
            ("IF", 0, Lifting::Elementwise),
            ("IF", 1, Lifting::ElementwiseWhenLifted),
            ("IF", 2, Lifting::ElementwiseWhenLifted),
            ("CHOOSE", 0, Lifting::Elementwise),
            ("CHOOSE", 254, Lifting::ElementwiseWhenLifted),
            ("IFERROR", 1, Lifting::Elementwise),
            ("IFNA", 1, Lifting::Elementwise),
        ];
        for (function, index, expected) in cases {
            for origin in [
                LiftingOrigin::Array,
                LiftingOrigin::Range,
                LiftingOrigin::ReferenceArray,
            ] {
                assert_eq!(
                    parameter_lifting(
                        named(function).unwrap(),
                        index,
                        LiftingMode::Dynamic,
                        origin
                    ),
                    Some(expected),
                    "{function} position {index} with {origin:?}",
                );
            }
        }

        let value = |formula| {
            evaluated_in_form(
                &NumericMode::Fast,
                formula,
                CalcValue::empty(),
                FormulaForm::Dynamic,
            )
            .unwrap()
        };
        let len = |formula| {
            value(formula)
                .as_array()
                .unwrap_or_else(|| panic!("{formula} must spill"))
                .cell_count()
        };
        assert_eq!(len("=IF(TRUE,{1;2},{4;5;6})"), 2);
        assert_eq!(len("=IF({TRUE;FALSE},{1;2},{4;5;6})"), 3);
        assert_eq!(len("=CHOOSE({1;2},{1;2},{4;5;6})"), 3);
        assert_eq!(len("=IFERROR(1/0,{4;5;6})"), 3);
        assert_eq!(len("=IFNA(NA(),{4;5;6})"), 3);
        assert_eq!(value("=IFERROR(1,{4;5;6})"), CalcValue::number(1.0));
    }

    fn evaluated(formula: &str, cells: CalcValue) -> Result<CalcValue, EvalFault> {
        evaluated_under(&NumericMode::Fast, formula, cells)
    }

    fn evaluated_under(
        mode: &NumericMode,
        formula: &str,
        cells: CalcValue,
    ) -> Result<CalcValue, EvalFault> {
        evaluated_in_form(mode, formula, cells, FormulaForm::Legacy)
    }

    fn evaluated_in_form(
        mode: &NumericMode,
        formula: &str,
        cells: CalcValue,
        form: FormulaForm,
    ) -> Result<CalcValue, EvalFault> {
        evaluated_in_form_with(mode, formula, cells, form, None)
    }

    /// As `evaluated_in_form`, with a calculation environment for the functions that need one
    /// (EDATE reads the workbook's date system).
    fn evaluated_in_form_with(
        mode: &NumericMode,
        formula: &str,
        cells: CalcValue,
        form: FormulaForm,
        environment: Option<crate::CalcEnvironment>,
    ) -> Result<CalcValue, EvalFault> {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 5, 5).unwrap());
        let plan = crate::compile_with(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &NoSheets,
            &mut PlanCache::new(),
            form,
        )
        .unwrap();
        let instance = instantiate(&plan, anchor);
        let mut reader = Everywhere(cells, 0);
        let mut scratch = EvalScratch::new();
        evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut FormulaEvaluationContext::new(
                mode,
                &mut reader,
                environment,
                None,
                crate::ReadRequest::DEPENDENCY,
            ),
        )
    }

    /// A workbook whose cells hold no formula: FORMULATEXT of any cell is #N/A. The cell it holds,
    /// if any, is the formula's own (ROW(), COLUMN()).
    struct NoFormulas(Option<CellKey>);

    impl calc_func::HostFacts for NoFormulas {
        fn pivot_data_cell(
            &mut self,
            _: &str,
            _: &[GridArea],
            _: &[(String, CalcValue)],
        ) -> calc_func::PivotLookup {
            calc_func::PivotLookup::Error(WorksheetErrorCode::Ref)
        }
        fn is_external_sheet(&mut self, _: SheetId) -> bool {
            false
        }
        fn sheet_named(&mut self, _: &str) -> Option<SheetId> {
            None
        }
        fn sheet_name(&mut self, _: SheetId) -> Option<String> {
            None
        }
        fn workbook_facts(&mut self) -> Option<std::sync::Arc<dyn calc_func::WorkbookFacts>> {
            None
        }
        fn caller(&mut self) -> Option<CellKey> {
            self.0
        }
        fn is_formula(&mut self, _: CellKey) -> Option<bool> {
            Some(false)
        }
        fn formula_text(&mut self, _: CellKey) -> Option<Option<String>> {
            Some(None)
        }
        fn sheet_index(&mut self, _: SheetId) -> Option<u32> {
            None
        }
        fn sheet_count(&mut self) -> Option<u32> {
            None
        }
    }

    /// A one-cell answer of INDEX or XLOOKUP is a cell only when what picked it was written in the
    /// formula; picked by a selector worked out, or over an array a constant, a function, an
    /// operator, a LET name or a LAMBDA's parameter gave, it is an area of one cell, which gives
    /// its one value at an array place, so `-FORMULATEXT` of it is #N/A and not an array of one
    /// #N/A (Excel 16.0.20625, cfr2 fx-fn-b9u-2, A1:A6 holding 10..60 and B1:B6 1..6, all
    /// constants: `=ROWS(-FORMULATEXT(XLOOKUP(2,{1;2},A1:A2)))`, over `IF(TRUE,B1:B2)`,
    /// `B1:B2*1`, `LET(r,B1:B2,r)`, with the return array `IF(TRUE,A1:A2)`,
    /// `=ROWS(-FORMULATEXT(LAMBDA(r,XLOOKUP(2,r,A1:A2))(B1:B2)))` and
    /// `=ROWS(-FORMULATEXT(INDEX(A1:A2,1+0,1)))` are #N/A; `=ROWS(-FORMULATEXT(INDEX(A1:A2,1,1)))`
    /// is 1). Here every cell holds 2.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_cell_is_picked_only_by_what_the_formula_writes() {
        let na = CalcValue::error(WorksheetErrorCode::NA);
        let one = CalcValue::number(1.0);
        for (formula, expected) in [
            ("=ROWS(-FORMULATEXT(XLOOKUP(2,B1:B2,A1:A2)))", one.clone()),
            ("=ROWS(-FORMULATEXT(INDEX(A1:A2,1,1)))", one.clone()),
            ("=ROWS(-FORMULATEXT(XLOOKUP(2,{1;2},A1:A2)))", na.clone()),
            ("=ROWS(-FORMULATEXT(XLOOKUP(2,IF(TRUE,B1:B2),A1:A2)))", na.clone()),
            ("=ROWS(-FORMULATEXT(XLOOKUP(2,B1:B2,IF(TRUE,A1:A2))))", na.clone()),
            ("=ROWS(-FORMULATEXT(XLOOKUP(2,LET(r,B1:B2,r),A1:A2)))", na.clone()),
            ("=ROWS(-FORMULATEXT(XLOOKUP(2,B1:B2*1,A1:A2)))", na.clone()),
            ("=ROWS(-FORMULATEXT(LAMBDA(r,XLOOKUP(2,r,A1:A2))(B1:B2)))", na.clone()),
            ("=ROWS(-FORMULATEXT(INDEX(A1:A2,1+0,1)))", na.clone()),
        ] {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 5, 5).unwrap());
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::number(2.0), 0);
            let mut host = NoFormulas(None);
            let mut scratch = EvalScratch::new();
            let result = evaluate(
                EvalFrame::new(&instance, &mut scratch),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    Some(&mut host),
                    crate::ReadRequest::DEPENDENCY,
                ),
            );
            assert_eq!(result.unwrap(), expected, "{formula}");
        }
    }

    /// Given no reference, ROW and COLUMN read the formula's own cell, a cell held as a cell, so
    /// at an array place they keep its shape as an array of one, as ROW(E2) does, while an area
    /// of one cell gives its one value (Excel 16.0.20625, cfr2 fx-fn-bhq-4, E2 holding 5:
    /// `=ROWS(-ROW()/0)`, `=ROWS(-COLUMN()/0)`, `=COLUMNS(ROW()/0)`, `=COLUMNS(COLUMN()/0)`,
    /// `=COLUMNS(LEN(ROW())/0)` and `=ROWS(-ROW(E2)/0)` are 1; sweep280 lookup r13:
    /// `=ROWS(-ROW(E2:E2)/0)` is #DIV/0!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn row_and_column_of_the_own_cell_keep_its_shape_at_an_array_place() {
        let one = CalcValue::number(1.0);
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        for (formula, expected) in [
            ("=ROWS(-ROW()/0)", one.clone()),
            ("=ROWS(-COLUMN()/0)", one.clone()),
            ("=COLUMNS(ROW()/0)", one.clone()),
            ("=COLUMNS(COLUMN()/0)", one.clone()),
            ("=COLUMNS(LEN(ROW())/0)", one.clone()),
            ("=ROWS(-ROW(E2)/0)", one.clone()),
            ("=ROWS(-ROW(E2:E2)/0)", div0.clone()),
            ("=ROW()", CalcValue::number(5.0)),
            ("=COLUMN()+0", CalcValue::number(5.0)),
        ] {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let cell = CellKey::new(ids.issue().unwrap(), 5, 5).unwrap();
            let anchor = FormulaAnchor::new(cell);
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::number(5.0), 0);
            let mut host = NoFormulas(Some(cell));
            let mut scratch = EvalScratch::new();
            let result = evaluate(
                EvalFrame::new(&instance, &mut scratch),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    Some(&mut host),
                    crate::ReadRequest::DEPENDENCY,
                ),
            );
            assert_eq!(result.unwrap(), expected, "{formula}");
        }
    }

    /// ISEVEN and ISODD over an array taken out of a group's cell (a box) work it out element by
    /// element with no one value, so the formula's result is #VALUE!, as N's is; over the GROUPBY
    /// itself each cell that holds an array is read as its first element (Excel 16.0.20625,
    /// sweep280 whole r13 S20 and bx4).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn iseven_and_isodd_over_a_box_have_no_one_value() {
        let dynamic = |formula: &str| {
            evaluated_in_form(&NumericMode::Fast, formula, CalcValue::empty(), FormulaForm::Dynamic)
                .unwrap()
        };
        let value_error = CalcValue::error(WorksheetErrorCode::Value);
        for formula in [
            r#"=ISEVEN(INDEX(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0),1,2))"#,
            r#"=ISODD(INDEX(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0),1,2))"#,
            r#"=N(INDEX(GROUPBY({"a";"a";"b"},{6;1;3},LAMBDA(x,x),0,0),1,2))"#,
        ] {
            assert_eq!(dynamic(formula), value_error, "{formula}");
        }
        let cells = |formula: &str| -> Vec<CalcValue> {
            dynamic(formula)
                .as_array()
                .unwrap_or_else(|| panic!("{formula} must spill"))
                .iter_row_major()
                .cloned()
                .collect()
        };
        let (f, t) = (CalcValue::logical(false), CalcValue::logical(true));
        assert_eq!(
            cells(r#"=ISEVEN(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0))"#),
            vec![value_error.clone(), f.clone(), value_error.clone(), f],
        );
        assert_eq!(
            cells(r#"=ISODD(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0))"#),
            vec![value_error.clone(), t.clone(), value_error, t],
        );
    }

    /// A legacy formula (as `=@F(..)` is stored, its root `@` dropped) gives the first element of
    /// an array worked out over a box, where a dynamic-array formula gives #VALUE! (Excel
    /// 16.0.20625, cfr2 fx-fn-pxt-1: `=@N(INDEX(5,0,0))` 5, `=@ISODD(INDEX(3,0,0))` TRUE,
    /// `=@QUOTIENT(INDEX(GROUPBY(..{9;8;2}..),1,2),2)` 4, `=@EOMONTH(INDEX(GROUPBY(..{7;2;3}..),
    /// 1,2),0)` 31, `=@ISERROR(QUOTIENT(..))` FALSE; sweep280 whole r16 bx1: `=N(INDEX(5,0,0))`
    /// #VALUE!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_legacy_formula_gives_the_first_element_of_an_array_over_a_box() {
        let environment = crate::CalcEnvironment::dates(crate::DateSystem::System1900);
        let in_form = |formula: &str, form: FormulaForm| {
            evaluated_in_form_with(
                &NumericMode::Fast,
                formula,
                CalcValue::empty(),
                form,
                Some(environment),
            )
            .unwrap()
        };
        let box7 = r#"INDEX(GROUPBY({"a";"a";"b"},{7;2;3},LAMBDA(x,x),0,0),1,2)"#;
        let box9 = r#"INDEX(GROUPBY({"a";"a";"b"},{9;8;2},LAMBDA(x,x),0,0),1,2)"#;
        for (formula, legacy) in [
            ("=N(INDEX(5,0,0))".to_owned(), CalcValue::number(5.0)),
            ("=ISODD(INDEX(3,0,0))".to_owned(), CalcValue::logical(true)),
            (format!("=QUOTIENT({box9},2)"), CalcValue::number(4.0)),
            (format!("=EOMONTH({box7},0)"), CalcValue::number(31.0)),
            (format!("=MROUND({box7},1)"), CalcValue::number(7.0)),
            (format!("=ISERROR(QUOTIENT({box9},2))"), CalcValue::logical(false)),
        ] {
            assert_eq!(in_form(&formula, FormulaForm::Legacy), legacy, "{formula}");
            assert_eq!(
                in_form(&formula, FormulaForm::Dynamic),
                CalcValue::error(WorksheetErrorCode::Value),
                "{formula}"
            );
        }
    }

    /// A legacy formula's result over a box is the first element of what was worked out over it,
    /// where a dynamic-array one is #VALUE! (Excel 16.0.20625, cfr2 fx-fn-pxt-1:
    /// `=@EDATE(INDEX(1,0,0),0)` 1, `=@QUOTIENT(INDEX(7,0,0),2)` 3, `=@ISERROR(N(INDEX(5,0,0)))`
    /// FALSE, `=@DELTA(INDEX(2,0,0),3)` 0 and `=@TYPE(N(INDEX(5,0,0)))` 64, the `@` dropped in the file form; sweep280 whole r16
    /// bx1: `=EDATE(INDEX(1,0,0),0)` and `=QUOTIENT(INDEX(7,0,0),2)` #VALUE!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_legacy_result_over_a_box_is_its_first_element() {
        let environment = crate::CalcEnvironment::dates(crate::DateSystem::System1900);
        let in_form = |formula: &str, form| {
            evaluated_in_form_with(
                &NumericMode::Fast,
                formula,
                CalcValue::empty(),
                form,
                Some(environment),
            )
            .unwrap()
        };
        let value_error = CalcValue::error(WorksheetErrorCode::Value);
        for (formula, legacy) in [
            ("=EDATE(INDEX(1,0,0),0)", CalcValue::number(1.0)),
            ("=QUOTIENT(INDEX(7,0,0),2)", CalcValue::number(3.0)),
            ("=N(INDEX(5,0,0))", CalcValue::number(5.0)),
            ("=ISERROR(N(INDEX(5,0,0)))", CalcValue::logical(false)),
            // The box {7;2} taken out of a group's cell (cfr2 fx-fn-pxt-1:
            // `=@MROUND(INDEX(GROUPBY({"a";"a";"b"},{7;2;3},LAMBDA(x,x),0,0),1,2),1)` 7).
            (
                r#"=MROUND(INDEX(GROUPBY({"a";"a";"b"},{7;2;3},LAMBDA(x,x),0,0),1,2),1)"#,
                CalcValue::number(7.0),
            ),
        ] {
            assert_eq!(in_form(formula, FormulaForm::Legacy), legacy, "{formula}");
            assert_eq!(in_form(formula, FormulaForm::Dynamic), value_error, "{formula}");
        }
        assert_eq!(
            in_form("=TYPE(N(INDEX(5,0,0)))", FormulaForm::Legacy),
            CalcValue::number(64.0)
        );
        // ABS lifted over what N worked out over the box is worked out over the box too, and the
        // legacy result is its first element (cfr2 fx-fn-pxt-1: `=@ABS(N(INDEX(5,0,0)))` 5).
        assert_eq!(
            in_form("=ABS(N(INDEX(5,0,0)))", FormulaForm::Legacy),
            CalcValue::number(5.0)
        );
        // DELTA reads its second argument first, and the box is lifted over all the same (cfr2
        // fx-fn-pxt-1: `=@DELTA(INDEX(2,0,0),3)` 0).
        assert_eq!(
            in_form("=DELTA(INDEX(2,0,0),3)", FormulaForm::Legacy),
            CalcValue::number(0.0)
        );
    }

    /// Excel 20625 (dc-mlhgn). Placement at the bottom right is
    /// impossible even when the answer is too large to read per cell.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn placed_formula_information_checks_the_first_area_before_reading_cells() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 1_048_576, 16_384).unwrap());
        for formula in ["=ISFORMULA(A:E)", "=FORMULATEXT(1:300)", "=ISFORMULA((A5:B6,B1))"] {
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::empty(), 0);
            let mut context = FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                crate::ReadRequest::DEPENDENCY,
            )
            .placed_in_cell();
            let mut scratch = EvalScratch::new();
            let result = evaluate(EvalFrame::new(&instance, &mut scratch), &mut context);
            assert_eq!(result.unwrap(), CalcValue::error(WorksheetErrorCode::Spill), "{formula}");
        }
    }

    /// Excel 20625 (dc-mlhgn). The host can store these non-spilling
    /// formulas in legacy form even when they were entered with Formula2.
    /// An area of one cell, or a reference SWITCH or IFS chooses, has the same extent: Excel
    /// 16.0.20625 (cfr2 B10-aggregate, D1 = 7) gives 1 for `=COLUMNS(FORMULATEXT(D1:D1))`,
    /// `=COLUMNS(ISFORMULA(D1:D1))`, `=COLUMNS(FORMULATEXT(SWITCH(1,1,D1)))` and
    /// `=COLUMNS(FORMULATEXT(IFS(TRUE,D1)))`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plain_formula_keeps_the_extent_of_a_nonformula_cell() {
        for formula in [
            "=ROWS(FORMULATEXT(B1))",
            "=COLUMNS(FORMULATEXT(INDEX(B1:B3,1)))",
            "=ROWS(FORMULATEXT(OFFSET(B1,0,0)))",
            "=COLUMNS(FORMULATEXT(B1:B1))",
            "=COLUMNS(ISFORMULA(B1:B1))",
            "=COLUMNS(FORMULATEXT(SWITCH(1,1,B1)))",
            "=COLUMNS(FORMULATEXT(IFS(TRUE,B1)))",
        ] {
            let result = evaluated(formula, CalcValue::number(10.0));
            assert_eq!(result.unwrap(), CalcValue::number(1.0), "{formula}");
        }
    }

    /// Excel 20625 (dc-mlhgn). Even a missing formula has a one-cell
    /// extent, but an invalid reference still gives the original error.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formula_information_dimensions_use_the_first_reference_area() {
        for (formula, expected) in [
            ("=ROWS(FORMULATEXT(B1))", 1.0),
            ("=COLUMNS(FORMULATEXT((B1,A5:B6)))", 1.0),
            ("=ROWS(ISFORMULA(A:E))", 1_048_576.0),
            ("=COLUMNS(FORMULATEXT((A:E,B1)))", 5.0),
        ] {
            let result = evaluated_in_form(&NumericMode::Fast, formula, CalcValue::empty(), FormulaForm::Dynamic);
            assert_eq!(result.unwrap(), CalcValue::number(expected), "{formula}");
        }
        let result = evaluated_in_form(
            &NumericMode::Fast,
            "=ROWS(FORMULATEXT(INDEX(B1:B5,99)))",
            CalcValue::empty(),
            FormulaForm::Dynamic,
        );
        assert_eq!(result.unwrap(), CalcValue::error(WorksheetErrorCode::Ref));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lambda_value_owns_its_plan_after_the_evaluation_ends() {
        let (value, weak) = {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 1, 1).unwrap());
            let plan = compile(
                &parse_formula("=LAMBDA(x,x+1)"),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
            )
            .unwrap();
            let weak = std::sync::Arc::downgrade(&plan);
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::empty(), 0);
            let mut scratch = EvalScratch::new();
            let value = evaluate(
                EvalFrame::new(&instance, &mut scratch),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    None,
                    crate::ReadRequest::DEPENDENCY,
                ),
            )
            .unwrap();
            (value, weak)
        };
        assert!(Closure::of(&value).is_some());
        assert!(
            weak.upgrade().is_some(),
            "the escaped closure retains its bytecode"
        );
        drop(value);
        assert!(
            weak.upgrade().is_none(),
            "the last closure releases its bytecode"
        );
    }

    fn text(s: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_interop_assignment(s))
    }

    /// dc-4oy5: a formula of a sheet with the Lotus evaluation option reads text as 0 in infix `+`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lotus_evaluation_option_reaches_the_infix_plus_kernel() {
        let run = |formula: &str, lotus: bool| {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 5, 5).unwrap());
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Legacy,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(text("abc"), 0);
            let mut scratch = EvalScratch::new();
            let mut context = FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                crate::ReadRequest::DEPENDENCY,
            );
            if lotus {
                context = context.with_lotus_evaluation();
            }
            evaluate(EvalFrame::new(&instance, &mut scratch), &mut context)
        };
        assert_eq!(run("=A1+5", true).unwrap(), CalcValue::number(5.0));
        assert_eq!(run("=5+A1", true).unwrap(), CalcValue::number(5.0));
        assert_eq!(run("=\"x\"+5", true).unwrap(), CalcValue::number(5.0));
        assert_eq!(run("=A1+5", false).unwrap(), CalcValue::error(WorksheetErrorCode::Value));
        // dc-4oy5 matrix rows (Excel 16.0.20625, ww35 tev1-matrix-live.tsv; every cell holds "abc").
        for (formula, number) in [("=A1-1", -1.0), ("=A1*2", 0.0), ("=A1/2", 0.0), ("=A1^2", 0.0), ("=-A1", 0.0), ("=A1%", 0.0), ("=--A1", 0.0), ("=A1+A1", 0.0)] {
            assert_eq!(run(formula, true).unwrap(), CalcValue::number(number), "{formula}");
            assert_eq!(run(formula, false).unwrap(), CalcValue::error(WorksheetErrorCode::Value), "{formula} flag off");
        }
        for (formula, logical) in [("=A1=0", true), ("=A1<>0", false), ("=A1<1", true), ("=A1>1", false), ("=A1<=0", true), ("=A1=\"ABC\"", true), ("=5<A1", false)] {
            assert_eq!(run(formula, true).unwrap(), CalcValue::logical(logical), "{formula}");
        }
        // Text conditions read as FALSE (tev1: IF(A1,..) takes the false branch, NOT(A1) TRUE, AND(A1,TRUE) and OR(A1,A2) FALSE).
        assert_eq!(run("=IF(A1,1,2)", true).unwrap(), CalcValue::number(2.0));
        assert_eq!(run("=IF(\"5\",1,2)", true).unwrap(), CalcValue::number(2.0));
        assert_eq!(run("=IF(A1,1,2)", false).unwrap(), CalcValue::error(WorksheetErrorCode::Value));
        assert_eq!(run("=NOT(A1)", true).unwrap(), CalcValue::logical(true));
        assert_eq!(run("=AND(A1,TRUE)", true).unwrap(), CalcValue::logical(false));
        assert_eq!(run("=OR(A1,A2)", true).unwrap(), CalcValue::logical(false));
        assert_eq!(run("=OR(A1,A2)", false).unwrap(), CalcValue::error(WorksheetErrorCode::Value));
        // Direct text arguments of the aggregates read as 0 (tev1: SUM("5",5) 5, PRODUCT("abc",2) 0, MAX("abc",1) 1, COUNT("abc") 1, AVERAGE("abc",3) 1.5).
        for (formula, number) in [("=SUM(\"5\",5)", 5.0), ("=PRODUCT(\"abc\",2)", 0.0), ("=MAX(\"abc\",1)", 1.0), ("=COUNT(\"abc\")", 1.0), ("=AVERAGE(\"abc\",3)", 1.5)] {
            assert_eq!(run(formula, true).unwrap(), CalcValue::number(number), "{formula}");
        }
        assert_eq!(run("=SUM(\"5\",5)", false).unwrap(), CalcValue::number(10.0));
        assert_eq!(run("=SUM(\"abc\",5)", false).unwrap(), CalcValue::error(WorksheetErrorCode::Value));
        assert_eq!(run("=A1&A1", true).unwrap(), text("abcabc"));
        assert_eq!(run("=1&A1", true).unwrap(), CalcValue::error(WorksheetErrorCode::Value));
        assert_eq!(run("=A1&5", true).unwrap(), CalcValue::error(WorksheetErrorCode::Value));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn constant_expression_callbacks_keep_values_arrays_and_formula_faults() {
        #[derive(Debug)]
        struct Expression;
        impl calc_func::UserFunction for Expression {
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                Err("expression callback requires its formula context".into())
            }
            fn call_with_context(
                &self,
                args: &[CalcValue],
                context: &mut dyn calc_func::UserFunctionContext,
            ) -> Result<CalcValue, String> {
                let CoreRef::Text(expression) = args[0].core_ref() else {
                    panic!("test supplies text")
                };
                context.evaluate_constant_expression(&expression.to_string_lossy(), "dc-snz.2")
            }
        }
        let mut functions = crate::CallableTable::new();
        functions
            .register("EvalText", std::rc::Rc::new(Expression))
            .unwrap();
        let mut ids = IdAllocator::<SheetId>::new();
        let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 3, 2).unwrap());
        for (formula, expected) in [
            ("=EvalText(\"1+1\")", Some(2.)),
            ("=EvalText(\"=SUM(3,4)*2\")", Some(14.)),
            ("=SUM(EvalText(\"{1,2;3,4}\"))", Some(10.)),
            ("=EvalText(\"LET(x,5,x^2)\")", Some(25.)),
            ("=EvalText(\"IF(FALSE,1/0,42)\")", Some(42.)),
            ("=EvalText(\"LAMBDA(x,x+1)(8)\")", Some(9.)),
            ("=IFERROR(EvalText(\"A1\"),123)", None),
            ("=IFERROR(EvalText(\"RAND()\"),123)", None),
            (
                "=IFERROR(EvalText(\"HSTACK(LAMBDA(x,x+1),LAMBDA(x,x+2))\"),123)",
                None,
            ),
        ] {
            let plan = crate::compile_with_functions(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
                &functions,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::number(7.), 0);
            let mut scratch = EvalScratch::new();
            let mut effects = super::super::UserFunctionEffects::default();
            let actual = evaluate(
                EvalFrame::new(&instance, &mut scratch),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    None,
                    crate::ReadRequest::DEPENDENCY,
                )
                .with_catalog(&NoSheets)
                .with_functions(&functions)
                .with_user_function_effects(&mut effects),
            );
            match expected {
                Some(value) => assert_eq!(actual, Ok(CalcValue::number(value)), "{formula}"),
                None => assert!(
                    matches!(
                        actual,
                        Err(EvalFault::NotModelled {
                            owner: "dc-snz.2",
                            ..
                        })
                    ),
                    "{formula}: {actual:?}"
                ),
            }
            assert_eq!(reader.1, 0, "constant callbacks cannot issue a cell read");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn user_volatility_is_an_executed_formula_effect() {
        use crate::CallableTable as UserFunctions;
        use calc_func::{UserFunction, UserFunctionContext};
        use std::rc::Rc;

        struct UserCatalog;
        impl ReferenceCatalog for UserCatalog {
            fn table(&self, name: &str) -> crate::reference::TableLookup {
                let _ = name;
                crate::reference::TableLookup::NotModelled
            }

            fn table_containing(
                &self,
                cell: calc_func::value::CellKey,
            ) -> crate::reference::TableLookup {
                let _ = cell;
                crate::reference::TableLookup::NotModelled
            }

            fn sheet_span(
                &self,
                first: calc_func::value::SheetId,
                last: calc_func::value::SheetId,
            ) -> Option<Vec<calc_func::value::SheetId>> {
                let _ = (first, last);
                None
            }

            fn unknown_calls_are_names(&self) -> bool {
                false
            }

            fn workbook_name(&self) -> Option<&str> {
                None
            }

            fn external_sheet(
                &self,
                book: &crate::reference::ExternalBookRef,
                sheet: &str,
            ) -> Option<calc_func::value::SheetId> {
                let _ = (book, sheet);
                None
            }

            fn external_function_target(
                &self,
                book: &crate::reference::ExternalBookRef,
            ) -> Option<String> {
                let _ = book;
                None
            }

            fn sheet_named(&self, _: &str) -> Option<SheetId> {
                None
            }
            fn defined_name(
                &self,
                _: &str,
                _: crate::reference::NameScope,
            ) -> crate::reference::NameDefinition {
                crate::reference::NameDefinition::Unknown
            }
        }

        #[derive(Debug)]
        struct Requests(Vec<bool>, bool);
        impl UserFunction for Requests {
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                Ok(CalcValue::number(1.0))
            }
            fn call_with_context(
                &self,
                _: &[CalcValue],
                context: &mut dyn UserFunctionContext,
            ) -> Result<CalcValue, String> {
                for request in &self.0 {
                    context.set_volatile(*request);
                }
                if self.1 {
                    Err("measured error path".into())
                } else {
                    self.call(&[])
                }
            }
        }
        let mut functions = UserFunctions::new();
        for (name, requests, fail) in [
            ("TurnOn", vec![true], false),
            ("TurnOff", vec![false], false),
            ("Plain", vec![], false),
            ("LastWins", vec![true, false], false),
            ("VolFailure", vec![true], true),
        ] {
            functions
                .register(name, Rc::new(Requests(requests, fail)))
                .unwrap();
        }
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let anchor = FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 5, 5).unwrap());
        let mut cache = PlanCache::new();
        let mut scratch = EvalScratch::new();
        let mut effects = super::super::UserFunctionEffects::default();
        for (formula, calls, volatile, builtin) in [
            ("=TurnOn()+TurnOff()", 2, false, false),
            ("=TurnOff()+TurnOn()", 2, true, false),
            ("=TurnOn()+Plain()", 2, true, false),
            ("=Plain()", 1, false, false),
            ("=LastWins()", 1, false, false),
            ("=IF(TRUE,Plain(),TurnOn())", 1, false, false),
            ("=IF(FALSE,Plain(),TurnOn())", 1, true, false),
            ("=IFERROR(VolFailure(),7)", 1, true, false),
            ("=IF(TRUE,Plain(),RAND())", 1, false, true),
            ("=1", 0, false, false),
        ] {
            let plan = crate::compile_with_functions(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &UserCatalog,
                &mut cache,
                FormulaForm::Dynamic,
                &functions,
            )
            .unwrap();
            assert_eq!(plan.volatile(), builtin, "{formula}");
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::empty(), 0);
            let value = evaluate(
                EvalFrame::new(&instance, &mut scratch),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    None,
                    crate::ReadRequest::DEPENDENCY,
                )
                .with_functions(&functions)
                .with_user_function_effects(&mut effects),
            )
            .unwrap();
            assert!(value.as_number().is_some(), "{formula}");
            assert_eq!(effects.calls(), calls, "{formula}");
            assert_eq!(effects.volatile(), volatile, "{formula}");
            // The request itself has three states (dc-hsa5.19, Pro A8): a branch not taken and a
            // formula with no user call request nothing, which is not a request for nonvolatile,
            // and the last request executed is the one kept.
            use super::super::UdfVolatility::{NoRequest, Set};
            let request = match formula {
                "=TurnOn()+TurnOff()" | "=LastWins()" => Set(false),
                "=TurnOff()+TurnOn()"
                | "=TurnOn()+Plain()"
                | "=IF(FALSE,Plain(),TurnOn())"
                | "=IFERROR(VolFailure(),7)" => Set(true),
                "=Plain()" | "=IF(TRUE,Plain(),TurnOn())" | "=IF(TRUE,Plain(),RAND())" | "=1" => {
                    NoRequest
                }
                other => panic!("{other}: no expected request"),
            };
            assert_eq!(effects.volatility(), request, "{formula}");
            assert_eq!(request.requests_volatile(), volatile, "{formula}");
        }
    }

    /// What an observer is shown of one evaluation: each call, in order, as its spelling and
    /// notation with `*` appended when it is synthetic, and each report: its anchor, numeric mode
    /// and outcome.
    #[derive(Default)]
    struct Shown {
        calls: Vec<String>,
        reports: Vec<(FormulaAnchor, NumericMode)>,
        outcomes: Vec<Result<CalcValue, EvalFault>>,
    }

    impl EvaluationObserver for Shown {
        fn called(&mut self, call: ExecutedCall) {
            let target = call.target();
            self.calls.push(format!(
                "{:?} {}{}",
                target.notation(),
                target.spelling(),
                if call.synthetic() { " *" } else { "" }
            ));
        }

        fn returned(&mut self, report: EvaluationReport<'_>) {
            self.reports
                .push((report.anchor(), report.numeric_mode().clone()));
            self.outcomes
                .push(report.outcome().cloned().map_err(Clone::clone));
        }
    }

    /// The anchor [`observed`] evaluates at.
    fn observed_anchor() -> FormulaAnchor {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), 5, 5).unwrap())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unavailable_read_policy_reports_one_refusal_without_executing() {
        let anchor = observed_anchor();
        let plan = compile(
            &parse_formula("=A1+1"),
            ReferenceNotation::A1,
            anchor,
            &NoSheets,
            &mut PlanCache::new(),
        )
        .unwrap();
        let instance = instantiate(&plan, anchor);
        let mut scratch = EvalScratch::new();
        let mut reader = Everywhere(CalcValue::number(9.0), 0);
        let mut shown = Shown::default();
        let request = crate::ReadRequest {
            policy: crate::ReadPolicy::CachedMacroObservation,
            ..crate::ReadRequest::DEPENDENCY
        };
        let result = evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                request,
            )
            .observed_by(&mut shown),
        );
        assert!(matches!(
            result,
            Err(EvalFault::NotModelled {
                owner: "dc-hsa5",
                ..
            })
        ));
        assert!(shown.calls.is_empty());
        assert_eq!(reader.1, 0);
        assert_eq!(shown.outcomes, vec![result]);
        assert_eq!(shown.reports, vec![(anchor, NumericMode::Fast)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn diagnostic_snapshot_never_enters_a_user_function() {
        #[derive(Debug)]
        struct Counting(std::cell::Cell<usize>);
        impl calc_func::UserFunction for Counting {
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                self.0.set(self.0.get() + 1);
                Ok(CalcValue::number(42.0))
            }
        }
        let function = std::rc::Rc::new(Counting(std::cell::Cell::new(0)));
        let mut functions = crate::CallableTable::new();
        functions.register("CounterUdf", function.clone()).unwrap();
        let anchor = observed_anchor();
        let plan = crate::compile_with_functions(
            &parse_formula("=CounterUdf()"),
            ReferenceNotation::A1,
            anchor,
            &NoSheets,
            &mut PlanCache::new(),
            FormulaForm::Legacy,
            &functions,
        )
        .unwrap();
        let instance = instantiate(&plan, anchor);
        let mut scratch = EvalScratch::new();
        let mut reader = Everywhere(CalcValue::empty(), 0);
        let refused = evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                crate::ReadRequest::DIAGNOSTIC,
            )
            .with_functions(&functions),
        );
        assert!(matches!(
            refused,
            Err(EvalFault::NotModelled {
                owner: "dc-hsa5",
                ..
            })
        ));
        assert_eq!(function.0.get(), 0);
        let calculated = evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                crate::ReadRequest::DEPENDENCY,
            )
            .with_functions(&functions),
        );
        assert_eq!(calculated, Ok(CalcValue::number(42.0)));
        assert_eq!(function.0.get(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lifted_exact_match_reuses_the_previous_probe() {
        let anchor = observed_anchor();
        let plan = crate::compile_with(
            &parse_formula("=MATCH({7;7;0;0;7},A1:A8,0)"),
            ReferenceNotation::A1,
            anchor,
            &NoSheets,
            &mut PlanCache::new(),
            FormulaForm::Dynamic,
        )
        .unwrap();
        let instance = instantiate(&plan, anchor);
        let mut reader = Everywhere(CalcValue::number(7.0), 0);
        let mut scratch = EvalScratch::new();
        let mut shown = Shown::default();
        let value = evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                crate::ReadRequest::DEPENDENCY,
            )
            .observed_by(&mut shown),
        )
        .unwrap();
        let one = CalcValue::number(1.0);
        let missing = CalcValue::error(WorksheetErrorCode::NA);
        assert_eq!(
            value.as_array().unwrap().iter_row_major().collect::<Vec<_>>(),
            vec![&one, &one, &missing, &missing, &one]
        );
        assert_eq!(shown.calls.len(), 5);
        assert_eq!(reader.1, 3);
    }

    /// Evaluates `formula` under Fast, every cell holding `cells`, with an observer attached.
    fn observed(formula: &str, cells: CalcValue) -> (Result<CalcValue, EvalFault>, Shown) {
        let anchor = observed_anchor();
        let plan = compile(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &NoSheets,
            &mut PlanCache::new(),
        )
        .unwrap();
        let instance = instantiate(&plan, anchor);
        let mut reader = Everywhere(cells, 0);
        let mut scratch = EvalScratch::new();
        let mut shown = Shown::default();
        let outcome = evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut FormulaEvaluationContext::new(
                &NumericMode::Fast,
                &mut reader,
                None,
                None,
                crate::ReadRequest::DEPENDENCY,
            )
            .observed_by(&mut shown),
        );
        (outcome, shown)
    }

    /// The observer is shown each call the evaluation ran, as it returned, with the near-zero
    /// check's two negations marked synthetic and a negation the formula wrote not, and then the
    /// outcome the evaluation returned, once, the same as `evaluate` returns, with the instance's
    /// anchor and the numeric mode. A formula whose result is a reference to one cell is shown the
    /// cell's value, as `evaluate` returns it, never the reference.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_observer_is_shown_calls_and_the_outcome() {
        let three = CalcValue::number(3.0);
        // Each formula, the value every cell holds, the calls shown and the outcome.
        type Case<'c> = (
            &'c str,
            CalcValue,
            &'c [&'c str],
            Result<CalcValue, EvalFault>,
        );
        let cases: [Case<'_>; 9] = [
            // A bare reference: the cell's value, not the reference.
            ("=A1", three.clone(), &[], Ok(CalcValue::number(3.0))),
            // A blank cell's value is the number 0.
            ("=A1", CalcValue::empty(), &[], Ok(CalcValue::number(0.0))),
            // A lazy call that returns the reference its argument wrote: the cell's value.
            (
                "=IF(TRUE,A1,0)",
                three.clone(),
                &["Call IF"],
                Ok(CalcValue::number(3.0)),
            ),
            // -3 + 10 = 7: the written negation, the final sum, and the check's two negations.
            (
                "=-A1+10",
                three.clone(),
                &["Prefix -", "Infix +", "Prefix - *", "Prefix - *"],
                Ok(CalcValue::number(7.0)),
            ),
            // A product is not checked.
            (
                "=A1*4",
                three.clone(),
                &["Infix *"],
                Ok(CalcValue::number(12.0)),
            ),
            // A result Excel adjusts: the check runs and publishes 0.
            (
                "=0.5-0.4-0.1",
                CalcValue::empty(),
                &["Infix -", "Infix -", "Prefix - *", "Prefix - *"],
                Ok(CalcValue::number(0.0)),
            ),
            // A result that is not a non-zero number skips the check, so no negation runs.
            (
                "=\"a\"-1",
                CalcValue::empty(),
                &["Infix -"],
                Ok(CalcValue::error(WorksheetErrorCode::Value)),
            ),
            // A lazy call is shown after the calls of the argument it asked for; a sum in its
            // branch is not the formula's final operation, so it is not checked.
            (
                "=IF(TRUE,A1+1,A1*2)",
                three.clone(),
                &["Infix +", "Call IF"],
                Ok(CalcValue::number(4.0)),
            ),
            // A product below the normal range, which Excel gives as 0 (dc-b1l).
            (
                "=1E-300*1E-10",
                CalcValue::empty(),
                &["Infix *"],
                evaluated("=1E-300*1E-10", CalcValue::empty()),
            ),
        ];
        // COUNTIFS's range takes only a reference, so Excel refuses to enter
        // `=COUNTIFS(A1:A2+1,1)`, and so does compile (dc-mx3x); the case this table held for it
        // before, an argument the evaluation could not supply, is no longer evaluated.
        assert!(matches!(
            compile(
                &parse_formula("=COUNTIFS(A1:A2+1,1)"),
                ReferenceNotation::A1,
                FormulaAnchor::new(
                    CellKey::new(IdAllocator::<SheetId>::new().issue().unwrap(), 5, 5).unwrap()
                ),
                &NoSheets,
                &mut PlanCache::new(),
            ),
            Err(crate::CompileError::Rejected { .. })
        ));
        // A product below the normal range is 0, as Excel gives it.
        assert_eq!(cases[8].3, Ok(CalcValue::number(0.0)));
        for (formula, cells, calls, expected) in cases {
            let (outcome, shown) = observed(formula, cells.clone());
            assert_eq!(outcome, expected, "{formula}");
            assert_eq!(shown.calls, calls, "{formula}");
            assert_eq!(shown.outcomes, [expected], "{formula}");
            assert_eq!(
                shown.reports,
                [(observed_anchor(), NumericMode::Fast)],
                "{formula}"
            );
            // The observer changes nothing the evaluation returns.
            assert_eq!(evaluated(formula, cells), outcome, "{formula}");
        }
    }

    /// The near-zero rows of cfunc-m1.2's oracle workbook and the measured rule (see
    /// [`calc_func::adjust_final_sum`]): Excel's values as its capture and the dc-b1l probes give them.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_final_sum_near_zero_is_adjusted_as_excel_adjusts_it() {
        let blank = CalcValue::empty();
        let n = |x: f64| Ok(CalcValue::number(x));
        assert_eq!(evaluated("=0.5-0.4-0.1", blank.clone()), n(0.0));
        assert_eq!(evaluated("=1.333+1.225-1.333-1.225", blank.clone()), n(0.0));
        assert_eq!(evaluated("=0.1+0.2-0.3", blank.clone()), n(0.0));
        assert_eq!(evaluated("=1+1E-15-1", blank.clone()), n(0.0));
        assert_eq!(evaluated("=1E15+1-1E15", blank.clone()), n(1.0));
        // Below the root operation the result stands.
        assert_eq!(
            evaluated("=1*(0.5-0.4-0.1)", blank.clone()),
            n(-2.7755575615628914e-17)
        );
        assert_eq!(
            evaluated("=(0.5-0.4-0.1)", blank.clone()),
            n(-2.7755575615628914e-17)
        );
        assert_eq!(
            evaluated("=-(0.5-0.4-0.1)", blank.clone()),
            n(2.7755575615628914e-17)
        );
        assert_eq!(
            evaluated("=IF(TRUE,0.5-0.4-0.1)", blank.clone()),
            n(-2.7755575615628914e-17)
        );
        // The left operand's exponent decides: 2+7*2^-51 against 2-2^-52 is adjusted (k up to
        // 7), and in the other order only up to k = 3.
        assert_eq!(
            evaluated("=(2+7*POWER(2,-51))-(2-POWER(2,-52))", blank.clone()),
            n(0.0)
        );
        assert_eq!(
            evaluated("=(2-POWER(2,-52))-(2+4*POWER(2,-51))", blank.clone()),
            n(-9.0 * 2f64.powi(-52))
        );
        // Outside the band, and exactly zero, the result is published.
        assert_eq!(
            evaluated("=1-0.9999999", blank.clone()),
            Ok(CalcValue::number(1.0 - 0.9999999))
        );
        assert_eq!(
            evaluated("=0.5-0.5", blank.clone()),
            Ok(CalcValue::number(0.0))
        );
        // A text operand is read as calc-func reads it.
        assert_eq!(evaluated("=0.1+0.2-\"0.3\"", blank.clone()), n(0.0));
        assert_eq!(
            evaluated("=\"3\"-\"1\"", blank.clone()),
            Ok(CalcValue::number(2.0))
        );
        // A result that is not a non-zero number is not checked: the check's negations do not
        // run. Under Exact, negating the text "1" would be refused (reading text as a number
        // rounds), so the #N/A result shows that they did not.
        assert_eq!(
            evaluated("=\"a\"-1", blank.clone()),
            Ok(CalcValue::error(WorksheetErrorCode::Value))
        );
        let exact = NumericMode::Exact(
            calc_func::value::NumericTargetId::new("test", "test", "test", "test")
                .expect("a target"),
        );
        assert_eq!(
            evaluated_under(&exact, "=#N/A+\"1\"", blank.clone()),
            Ok(CalcValue::error(WorksheetErrorCode::NA))
        );
        assert!(matches!(
            evaluated_under(&exact, "=-\"1\"", blank),
            Err(EvalFault::Function(FunctionFault::ExactUnavailable { .. }))
        ));
    }

    /// A reference to one cell is its value where a value is needed and as the result; a blank
    /// cell is 0 as the result. A legacy formula intersects a reference to more cells.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn references_where_values_are_needed() {
        assert_eq!(evaluated("=A1", text("a")), Ok(text("a")));
        assert_eq!(
            evaluated("=A1", CalcValue::empty()),
            Ok(CalcValue::number(0.0))
        );
        assert_eq!(evaluated("=A1&\"x\"", CalcValue::empty()), Ok(text("x")));
        assert_eq!(
            evaluated("=IF(TRUE,A1)", CalcValue::empty()),
            Ok(CalcValue::number(0.0))
        );
        // A legacy formula intersects a larger range with its own row (row 5 here).
        assert_eq!(
            evaluated("=A1:A2+1", CalcValue::number(1.0)),
            Ok(CalcValue::error(WorksheetErrorCode::Value))
        );
        assert_eq!(
            evaluated("=A1:A9+1", CalcValue::number(1.0)),
            Ok(CalcValue::number(2.0))
        );
        assert_eq!(
            evaluated("=A1:A2", CalcValue::number(1.0)),
            Ok(CalcValue::error(WorksheetErrorCode::Value))
        );
        assert_eq!(
            evaluated("=SUM(A1:B2)", CalcValue::number(1.5)),
            Ok(CalcValue::number(6.0))
        );
    }

    /// IFERROR's fallback runs only when its value is an error; a value whose evaluation faults
    /// stops the call without running the fallback; a blank value is the formula's 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn iferror_runs_its_fallback_only_on_an_error() {
        let blank = CalcValue::empty();
        let cases: [(&str, &[&str]); 4] = [
            ("=IFERROR(1/0,5)", &["Infix /", "Call IFERROR"]),
            ("=IFERROR(2,1/0)", &["Call IFERROR"]),
            ("=IFERROR(1E-300*1E-10,1/0)", &["Infix *", "Call IFERROR"]),
            ("=IFNA(1/0,1/0)", &["Infix /", "Call IFNA"]),
        ];
        let outcomes = [
            Ok(CalcValue::number(5.0)),
            Ok(CalcValue::number(2.0)),
            evaluated("=1E-300*1E-10", blank.clone()),
            Ok(CalcValue::error(WorksheetErrorCode::Div0)),
        ];
        for ((formula, calls), expected) in cases.into_iter().zip(outcomes) {
            let (outcome, shown) = observed(formula, blank.clone());
            assert_eq!(outcome, expected, "{formula}");
            assert_eq!(shown.calls, calls, "{formula}");
        }
        assert_eq!(
            evaluated("=IFERROR(A1,\"x\")", blank.clone()),
            Ok(CalcValue::number(0.0))
        );
        assert_eq!(
            evaluated("=IFERROR(A1,1)&\"|\"", blank.clone()),
            Ok(text("|"))
        );
        // A legacy formula intersects the range; row 5 lies outside it: #VALUE!, caught.
        assert_eq!(
            evaluated("=IFERROR(A1:A2,1)", blank),
            Ok(CalcValue::number(1.0))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn function_faults_pass_through() {
        // Both previously refused subnormal formulas match Excel 16.0.20625.20142 (dc-1943, dc-ddpgx).
        assert_eq!(
            evaluated(
                "=POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022)",
                CalcValue::empty()
            ),
            Ok(CalcValue::number(f64::from_bits(1)))
        );
        assert_eq!(
            evaluated("=-EXP(-745)", CalcValue::empty()),
            Ok(CalcValue::number(f64::from_bits(1)))
        );
        assert_eq!(
            evaluated("=SIN(EXP(-745))", CalcValue::empty()),
            Ok(CalcValue::number(f64::from_bits(1)))
        );
        // LN takes the computed subnormal as it is: Excel 16.0.20625.20142 gives c0874385446d71c3
        // for LN of the least subnormal (na5 sweep1, dc-vs2xl.5).
        assert_eq!(
            evaluated("=LN(EXP(-745))", CalcValue::empty()),
            Ok(CalcValue::number(f64::from_bits(0xc087_4385_446d_71c3)))
        );
    }

    /// A file's field access `_FV(value, field)` is FIELDVALUE (dc-ifc): #FIELD! for a value that is
    /// no linked data type, as Excel gives it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_field_access_is_fieldvalue() {
        assert_eq!(
            evaluated("=_FV(1,\"Price\")", CalcValue::empty()),
            Ok(CalcValue::error(WorksheetErrorCode::Field))
        );
    }

    /// ROW and COLUMN of several rows or columns in a legacy formula, with Excel's values (dc-b1l,
    /// Excel 16.0.20430 on 2026-10-25): `@` before the call except where an array is taken.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn row_and_column_are_intersected_in_a_legacy_formula() {
        let blank = CalcValue::empty();
        let n = |x: f64| Ok(CalcValue::number(x));
        assert_eq!(evaluated("=ROW(B3:B5)", blank.clone()), n(3.0));
        assert_eq!(evaluated("=SUM(ROW(B3:B5))", blank.clone()), n(3.0));
        assert_eq!(evaluated("=SUMPRODUCT(ROW(B3:B5))", blank.clone()), n(12.0));
        assert_eq!(evaluated("=ROWS(ROW(B3:B5))", blank.clone()), n(3.0));
        assert_eq!(
            evaluated("=MATCH(4,ROW(B3:B5),0)", blank.clone()),
            Ok(CalcValue::error(WorksheetErrorCode::NA))
        );
        assert_eq!(evaluated("=COLUMN(B3:D3)", blank.clone()), n(2.0));
        assert_eq!(evaluated("=SUM(COLUMN(B3:D3))", blank), n(2.0));
    }

    /// The dc_10y Lg!D124 and catalogue dcuar_text!D1293 captures distinguish
    /// range expressions from reference-valued arguments and array-returning calls.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn legacy_n_intersects_range_expressions() {
        let one = CalcValue::number(1.0);
        // This test's formula is in row 5, outside A1:A3. N of a reference still
        // reads its first cell; the multiplication takes the caller's row.
        assert_eq!(evaluated("=N(A1:A3)", one.clone()), Ok(one.clone()));
        assert_eq!(
            evaluated("=N(A1:A3*1)", one.clone()),
            Ok(CalcValue::error(WorksheetErrorCode::Value))
        );
        // A generated array of references continues to lift under N.
        assert_eq!(
            evaluated("=SUM(N(OFFSET(A1,{0;1;2},0)))", one.clone()),
            Ok(CalcValue::number(3.0))
        );
        assert_eq!(
            evaluated("=SUMPRODUCT(N(OFFSET(A1,{0;1;2},0)))", one),
            Ok(CalcValue::number(3.0))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn legacy_filterxml_intersects_its_result_outside_array_places() {
        let blank = CalcValue::empty();
        assert_eq!(
            evaluated(
                "=SUM(FILTERXML(\"<a><b>1</b><b>2</b><b>3</b></a>\",\"//b\"))",
                blank.clone()
            ),
            Ok(CalcValue::number(1.0))
        );
        assert_eq!(
            evaluated(
                "=SUMPRODUCT(FILTERXML(\"<a><b>1</b><b>2</b><b>3</b></a>\",\"//b\"))",
                blank
            ),
            Ok(CalcValue::number(6.0))
        );
    }

    /// Captured proportional-predictor cases: the redundant predictor has a
    /// zero coefficient (one after LOGEST exponentiation) and consumes no degree of freedom.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regression_removes_exactly_proportional_predictors() {
        let blank = CalcValue::empty();
        for (formula, expected) in [
            (
                "=INDEX(LINEST({1;2;4;7},{1,2;2,4;5,10;4,8},TRUE,TRUE),1,2)",
                0.0,
            ),
            (
                "=INDEX(LINEST({1;2;4;7},{1,2;2,4;5,10;4,8},TRUE,TRUE),4,2)",
                2.0,
            ),
            (
                "=INDEX(LOGEST({1;2;4;7},{1,2;2,4;5,10;4,8},TRUE,TRUE),1,2)",
                1.0,
            ),
        ] {
            assert_eq!(
                evaluated(formula, blank.clone()),
                Ok(CalcValue::number(expected)),
                "{formula}"
            );
        }
        // A full-rank neighbouring input must retain the second predictor.
        let neighbour = evaluated(
            "=INDEX(LINEST({1;2;4;7},{1,2;2,4;5,10;4,8.0001},TRUE,TRUE),1,2)",
            blank,
        )
        .expect("the full-rank neighbour computes");
        assert!(
            neighbour
                .as_number()
                .is_some_and(|x| x.is_finite() && x != 0.0)
        );
        // Preserve the existing initial-zero-column policy: centering constant
        // predictors is different from eliminating a nonzero predictor by QR.
        assert_eq!(
            evaluated(
                "=INDEX(LINEST({1;2;4;7},{3,6;3,6;3,6;3,6},TRUE,TRUE),4,2)",
                CalcValue::empty()
            ),
            Ok(CalcValue::number(1.0))
        );
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn suspended_sequence_keeps_prefix_effects_operands_and_one_terminal_report() {
        #[derive(Debug)]
        struct Counting(std::cell::Cell<usize>);
        impl calc_func::UserFunction for Counting {
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                self.0.set(self.0.get() + 1);
                Ok(CalcValue::number(42.0))
            }
        }
        for (formula, expected_calls) in [
            ("=CounterUdf()+SUM(SEQUENCE(10000))+CounterUdf()", 2),
            ("=LET(x,CounterUdf(),x+SUM(SEQUENCE(10000))+x)", 1),
        ] {
            for quantum in [1, 7, 512] {
                let counter = std::rc::Rc::new(Counting(std::cell::Cell::new(0)));
                let mut functions = crate::CallableTable::new();
                functions.register("CounterUdf", counter.clone()).unwrap();
                let anchor = observed_anchor();
                let plan = crate::compile_with_functions(
                    &parse_formula(formula),
                    ReferenceNotation::A1,
                    anchor,
                    &NoSheets,
                    &mut PlanCache::new(),
                    FormulaForm::Dynamic,
                    &functions,
                )
                .unwrap();
                let instance = instantiate(&plan, anchor);
                let mut activation = EvalContinuation::new(&instance, EvalScratch::new());
                let mut reader = Everywhere(CalcValue::empty(), 0);
                let mut shown = Shown::default();
                let mut effects = super::super::UserFunctionEffects::default();
                let mut last = None;
                let mut slices = 0;
                let outcome = loop {
                    slices += 1;
                    assert!(slices < 20000, "bounded SEQUENCE must finish");
                    let step = activation.advance(
                        &mut FormulaEvaluationContext::new(
                            &NumericMode::Fast,
                            &mut reader,
                            None,
                            None,
                            crate::ReadRequest::DEPENDENCY,
                        )
                        .with_functions(&functions)
                        .with_user_function_effects(&mut effects)
                        .observed_by(&mut shown),
                        quantum,
                    );
                    match step {
                        EvalStep::Suspended(progress) => {
                            assert!(shown.outcomes.is_empty());
                            assert!(counter.0.get() <= expected_calls);
                            if progress.completed_elements > 0 {
                                assert_eq!(counter.0.get(), 1, "the prefix runs exactly once");
                                if let Some(previous) = last {
                                    let previous: ContinuationProgress = previous;
                                    assert_eq!(
                                        progress.next_instruction,
                                        previous.next_instruction
                                    );
                                    assert!(
                                        progress.completed_elements > previous.completed_elements
                                    );
                                }
                                last = Some(progress);
                            }
                        }
                        EvalStep::Complete(outcome) => break outcome,
                    }
                };
                assert!(
                    slices > 2 && last.is_some(),
                    "the kernel must actually suspend"
                );
                assert_eq!(outcome, Ok(CalcValue::number(50_005_084.0)));
                assert_eq!(counter.0.get(), expected_calls);
                assert_eq!(effects.calls(), expected_calls);
                assert_eq!(shown.outcomes, vec![outcome]);
                assert_eq!(
                    shown
                        .calls
                        .iter()
                        .filter(|call| call.as_str() == "Call SEQUENCE")
                        .count(),
                    1
                );
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_whole_row_times_a_whole_column_is_refused_and_takes_no_memory() {
        for formula in ["=A:A*1:1", "=IF(A:A,1:1,1)"] {
            let anchor = observed_anchor();
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
            )
            .unwrap();
            let outcome = evaluate(
                EvalFrame::new(&instantiate(&plan, anchor), &mut EvalScratch::new()),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut Everywhere(CalcValue::number(1.0), 0),
                    None,
                    None,
                    crate::ReadRequest::DEPENDENCY,
                ),
            );
            let text = format!("{outcome:?}");
            assert!(text.contains("an array too large for memory"), "{formula}: {text}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sequence_slices_preserve_admission_errors_and_exact_refusals() {
        for formula in [
            "=SEQUENCE(0)",
            "=SEQUENCE(-1)",
            "=SEQUENCE(3,2,7,0.25)",
            "=SUM(SEQUENCE(3))+1",
        ] {
            for mode in [
                NumericMode::Fast,
                NumericMode::Exact(
                    calc_func::value::NumericTargetId::new("test", "test", "test", "test").unwrap(),
                ),
            ] {
                let anchor = observed_anchor();
                let plan = crate::compile_with(
                    &parse_formula(formula),
                    ReferenceNotation::A1,
                    anchor,
                    &NoSheets,
                    &mut PlanCache::new(),
                    FormulaForm::Dynamic,
                )
                .unwrap();
                let instance = instantiate(&plan, anchor);
                let mut reader = Everywhere(CalcValue::empty(), 0);
                let expected = evaluate(
                    EvalFrame::new(&instance, &mut EvalScratch::new()),
                    &mut FormulaEvaluationContext::new(
                        &mode,
                        &mut reader,
                        None,
                        None,
                        crate::ReadRequest::DEPENDENCY,
                    ),
                );
                let mut activation = EvalContinuation::new(&instance, EvalScratch::new());
                let actual = loop {
                    match activation.advance(
                        &mut FormulaEvaluationContext::new(
                            &mode,
                            &mut reader,
                            None,
                            None,
                            crate::ReadRequest::DEPENDENCY,
                        ),
                        1,
                    ) {
                        EvalStep::Suspended(_) => {}
                        EvalStep::Complete(outcome) => break outcome,
                    }
                };
                assert_eq!(actual, expected, "{formula} under {mode:?}");
            }
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn kernel_suspension_preserves_random_occurrences_and_let_reuse() {
        struct Draws(usize);
        impl RandomSource for Draws {
            fn next_unit(&mut self) -> f64 {
                self.0 += 1;
                self.0 as f64 * 0.125
            }
        }
        for (formula, calls) in [
            ("=RAND()+SUM(SEQUENCE(10000))+RAND()", 2),
            ("=LET(r,RAND(),r+SUM(SEQUENCE(10000))+r)", 1),
            ("=LET(r,RAND(),IF(TRUE,r+SUM(SEQUENCE(10000))+r,RAND()))", 1),
            (
                "=LAMBDA(r,IF(TRUE,r+SUM(SEQUENCE(10000))+r,RAND()))(RAND())",
                1,
            ),
        ] {
            let anchor = observed_anchor();
            let plan = crate::compile_with(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut reader = Everywhere(CalcValue::empty(), 0);
            let mut direct = Draws(0);
            let mut direct_shown = Shown::default();
            let expected = evaluate(
                EvalFrame::new(&instance, &mut EvalScratch::new()),
                &mut FormulaEvaluationContext::new(
                    &NumericMode::Fast,
                    &mut reader,
                    None,
                    None,
                    crate::ReadRequest::DEPENDENCY,
                )
                .with_random(&mut direct)
                .observed_by(&mut direct_shown),
            );
            assert_eq!(direct.0, calls);
            let mut sliced = Draws(0);
            let mut sliced_shown = Shown::default();
            let mut activation = EvalContinuation::new(&instance, EvalScratch::new());
            let actual = loop {
                match activation.advance(
                    &mut FormulaEvaluationContext::new(
                        &NumericMode::Fast,
                        &mut reader,
                        None,
                        None,
                        crate::ReadRequest::DEPENDENCY,
                    )
                    .with_random(&mut sliced)
                    .observed_by(&mut sliced_shown),
                    17,
                ) {
                    EvalStep::Suspended(progress) => {
                        if progress.completed_elements > 0 {
                            assert_eq!(sliced.0, 1);
                        }
                    }
                    EvalStep::Complete(outcome) => break outcome,
                }
            };
            assert_eq!(sliced.0, calls);
            assert_eq!(actual, expected, "{formula}");
            assert_eq!(sliced_shown.calls, direct_shown.calls, "{formula}");
            assert_eq!(sliced_shown.outcomes, direct_shown.outcomes, "{formula}");
        }
    }

    /// Every cell holds 5 except `pending`, whose producer is admitted and not yet evaluated
    /// until `ready` is set: it reads as missing and the reader names its producer as pending.
    struct PendingProducer {
        pending: CellKey,
        ready: bool,
    }

    impl ReferenceReader for PendingProducer {
        fn pending_producer(&self, at: CellKey) -> bool {
            at == self.pending && !self.ready
        }

        fn read_denial(&self) -> Option<crate::ReadDenial> {
            None
        }

        fn read_fact(&mut self, _fact: crate::FactRead) {}

        fn spill_extent(&mut self, _: calc_func::value::CellKey) -> crate::reference::SpillExtent {
            crate::reference::SpillExtent::NotModelled
        }

        fn subtotal_exclusions(
            &mut self,
            _: calc_func::value::GridArea,
        ) -> Option<calc_func::SubtotalExclusions> {
            None
        }

        fn read_area(
            &mut self,
            _request: crate::ReadRequest,
            area: GridArea,
            sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
        ) {
            if area.contains(self.pending) && !self.ready {
                let _ = sink(CellRun::Missing(area.cell_count()));
                return;
            }
            let five = CalcValue::number(5.0);
            for _ in 0..area.cell_count() {
                if sink(CellRun::Values(std::slice::from_ref(&five))).is_break() {
                    return;
                }
            }
        }
    }

    /// A read of a cell whose producer is pending suspends the evaluation at the instruction
    /// that read it, with nothing consumed; once the producer is done that instruction runs
    /// again and nothing before it does (docs/architecture/EVALUATOR_SUSPENSION.md). The user
    /// function before the read is entered once and RAND draws once per occurrence, where Excel
    /// 16.0.20527 abandons the formula and enters the earlier calls again (`=Tk("pre",1)+
    /// INDIRECT("B3")+Tk("post",2)` with B3 two producers deep: pre, pre, post), drawing
    /// RAND again; the first attempt's draws are discarded.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pending_producer_suspends_the_reading_instruction_and_keeps_its_prefix() {
        #[derive(Debug)]
        struct Counting(std::cell::Cell<usize>);
        impl calc_func::UserFunction for Counting {
            fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
                self.0.set(self.0.get() + 1);
                Ok(CalcValue::number(42.0))
            }
        }
        struct Draws(usize);
        impl RandomSource for Draws {
            fn next_unit(&mut self) -> f64 {
                self.0 += 1;
                0.25
            }
        }
        // Formula, user calls before the wait, user calls in all, draws in all, result.
        for (formula, before, calls, draws, result) in [
            ("=CounterUdf()+B3+CounterUdf()", 1, 2, 0, 89.0),
            ("=SUM(CounterUdf(),B3,CounterUdf())", 2, 2, 0, 89.0),
            ("=IF(CounterUdf()>0,B3,0)+CounterUdf()", 2, 2, 0, 47.0),
            ("=LET(x,CounterUdf(),x+B3+CounterUdf())", 1, 2, 0, 89.0),
            ("=LET(f,SUM,f(CounterUdf(),B3)+CounterUdf())", 1, 2, 0, 89.0),
            ("=B3-CounterUdf()", 1, 1, 0, -37.0),
            ("=RAND()+B3+RAND()", 0, 0, 2, 5.5),
        ] {
            let counter = std::rc::Rc::new(Counting(std::cell::Cell::new(0)));
            let mut functions = crate::CallableTable::new();
            functions.register("CounterUdf", counter.clone()).unwrap();
            let anchor = observed_anchor();
            let pending = CellKey::new(anchor.cell().sheet(), 3, 2).unwrap();
            let plan = crate::compile_with_functions(
                &parse_formula(formula),
                ReferenceNotation::A1,
                anchor,
                &NoSheets,
                &mut PlanCache::new(),
                FormulaForm::Dynamic,
                &functions,
            )
            .unwrap();
            let instance = instantiate(&plan, anchor);
            let mut activation = EvalContinuation::new(&instance, EvalScratch::new());
            let mut reader = PendingProducer {
                pending,
                ready: false,
            };
            let mut effects = super::super::UserFunctionEffects::default();
            let mut random = Draws(0);
            let mut shown = Shown::default();
            let advance = |activation: &mut EvalContinuation,
                           reader: &mut PendingProducer,
                           effects: &mut super::super::UserFunctionEffects,
                           random: &mut Draws,
                           shown: &mut Shown| {
                activation.advance(
                    &mut FormulaEvaluationContext::new(
                        &NumericMode::Fast,
                        reader,
                        None,
                        None,
                        crate::ReadRequest::DEPENDENCY,
                    )
                    .with_functions(&functions)
                    .with_user_function_effects(effects)
                    .with_random(random)
                    .observed_by(shown),
                    usize::MAX,
                )
            };
            let step = advance(
                &mut activation,
                &mut reader,
                &mut effects,
                &mut random,
                &mut shown,
            );
            assert!(
                matches!(step, EvalStep::Suspended(_)),
                "{formula}: {step:?}"
            );
            assert_eq!(activation.waiting_input(), Some(pending), "{formula}");
            assert_eq!(counter.0.get(), before, "{formula}: calls before the wait");
            assert!(
                shown.outcomes.is_empty(),
                "{formula}: no outcome before the wait"
            );
            reader.ready = true;
            let step = advance(
                &mut activation,
                &mut reader,
                &mut effects,
                &mut random,
                &mut shown,
            );
            let EvalStep::Complete(outcome) = step else {
                panic!("{formula}: the producer is done, yet {step:?}");
            };
            assert_eq!(outcome, Ok(CalcValue::number(result)), "{formula}");
            assert_eq!(counter.0.get(), calls, "{formula}: calls in all");
            assert_eq!(effects.calls(), calls, "{formula}: recorded calls");
            assert_eq!(random.0, draws, "{formula}: draws");
            assert_eq!(shown.outcomes.len(), 1, "{formula}: one outcome");
        }
    }

    mod retry;
    mod trace;
}

struct UserCallContext<'b, 'a, 'r> {
    callable: crate::CallableHandle,
    provisional_arguments: &'b [GridArea],
    reevaluation: Option<calc_func::UserReevaluationReason>,
    async_result: Option<(u64, CalcValue)>,
    cached: bool,
    run: &'b mut Run<'a, 'r>,
    fault: Option<EvalFault>,
    frame: Option<calc_func::UserInvocationFrame>,
}

impl UserCallContext<'_, '_, '_> {
    /// The status 64 read (answer 13 B.5): a valid reference whose producer is admitted in this
    /// command but not yet calculated is `Pending`. The read requests the unwind, records the
    /// cell for the call's return and stores no fault, so the formula is evaluated again after
    /// the producer instead of becoming a refusal. Every other failure is the ordinary fault.
    fn read_uncalced(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<calc_func::ReferenceRead, String> {
        match self.run.reader.values_of(reference) {
            Ok(value) => Ok(calc_func::ReferenceRead::Value(value)),
            Err(EvalFault::MissingInput { cell })
                if self.run.user_function_effects.is_some()
                    && self.run.reader.pending_producer(cell) =>
            {
                calc_func::UserFunctionContext::request_reevaluation(
                    self,
                    calc_func::UserReevaluationReason::XllUncalcedUnwind,
                )?;
                let effects = self.run.user_function_effects.as_deref_mut().unwrap();
                effects.unwound.get_or_insert(cell);
                Ok(calc_func::ReferenceRead::Pending)
            }
            Err(fault) => {
                let text = format!("{fault:?}");
                self.fault.get_or_insert(fault);
                Err(text)
            }
        }
    }
}

impl calc_func::UserFunctionContext for UserCallContext<'_, '_, '_> {
    fn user_view(&self) -> Option<calc_func::UserView> {
        self.run.user_view.clone()
    }
    fn callable_identity(&self) -> Option<calc_func::UserCallableIdentity> {
        Some(self.callable)
    }
    fn rtd_value(
        &mut self,
        topic: &calc_func::TopicKey,
        lease: calc_func::RtdLease,
    ) -> Result<Option<calc_func::RtdEntry>, String> {
        let Some(inputs) = self.run.external_inputs else {
            return Err(self.refuse_by("RTD input without an admitted input view", "dc-hsa5.4"));
        };
        // The cut holds one entry per topic, of its latest incarnation. A read of another lease
        // finds nothing: its value belongs to a connection this read did not ask for.
        let entry = inputs.get(topic).filter(|entry| entry.lease == lease);
        if let Some(effects) = self.run.user_function_effects.as_deref_mut() {
            let read = calc_func::RtdRead {
                topic: topic.clone(),
                lease,
                sequence: entry.as_ref().map_or(0, |entry| entry.sequence),
            };
            if !effects.external_inputs.contains(&read) {
                effects.external_inputs.push(read);
            }
        }
        Ok(entry)
    }

    fn read_topic(
        &mut self,
        topic: &calc_func::TopicKey,
        declared: bool,
    ) -> Result<calc_func::RtdTopicRead, String> {
        use crate::rtd::RtdReadError;
        let caller = self.caller();
        let Some(caller) = caller else {
            return Err(self.refuse_by("RTD read without a worksheet caller", "dc-snz.23"));
        };
        let read = crate::rtd::read_topic(
            self.run.external_inputs,
            self.run.rtd_connector,
            topic,
            caller,
            declared,
        );
        let (seen, read) = match read {
            Ok(done) => done,
            Err(RtdReadError::NoCut) => {
                return Err(self.refuse_by("RTD input without an admitted input view", "dc-hsa5.4"));
            }
            Err(RtdReadError::NoConnector) => {
                return Err(self.refuse_by("RTD without an owner connector", "dc-snz.23"));
            }
            Err(RtdReadError::Connect(why)) => {
                return Err(format!("{}{why}", calc_func::RTD_CONNECT_FAILED));
            }
        };
        if let Some(effects) = self.run.user_function_effects.as_deref_mut()
            && !effects.external_inputs.contains(&read)
        {
            effects.external_inputs.push(read);
        }
        Ok(seen)
    }

    fn request_reevaluation(
        &mut self,
        reason: calc_func::UserReevaluationReason,
    ) -> Result<(), String> {
        if self.reevaluation != Some(reason) || self.run.user_function_effects.is_none() {
            return Err(self.refuse_by(
                "a reevaluation reason not authorized by this registration",
                "dc-hsa5.4",
            ));
        }
        self.run
            .user_function_effects
            .as_deref_mut()
            .unwrap()
            .reevaluation = Some(reason);
        Ok(())
    }
    fn call_user_function(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, String> {
        if self.run.user_function_effects.is_none() {
            return Err(
                self.refuse_by("nested user callbacks without an effect owner", "dc-hsa5.4")
            );
        }
        let binding = self
            .run
            .functions
            .and_then(|functions| functions.bind(None, name));
        if let Some(effects) = self.run.user_function_effects.as_deref_mut() {
            let proof = crate::CallableBindingProof {
                provider: None,
                name: name.into(),
                bound: binding,
                non_function: self.run.functions.is_some_and(|f| f.is_non_function(name)),
            };
            if !effects.callable_reads.contains(&proof) {
                effects.callable_reads.push(proof);
            }
        }
        let base = self.run.stack.len();
        self.run.stack.extend_from_slice(arguments);
        let parent = std::mem::replace(&mut self.run.invocation, self.frame.clone());
        let result = self.run.user_call_slice(
            name,
            binding,
            arguments.len(),
            u32::MAX as usize,
            &mut None,
            usize::MAX,
        );
        self.run.invocation = parent;
        let result = match result {
            Ok(true) => Ok(self
                .run
                .stack
                .pop()
                .expect("a completed callback leaves its result")),
            Ok(false) => Err(not_modelled_by(
                "a nested user callback requiring an owning continuation",
                "dc-hsa5.4",
            )),
            Err(fault) => Err(fault),
        };
        self.run.stack.truncate(base);
        result.map_err(|fault| {
            let text = format!("{fault:?}");
            self.fault.get_or_insert(fault);
            text
        })
    }

    fn take_async_result(&mut self, request: u64) -> Option<CalcValue> {
        if self
            .async_result
            .as_ref()
            .is_some_and(|(r, _)| *r == request)
        {
            self.async_result.take().map(|(_, value)| value)
        } else {
            None
        }
    }
    fn invocation(&self) -> Option<&calc_func::UserInvocationFrame> {
        self.frame.as_ref()
    }
    fn caller(&self) -> Option<CellKey> {
        self.run.reader.caller()
    }
    fn environment(&self) -> Option<calc_func::locale::CalcEnvironment> {
        self.run.reader.environment()
    }
    fn sheet_name(&mut self, sheet: calc_func::value::SheetId) -> Result<String, String> {
        use calc_func::HostFacts;
        let mut host = ReaderHost {
            shared: self.run.reader,
        };
        match host.sheet_name(sheet) {
            Some(name) => Ok(name),
            None => Err(self.refuse("sheet names without an admitted metadata view")),
        }
    }
    fn reference_qualifier(&mut self, sheet: calc_func::value::SheetId) -> Result<String, String> {
        use calc_func::HostFacts;
        // Cache observations pin values separately. Names use the command's pinned model
        // and OnChange metadata receipts, so a clean F9 does not repeat this UDF.
        let mut host = ReaderHost {
            shared: self.run.reader,
        };
        if host.is_external_sheet(sheet) {
            return Err(self.refuse("external workbook reference names"));
        }
        let names = host.sheet_name(sheet).zip(host.workbook_name());
        match names {
            Some((sheet, book)) => Ok(crate::reference::format_workbook_sheet_qualifier(
                &book, &sheet,
            )),
            None => Err(self.refuse("reference names without an admitted metadata view")),
        }
    }
    fn retain_reference(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<calc_func::StoredReference, calc_func::ReferenceHandleError> {
        self.run.reference_handles.map_or_else(
            || Ok(calc_func::StoredReference::Inline(reference.clone())),
            |handles| handles.retain(reference),
        )
    }
    fn resolve_reference(
        &mut self,
        reference: &calc_func::StoredReference,
    ) -> Result<ReferenceLike, calc_func::ReferenceHandleError> {
        match self.run.reference_handles {
            Some(handles) => handles.resolve(reference),
            None => match reference {
                calc_func::StoredReference::Inline(reference) => Ok(reference.clone()),
                _ => Err(calc_func::ReferenceHandleError::ForeignWorkbook),
            },
        }
    }

    fn set_volatile(&mut self, volatile: bool) {
        if let Some(effects) = self.run.user_function_effects.as_deref_mut() {
            effects.volatility = super::UdfVolatility::Set(volatile);
            effects.volatility_from_name = false;
        }
    }

    fn refuse(&mut self, reason: &'static str) -> String {
        let fault = not_modelled_by(reason, "dc-snz");
        let text = format!("{fault:?}");
        self.fault.get_or_insert(fault);
        text
    }

    fn refuse_by(&mut self, reason: &'static str, owner: &'static str) -> String {
        let fault = not_modelled_by(reason, owner);
        let text = format!("{fault:?}");
        self.fault.get_or_insert(fault);
        text
    }

    fn argument_values_of(&mut self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        match self.run.reader.values_of(reference) {
            Ok(value) => Ok(value),
            Err(EvalFault::MissingInput { cell })
                if self.reevaluation
                    == Some(calc_func::UserReevaluationReason::ProvisionalArguments)
                    && self.run.reader.pending_producer(cell) =>
            {
                self.request_reevaluation(calc_func::UserReevaluationReason::ProvisionalArguments)?;
                Ok(CalcValue::empty())
            }
            Err(fault) => {
                let text = format!("{fault:?}");
                self.fault.get_or_insert(fault);
                Err(text)
            }
        }
    }
    fn read_reference(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<calc_func::ReferenceRead, String> {
        if self.cached
            || self.reevaluation != Some(calc_func::UserReevaluationReason::XllUncalcedUnwind)
        {
            return self
                .values_of(reference)
                .map(calc_func::ReferenceRead::Value);
        }
        self.read_uncalced(reference)
    }
    fn read_argument(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<calc_func::ReferenceRead, String> {
        if self.reevaluation != Some(calc_func::UserReevaluationReason::XllUncalcedUnwind) {
            return self
                .argument_values_of(reference)
                .map(calc_func::ReferenceRead::Value);
        }
        self.read_uncalced(reference)
    }
    fn values_of(&mut self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        match (if self.cached {
            self.run.observation_reader.unwrap_or(self.run.reader)
        } else {
            self.run.reader
        })
        .values_of(reference)
        {
            Ok(value) => {
                // A failed cached read stays a fault; only an actual successful observation
                // can request a second semantic entry around an admitted producer.
                if self.cached
                    && self.reevaluation
                        == Some(calc_func::UserReevaluationReason::ProvisionalArguments)
                {
                    let explicit = reference.areas().iter().all(|read| {
                        self.provisional_arguments.iter().any(|argument| {
                            argument.contains(read.first()) && argument.contains(read.last())
                        })
                    });
                    let pending = if explicit {
                        self.run.reader.provisional_argument_pending(reference)
                    } else {
                        self.run.reader.provisional_observation_pending(reference)
                    };
                    if pending {
                        self.request_reevaluation(
                            calc_func::UserReevaluationReason::ProvisionalArguments,
                        )?;
                    }
                }
                Ok(value)
            }
            Err(fault) => {
                let text = format!("{fault:?}");
                self.fault.get_or_insert(fault);
                Err(text)
            }
        }
    }

    fn worksheet_function(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, String> {
        self.worksheet_function_for(name, arguments, "dc-snz")
    }

    fn evaluate_constant_expression(
        &mut self,
        expression: &str,
        owner: &'static str,
    ) -> Result<CalcValue, String> {
        let Some(catalog) = self.run.catalog else {
            return Err(self.refuse_by("expression evaluation without a workbook catalogue", owner));
        };
        let anchor = self.run.instance.anchor;
        let expression = expression.trim();
        let text = if expression.starts_with('=') {
            expression.to_owned()
        } else {
            format!("={expression}")
        };
        let tree = crate::parse_formula(&text);
        let mut cache = super::PlanCache::new();
        let compiled = match self.run.functions {
            Some(functions) => super::compile_with_functions(
                &tree,
                ReferenceNotation::A1,
                anchor,
                catalog,
                &mut cache,
                FormulaForm::Dynamic,
                functions,
            ),
            None => super::compile_with(
                &tree,
                ReferenceNotation::A1,
                anchor,
                catalog,
                &mut cache,
                FormulaForm::Dynamic,
            ),
        };
        let plan = compiled
            .map_err(|_| self.refuse_by("expression rejected by the formula compiler", owner))?;
        // A dynamically compiled name needs its own binding certificate. Refuse
        // those forms until the callback contract can retain that evidence.
        // Constant expressions still use the ordinary parser, instructions,
        // numeric services, kernel calls and observer of this invocation.
        if !plan.references.is_empty()
            || plan.reads_external_links()
            || !plan.name_bindings.is_empty()
            || plan.has_user_calls()
            || plan.volatile()
            || plan.blocks.iter().flatten().any(|i| match i {
                Instruction::Name(_) => true,
                Instruction::Function(target) => target.0.traits().volatile,
                _ => false,
            })
        {
            return Err(self.refuse_by(
                "EVALUATE with references, names, user calls or volatile functions",
                owner,
            ));
        }
        let instance = super::instantiate(&plan, anchor);
        let mut scratch = super::EvalScratch::new();
        let element_read = Cell::new(false);
        let mut child = Run {
            criterion: self.run.criterion,
            float_status: self.run.float_status,
            one_values: self.run.one_values,
            held: None,
            element_read: &element_read,
            current_name: self.run.current_name.clone(),
            name_blocks: self.run.name_blocks.clone(),
            instance: &instance,
            stack: &mut scratch.stack,
            calls: &mut scratch.calls,
            locals: &mut scratch.locals,
            arguments: &mut scratch.arguments,
            base: 0,
            depth: self.run.depth + 1,
            budget: self.run.budget,
            block_base: 0,
            numeric: self.run.numeric,
            reader: self.run.reader,
            random: self.run.random,
            week: self.run.week,
            catalog: self.run.catalog,
            functions: self.run.functions,
            read_policy: self.run.read_policy,
            invocation: self.frame.clone(),
            external_inputs: self.run.external_inputs,
            rtd_connector: self.run.rtd_connector,
            user_view: self.run.user_view.clone(),
            reference_handles: self.run.reference_handles,
            observation_reader: self.run.observation_reader,
            function_diagnostics: self.run.function_diagnostics.as_deref_mut(),
            user_function_effects: self.run.user_function_effects.as_deref_mut(),
            conditional: None,
            observer: match self.run.observer.as_mut() {
                Some(observer) => Some(&mut **observer),
                None => None,
            },
        };
        let mut remaining = usize::MAX;
        let result = child.block_slice(0, &mut BlockCursor::default(), &mut remaining);
        let result = match result {
            Ok(Some(value)) => {
                // A closure, including one inside an array, names this temporary
                // plan. No such handle may outlive the expression invocation.
                let mut pending = vec![&value];
                let mut callable = false;
                while let Some(cell) = pending.pop() {
                    if cell.callable_value().is_some() {
                        callable = true;
                        break;
                    }
                    if let Some(array) = cell.as_array() {
                        pending.extend(array.iter_row_major());
                    }
                }
                if callable {
                    Err(not_modelled_by(
                        "a callable returned by an expression callback",
                        owner,
                    ))
                } else {
                    Ok(value)
                }
            }
            Ok(None) => Err(not_modelled_by(
                "an expression callback requiring a continuation",
                owner,
            )),
            Err(fault) => Err(fault),
        };
        result.map_err(|fault| {
            let text = format!("{fault:?}");
            self.fault.get_or_insert(fault);
            text
        })
    }

    fn worksheet_function_for(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
        owner: &'static str,
    ) -> Result<CalcValue, String> {
        let target = calc_func::catalogue()
            .resolve_surface(calc_func::Notation::Call, &name.to_ascii_uppercase())
            .map_err(|_| self.refuse_by("an unknown worksheet callback", owner))?;
        // A VBA method call has no enclosing formula's implicit intersection or lifting.
        // Scalar positions accept a scalar or one cell; broader array behavior needs its own
        // measured host contract rather than silently borrowing the formula's rules.
        let previous = self.run.reader;
        self.run.reader = if self.cached {
            self.run.observation_reader.unwrap_or(previous)
        } else {
            previous
        };
        let result = (|| {
            let arguments = arguments
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    if target.parameter_class(index) == Some(ParameterClass::Value) {
                        if value.as_array().is_some() {
                            return Err(not_modelled_by(
                                "an array in a scalar worksheet callback position",
                                owner,
                            ));
                        }
                        self.run.admit_value(value.clone(), Admission::Refuse)
                    } else {
                        Ok(value.clone())
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.run.eager(Target(target), &arguments, false)
        })();
        self.run.reader = previous;
        match result {
            Ok(value) => Ok(value),
            Err(fault) => {
                let text = format!("{fault:?}");
                self.fault.get_or_insert(fault);
                Err(text)
            }
        }
    }
}
