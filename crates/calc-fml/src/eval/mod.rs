//! Compiled plans and their evaluation.
//!
//! [`compile`] lowers a parsed formula into a [`CompiledPlan`]: immutable instructions in which
//! every reference is the anchor-free [`ReferenceOperand`] that [`crate::bind_references`] gives
//! it, and every operator and function is a calc-func catalogue target. A plan is therefore the
//! formula's normal form, the same value for a formula and its copies, and the caller-owned
//! [`PlanCache`] hands out one shared `Arc<CompiledPlan>` per normal form: `=SUM(A1:A3)*2` entered
//! in C10 and `=SUM(A2:A4)*2` entered in C11 share one plan.
//!
//! [`instantiate`] places a plan's references at an anchor, giving a [`FormulaInstance`].
//! [`evaluate`] runs an instance in an [`EvalFrame`], the mutable state of that one evaluation
//! (its operand stack and call scratch, held in the caller's reusable [`EvalScratch`]). Nothing
//! of an evaluation is written into the plan, so any number of instances and frames share it.
//!
//! Every built-in operator and function runs through `calc_func::invoke`. User functions run
//! through `crate::CallableTable`, which the host supplies independently of any VBA engine. Every value a formula reads
//! comes from the caller's [`crate::ReferenceReader`], which is also the `calc_func::CellReader` the
//! kernels read reference arguments through (see the `cells` module). A function whose catalogue
//! entry is lazy (IF, IFERROR, IFNA) asks for its arguments itself, and only the arguments it asks
//! for run.
//!
//! Evaluation does not compile: [`evaluate`] receives no formula text, syntax tree or catalogue.
//!
//! A caller may attach an [`EvaluationObserver`] to the services ([`FormulaEvaluationContext::observed_by`]):
//! the evaluator itself shows it each catalogue call it runs ([`ExecutedCall`], marked when compile
//! inserted the call), each reference it resolved from text as it ran ([`ResolvedReference`]) and
//! the outcome it returns ([`EvaluationReport`]), so what the observer records comes from the
//! evaluation, not from a caller's account of it. None has a public constructor: a caller can pass
//! on what it is shown, but cannot make it.
//!
//! INDIRECT's text is bound to a reference as the call runs, in the formula's workbook context:
//! the sheets of the [`crate::ReferenceCatalog`] the caller gives the services
//! ([`FormulaEvaluationContext::with_catalog`]) and the instance's anchor. Without a catalogue, calc-func
//! refuses the call as not modelled.

mod allows;
mod builtins;
pub(crate) use builtins::is_builtin;
mod cells;
mod closure;
mod compile;
mod entry;
mod legacy;
mod lift;
mod numbers;
mod slopes;
mod plain;
mod reading;
mod refops;
mod run;

pub use allows::Why;
pub use slopes::{LocalSlopes, Part, SlopeSource, SumOf, Total, Warning};
pub use compile::{
    CompileError, Gap, NameAnalysis, analyze_loaded_names, compile, compile_loaded,
    compile_loaded_with, compile_loaded_with_bindings, compile_loaded_with_functions, compile_with,
    compile_loaded_traced_with_bindings, compile_traced, compile_traced_with_bindings, compile_with_functions,
};
/// The spelling a named call resolves by in the catalogue; the editor assistance resolves by it too.
pub(crate) use compile::{BindingCall, binding_call, declared_spelling, file_unprefixed, own_workbook_name, parameter_key, without_prefix};
pub(crate) use reading::{Names, names};
pub(crate) use entry::MAX_ENTRY_NUMBER_DISPLAY_LEN;
pub use entry::{
    EntryRejection, GrammarRule, Rejection, canonicalize_entry_numbers, check_entry, check_entry_in, entry_notation, without_signed_zeros,
    literal_forced_calls, saved_forced_calls,
};
pub use legacy::{
    display_legacy_formula, display_saved_reference_operators, explicit_legacy_intersections, name_shows_intersection,
    with_lambda_intersections, without_lambda_intersections,
};
pub use run::{
    ContinuationProgress, EvalContinuation, EvalFault, EvalStep, EXCEL_CALL_DEPTH, MAX_CALL_DEPTH, call_depth_limit,
    evaluate, set_call_depth_limit,
};

use crate::reference::{ExternalOperand, FormulaAnchor, PlacementError, ReferenceOperand};
use calc_func::value::{
    ArrayShape, CalcArray, CalcValue, ExcelText, GridArea, NumericMode, ReferenceLike,
    WorksheetErrorCode,
};
use calc_func::{FunctionCallScratch, FunctionCallTarget};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hash, Hasher};
use std::sync::{Arc, Weak};

/// A compiled formula: immutable instructions over anchor-free reference operands. Two formulas
/// with the same normal form (the same structure, literals, functions and operands) compile to
/// equal plans, which a [`PlanCache`] shares as one allocation.
///
/// Block 0 is the formula. Each further block is one argument of a lazy call, which runs only
/// when the called function asks for that argument. A block's instructions run in order on an
/// operand stack, except those a guard skips, and leave exactly one value.
//
// The instructions are numbered by their position in their block, so a later map from an
// instruction to its source span can be kept beside the plan without changing it; none exists
// yet. An [`EvaluationObserver`] is shown each executed call, with whether compile inserted it.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct CompiledPlan {
    blocks: Box<[Box<[Instruction]>]>,
    references: Box<[ReferenceOperand]>,
    /// Whether each reference is placed with its relative offsets wrapping around the grid's
    /// edge ([`ReferenceOperand::instantiate_wrapped`]): a defined name's references.
    wrapped: Box<[bool]>,
    /// The references to other workbooks, which read the values the workbook's links cache
    /// (dc-ylr).
    externals: Box<[ExternalOperand]>,
    form: FormulaForm,
    /// The blocks that read an array held in a cell of an array as the array it is
    /// ([`Self::reads_whole`]); empty where the formula names no function whose cells can hold one, nor INDEX, AGGREGATE or MATCH.
    whole: Box<[bool]>,
    indirect_spill_anchor: bool,
    /// Whether single cells that hold ordinary numbers are all an evaluation needs
    /// ([`FormulaInstance::over_ordinary_numbers`]).
    over_numbers: bool,
    /// Whether single cells that hold plain values are all the formula needs
    /// ([`FormulaInstance::over_plain_values`]).
    over_plain: bool,
    /// What [`CompiledPlan::has_user_calls`] answers: it is asked several times at each calculation.
    user_calls: bool,
    name_bindings: Box<[crate::reference::NameBindingProof]>,
    callable_bindings: Box<[crate::CallableBindingProof]>,
    /// The C API add-ins' functions that the formula names bare: the register ID and the block that calls the function
    /// with what its frame holds ([`FRAME_ARGUMENTS`]).
    registered: Box<[(u64, usize)]>,
    /// The blocks `[first, end)` of each defined name's body, a nested name's inside its user's.
    name_ranges: Box<[(usize, usize)]>,
    /// The source span of each node that pushes a value, by the instruction that completes it,
    /// sorted by `(block, at)`; empty unless compiled by [`compile_traced`] (dc-wupc4).
    trace: Box<[TraceMark]>,
}

/// A node of the formula text and the instruction whose completion is the node's value
/// (dc-wupc4). Several nodes can share one instruction (`(1+2)` and `1+2`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TraceMark {
    block: usize,
    at: usize,
    span: crate::syntax::TextSpan,
    kind: crate::syntax::SyntaxKind,
    binding: Option<String>,
}

/// A node of the formula a traced plan evaluates, as [`CompiledPlan::traced_nodes`] lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracedNode {
    span: crate::syntax::TextSpan,
    kind: crate::syntax::SyntaxKind,
}

impl TracedNode {
    /// The node's text range, in UTF-16 code units.
    pub fn span(self) -> crate::syntax::TextSpan {
        self.span
    }

    /// The node's syntax kind.
    pub fn kind(self) -> crate::syntax::SyntaxKind {
        self.kind
    }
}

/// A node the evaluator evaluated, as [`EvaluationObserver::evaluated`] is shown it.
#[derive(Clone, Copy, Debug)]
pub struct EvaluatedNode<'e> {
    span: crate::syntax::TextSpan,
    kind: crate::syntax::SyntaxKind,
    binding: Option<&'e str>,
    value: &'e CalcValue,
}

impl<'e> EvaluatedNode<'e> {
    /// The node's text range, in UTF-16 code units.
    pub fn span(&self) -> crate::syntax::TextSpan {
        self.span
    }

    /// The node's syntax kind.
    pub fn kind(&self) -> crate::syntax::SyntaxKind {
        self.kind
    }

    /// The LET name, as written, the node's value was stored under, when it is a LET value.
    pub fn binding(&self) -> Option<&'e str> {
        self.binding
    }

    /// The value the node produced, as the evaluator held it (a reference stays a reference).
    pub fn value(&self) -> &'e CalcValue {
        self.value
    }
}

pub use calc_syntax::FormulaForm;

/// Whether `block` calls a function, or hands one on, for which `which` is true.
fn calls(block: &[Instruction], which: impl Fn(&Target) -> bool) -> bool {
    block.iter().any(|instruction| match instruction {
        Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } | Instruction::Function(target) => {
            which(target)
        }
        _ => false,
    })
}

impl CompiledPlan {
    /// The nodes a plan compiled by [`compile_traced`] shows [`EvaluationObserver::evaluated`] when
    /// they run: a node never shown after an evaluation was skipped (the untaken branch of IF).
    /// Empty for a plan compiled any other way.
    pub fn traced_nodes(&self) -> impl Iterator<Item = TracedNode> + '_ {
        self.trace.iter().map(|mark| TracedNode {
            span: mark.span,
            kind: mark.kind,
        })
    }

    /// The marks of instruction `at` of block `block`.
    pub(crate) fn marks_at(&self, block: usize, at: usize) -> &[TraceMark] {
        let first = self.trace.partition_point(|mark| (mark.block, mark.at) < (block, at));
        let len = self.trace[first..]
            .iter()
            .take_while(|mark| (mark.block, mark.at) == (block, at))
            .count();
        &self.trace[first..first + len]
    }

    /// Static preconditions only: this neither evaluates a name nor authorizes value reuse.
    /// A body is identified by this owning plan and its block, never by NameId alone.
    pub fn name_memo_candidates(self: &Arc<Self>) -> Vec<NameMemoCandidate> {
        let mut seen = HashSet::new();
        self.blocks
            .iter()
            .flatten()
            .filter_map(|instruction| {
                let Instruction::Name(target) = instruction else {
                    return None;
                };
                let name = target.binding?.id;
                seen.insert((name, target.block))
                    .then(|| NameMemoCandidate {
                        plan: Arc::clone(self),
                        name,
                        body: target.block,
                        eligibility: self.name_memo_eligibility(target.block),
                    })
            })
            .collect()
    }

    fn name_memo_eligibility(&self, root: usize) -> NameMemoEligibility {
        use NameMemoBlocker as B;
        let mut pending = vec![(root, false)];
        let mut active = HashSet::new();
        let mut complete = HashSet::new();
        let mut cell_reads = false;
        while let Some((block, leaving)) = pending.pop() {
            if leaving {
                active.remove(&block);
                complete.insert(block);
                continue;
            }
            if complete.contains(&block) {
                continue;
            }
            if !active.insert(block) {
                return NameMemoEligibility::Ineligible(B::RecursiveDefinition);
            }
            pending.push((block, true));
            for instruction in &self.blocks[block] {
                let blocker = match instruction {
                    Instruction::Name(target) => {
                        pending.push((target.block, false));
                        None
                    }
                    Instruction::Reference(_)
                    | Instruction::Reference3D { .. }
                    | Instruction::Spill => {
                        cell_reads = true;
                        None
                    }
                    Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } => {
                        if target.0.traits().volatile {
                            Some(B::Volatile)
                        } else if target.0.notation() == calc_func::Notation::Call {
                            // Catalogue calls have no complete facility classification yet.
                            Some(B::UnclassifiedFunction)
                        } else {
                            if let Instruction::LazyCall {
                                first_block, argc, ..
                            } = instruction
                            {
                                pending
                                    .extend((*first_block..first_block + argc).map(|b| (b, false)));
                            }
                            None
                        }
                    }
                    Instruction::UserCall { .. } => Some(B::UserFunction),
                    Instruction::External(_) => Some(B::ExternalInput),
                    Instruction::Lambda { .. }
                    | Instruction::Invoke { .. }
                    | Instruction::Function(_) => Some(B::CallableValue),
                    Instruction::Local(_) | Instruction::Store(_) => Some(B::LocalEnvironment),
                    Instruction::Literal(_)
                    | Instruction::Omitted
                    | Instruction::Range
                    | Instruction::Intersect
                    | Instruction::Union(_)
                    | Instruction::Implicit
                    | Instruction::ThisRow
                    | Instruction::ImplicitReference
                    | Instruction::ImplicitName
                    | Instruction::ImplicitOffset
                    | Instruction::WholeReference
                    | Instruction::KeepReferences
                    | Instruction::ImplicitResult
                    | Instruction::HandOn
                    | Instruction::FormulaTextSource { .. }
                    | Instruction::Copy(_)
                    | Instruction::NearZeroGuard { .. }
                    | Instruction::NearZeroCheck => None,
                };
                if let Some(reason) = blocker {
                    return NameMemoEligibility::Ineligible(reason);
                }
            }
        }
        NameMemoEligibility::RequiresReadCertificate { cell_reads }
    }

    /// Returns the callable namespace probes retained when compiling the plan.
    pub fn callable_bindings(&self) -> &[crate::CallableBindingProof] {
        &self.callable_bindings
    }

    /// The block that calls the add-in's function whose register ID `callee` is.
    fn registered_call(&self, callee: &CalcValue) -> Option<usize> {
        if self.registered.is_empty() || callee.callable_value().is_some() {
            return None;
        }
        let number = callee.as_number()?;
        self.registered.iter().find(|(id, _)| *id as f64 == number).map(|(_, block)| *block)
    }
    /// Returns the defined-name namespace probes retained when compiling the plan.
    pub fn name_bindings(&self) -> &[crate::reference::NameBindingProof] {
        &self.name_bindings
    }

    /// Conservative effect boundary for pure-result reuse. A user function in any branch
    /// keeps the whole formula out of that path until callable capabilities are modeled.
    pub fn has_user_calls(&self) -> bool {
        self.user_calls
    }

    /// Whether the plan may call a D function, whose criteria are formulas compiled as it runs.
    pub fn runs_criteria(&self) -> bool {
        self.calls().chain(self.function_values()).any(FunctionCallTarget::runs_criteria)
    }

    /// A conservative permission for independent scalar cells. Every user call,
    /// including calls in unselected branches, must have a checked binding.
    pub fn parallel_call_limit(&self, functions: &crate::CallableBindings) -> Option<usize> {
        if self.callable_bindings.is_empty() {
            return None;
        }
        if self.volatile() {
            return None;
        }
        let mut limit = None;
        for instruction in self.blocks.iter().flatten() {
            if let Instruction::UserCall { binding, .. } = instruction {
                let next = functions.max_parallel_calls((*binding)?);
                if next <= 1 {
                    return None;
                }
                limit = Some(limit.map_or(next, |held: usize| held.min(next)));
            }
        }
        limit
    }

    /// Whether the plan calls user functions, and other cells may calculate while any of them
    /// waits ([`crate::CallableBindings::allows_concurrent_async`]).
    pub fn allows_concurrent_async(&self, functions: &crate::CallableBindings) -> bool {
        let mut found = false;
        for instruction in self.blocks.iter().flatten() {
            if let Instruction::UserCall { binding, .. } = instruction {
                found = true;
                if !binding.is_some_and(|binding| functions.allows_concurrent_async(binding)) {
                    return false;
                }
            }
        }
        found
    }

    /// Every callback in this plan uses the cached observation boundary. This does not
    /// declare callbacks pure or allow their invocation order to be interchanged.
    pub fn only_cached_user_calls(&self, bindings: &crate::CallableBindings) -> bool {
        let mut found = false;
        for instruction in self.blocks.iter().flatten() {
            if let Instruction::UserCall { binding, .. } = instruction {
                found = true;
                if !binding.is_some_and(|binding| bindings.uses_cached_reads(binding)) {
                    return false;
                }
            }
        }
        found
    }

    /// Explicit registration permission, never inferred from thread safety. It
    /// only changes the Full/Rebuild order; ordinary invocation retention remains.
    pub fn permits_early_execution(&self, bindings: &crate::CallableBindings) -> bool {
        !self.volatile()
            && self
                .blocks
                .iter()
                .flatten()
                .all(|instruction| match instruction {
                    Instruction::UserCall { binding, .. } => {
                        binding.is_some_and(|id| bindings.permits_early_execution(id))
                    }
                    _ => true,
                })
    }

    /// References used only as direct arguments of callbacks which explicitly admit
    /// provisional entries. They remain invalidation edges, but a measured range order
    /// may enter that callback before its producer. Expression arguments keep their order.
    pub fn provisional_references(&self, functions: &crate::CallableBindings) -> Vec<usize> {
        let mut direct = vec![false; self.references.len()];
        let mut ordinary = vec![false; self.references.len()];
        for block in &self.blocks {
            let mut admitted = vec![false; block.len()];
            for (at, instruction) in block.iter().enumerate() {
                if let Instruction::UserCall {
                    binding: Some(binding),
                    argc,
                    ..
                } = instruction
                    && functions.permits_provisional(*binding)
                    && let Some(first) = at.checked_sub(*argc)
                    && block[first..at].iter().all(|argument| {
                        matches!(
                            argument,
                            Instruction::Reference(_)
                                | Instruction::Literal(_)
                                | Instruction::Omitted
                        )
                    })
                {
                    admitted[first..at].fill(true);
                }
            }
            for (at, instruction) in block.iter().enumerate() {
                if let Instruction::Reference(index) = instruction {
                    if admitted[at] {
                        direct[*index] = true;
                    } else {
                        ordinary[*index] = true;
                    }
                }
            }
        }
        direct
            .iter()
            .zip(ordinary)
            .enumerate()
            .filter_map(|(index, (direct, ordinary))| (*direct && !ordinary).then_some(index))
            .collect()
    }

    /// References written only alone as arguments of bound user calls whose parameter in that
    /// position receives the reference unread
    /// ([`crate::CallableBindings::receives_unread_reference`]), and nowhere else in the
    /// formula or its names. Excel's volatile recalculation does not reach the formula through
    /// them (VOLATILITY.md section 1); an edit still does.
    pub fn unread_reference_arguments(&self, functions: &crate::CallableBindings) -> Vec<usize> {
        let mut unread = vec![false; self.references.len()];
        let mut ordinary = vec![false; self.references.len()];
        for block in &self.blocks {
            let mut admitted = vec![false; block.len()];
            for (at, instruction) in block.iter().enumerate() {
                if let Instruction::UserCall {
                    binding: Some(binding),
                    argc,
                    ..
                } = instruction
                    && let Some(first) = at.checked_sub(*argc)
                    // Every argument is one instruction, so position k is `first + k`; an
                    // expression argument ends in an operator or call, which is none of these.
                    && block[first..at].iter().all(|argument| {
                        matches!(
                            argument,
                            Instruction::Reference(_)
                                | Instruction::Literal(_)
                                | Instruction::Omitted
                        )
                    })
                {
                    for position in 0..*argc {
                        if functions.receives_unread_reference(*binding, position) {
                            admitted[first + position] = true;
                        }
                    }
                }
            }
            for (at, instruction) in block.iter().enumerate() {
                if let Instruction::Reference(index) = instruction {
                    if admitted[at] {
                        unread[*index] = true;
                    } else {
                        ordinary[*index] = true;
                    }
                }
            }
        }
        unread
            .iter()
            .zip(ordinary)
            .enumerate()
            .filter_map(|(index, (unread, ordinary))| (*unread && !ordinary).then_some(index))
            .collect()
    }

    /// References out of which INDEX or XLOOKUP picks several cells by a list of positions or keys, written nowhere
    /// else in the formula. `several` says whether reference operand `index` is of more than one cell. A circle that
    /// goes only through such references is none to Excel (see `calc_engine`'s `circles_excel_sees`).
    pub fn picked_from_references(&self, several: &dyn Fn(usize) -> bool) -> Vec<usize> {
        let mut picked = vec![false; self.references.len()];
        let mut ordinary = vec![false; self.references.len()];
        for block in &self.blocks {
            let mut from = vec![false; block.len()];
            for (at, instruction) in block.iter().enumerate() {
                let Instruction::Call { target, argc, .. } = instruction else { continue };
                // The argument the cells come from, and those that say which.
                let (source, selectors) = match target.0.spelling() {
                    "INDEX" => (0, 1..3),
                    "XLOOKUP" => (2, 0..1),
                    _ => continue,
                };
                let Some(arguments) = argument_spans(block, at, *argc) else { continue };
                let list = |span: &std::ops::Range<usize>| match &block[span.end - 1] {
                    Instruction::Literal(Literal::Array { rows, cols, .. }) => rows * cols > 1,
                    Instruction::Reference(index) => several(*index),
                    Instruction::Call { target, .. } => {
                        calc_catalogue::arguments::returns_array(target.0.spelling())
                    }
                    _ => false,
                };
                if arguments.iter().enumerate().any(|(index, span)| selectors.contains(&index) && list(span))
                    && let Some(span) = arguments.get(source).filter(|span| span.len() == 1)
                {
                    from[span.start] = true;
                }
            }
            for (at, instruction) in block.iter().enumerate() {
                match instruction {
                    Instruction::Reference(index) if from[at] => picked[*index] = true,
                    Instruction::Reference(index) => ordinary[*index] = true,
                    Instruction::Reference3D { first, count } => ordinary[*first..first + count].fill(true),
                    _ => {}
                }
            }
        }
        (0..picked.len()).filter(|index| picked[*index] && !ordinary[*index]).collect()
    }

    /// References written only alone as arguments that are asked which cells they are and not what
    /// the cells hold ([`calc_catalogue::arguments::asks_only_which_cells`]), and nowhere else in
    /// the formula or its names.
    pub fn place_only_references(&self) -> Vec<usize> {
        let mut place = vec![false; self.references.len()];
        let mut ordinary = vec![false; self.references.len()];
        for block in &self.blocks {
            let mut asked = vec![false; block.len()];
            for (at, instruction) in block.iter().enumerate() {
                if let Instruction::Call { target, argc, .. } = instruction
                    && let Some(first) = at.checked_sub(*argc)
                    // Every argument is one instruction, so position k is `first + k`.
                    && block[first..at].iter().all(|argument| {
                        matches!(
                            argument,
                            Instruction::Reference(_)
                                | Instruction::Literal(_)
                                | Instruction::Omitted
                        )
                    })
                {
                    for position in 0..*argc {
                        asked[first + position] =
                            calc_catalogue::arguments::asks_only_which_cells(target.0.spelling(), position);
                    }
                }
            }
            for (at, instruction) in block.iter().enumerate() {
                match instruction {
                    Instruction::Reference(index) if asked[at] => place[*index] = true,
                    Instruction::Reference(index) => ordinary[*index] = true,
                    Instruction::Reference3D { first, count } => ordinary[*first..first + count].fill(true),
                    _ => {}
                }
            }
        }
        (0..place.len()).filter(|index| place[*index] && !ordinary[*index]).collect()
    }

    /// Checks whether any bound user call advertises a reevaluation policy.
    pub fn has_provisional_calls(&self, functions: &crate::CallableTable) -> bool {
        self.blocks.iter().flatten().any(|instruction| matches!(instruction,
            Instruction::UserCall { binding: Some(binding), .. }
                if functions.resolve(*binding).is_some_and(|function| function.reevaluation_policy().is_some())
        ))
    }

    /// Whether the formula calls user functions, all of which allow [`calc_func::UserFunction::uses_only_arguments`].
    pub fn calls_only_on_arguments(&self, functions: &crate::CallableTable) -> bool {
        let mut calls = self.blocks.iter().flatten().filter_map(|instruction| match instruction {
            Instruction::UserCall { binding, .. } => Some(binding.as_ref()),
            _ => None,
        }).peekable();
        calls.peek().is_some() && calls.all(|binding| {
            binding.and_then(|binding| functions.resolve(*binding)).is_some_and(|function| function.uses_only_arguments())
        })
    }

    /// The plan's references in the order compile met them, those in arguments a lazy function
    /// may never ask for included.
    pub fn references(&self) -> &[ReferenceOperand] {
        &self.references
    }

    /// The form the plan was compiled in.
    pub fn form(&self) -> FormulaForm {
        self.form
    }

    /// Whether INDIRECT can name this formula's one-cell result with a spill suffix.
    pub fn is_indirect_spill_anchor(&self) -> bool {
        self.indirect_spill_anchor
    }

    /// Whether the plan contains external workbook operands. The owner selects an
    /// admitted calculated source snapshot or a labelled file-cache fallback (dc-ylr).
    pub fn reads_external_links(&self) -> bool {
        !self.externals.is_empty()
    }

    /// External operands retain their workbook identity so the owner can distinguish
    /// admitted source workbooks from file-cache fallbacks.
    pub fn external_references(&self) -> &[ExternalOperand] {
        &self.externals
    }

    /// Every catalogue entry the plan may call, in the order compile emitted the calls, those in
    /// arguments a lazy function may never ask for and in defined names' formulas included, with
    /// repeats.
    pub fn calls(&self) -> impl Iterator<Item = FunctionCallTarget<'static>> + '_ {
        self.blocks
            .iter()
            .flatten()
            .filter_map(|instruction| match instruction {
                Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } => {
                    Some(target.0)
                }
                _ => None,
            })
    }

    /// Whether a `:` joins references as the formula runs, as in `B2:INDEX(C1:C9,3)`.
    pub fn joins_references(&self) -> bool {
        self.blocks.iter().flatten().any(|instruction| matches!(instruction, Instruction::Range))
    }

    /// The calls of [`Self::calls`] that the formula's own text writes, in a LET or LAMBDA too, and not
    /// those of a defined name it uses.
    pub fn own_calls(&self) -> impl Iterator<Item = FunctionCallTarget<'static>> + '_ {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(block, _)| !self.name_ranges.iter().any(|(from, to)| (*from..*to).contains(block)))
            .flat_map(|(_, instructions)| instructions)
            .filter_map(|instruction| match instruction {
                Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } => Some(target.0),
                _ => None,
            })
    }

    /// Whether the result follows from what the formula reads of cells and names, its place and the settings of
    /// the calculation: nothing it may call is volatile, a user function, a host service or a function
    /// handed on, and every entry it may call declares only services whose answers stay fixed (dc-h25d7.9).
    /// The environment's clock is not among the settings: a date without its year takes this year's.
    pub fn follows_from_reads(&self) -> bool {
        use calc_catalogue::{ContextFacility as Uses, conditional, lookup};
        self.blocks.iter().flatten().all(|instruction| match instruction {
            Instruction::UserCall { .. }
            | Instruction::External(_)
            | Instruction::Function(_)
            | Instruction::Lambda { .. }
            | Instruction::Invoke { .. } => false,
            Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } => {
                // These ask the host only whether a sheet is another workbook's, which the certificate
                // records, or for the formula's own place.
                let place = [
                    lookup::MATCH,
                    lookup::ROW,
                    lookup::COLUMN,
                    conditional::COUNTIF,
                    conditional::COUNTIFS,
                    conditional::SUMIF,
                    conditional::SUMIFS,
                    conditional::AVERAGEIF,
                    conditional::AVERAGEIFS,
                ]
                .contains(&target.0.id());
                !target.0.traits().volatile
                    && target.0.context_facilities().is_some_and(|uses| {
                        uses.iter().all(|uses| {
                            matches!(
                                uses,
                                Uses::NumericMode
                                    | Uses::Cells
                                    | Uses::Environment
                                    | Uses::NumberSeparators
                                    | Uses::LotusEvaluation
                                    | Uses::WeekReset
                            ) || place && matches!(uses, Uses::Host)
                        })
                    })
            }
            _ => true,
        })
    }

    /// Every catalogue entry the plan names as a value and does not call itself, for a function such
    /// as MAP or a LET name to call (`=MAP(A1:A3,WEBSERVICE)`), in defined names' formulas included.
    pub fn function_values(&self) -> impl Iterator<Item = FunctionCallTarget<'static>> + '_ {
        self.blocks
            .iter()
            .flatten()
            .filter_map(|instruction| match instruction {
                Instruction::Function(target) => Some(target.0),
                _ => None,
            })
    }

    /// The innermost defined-name body that owns `block`, as its first block; `None` for the
    /// formula's own blocks.
    fn name_owner(&self, block: usize) -> Option<usize> {
        self.name_ranges
            .iter()
            .filter(|(first, end)| (*first..*end).contains(&block))
            .map(|(first, _)| *first)
            .max()
    }

    fn volatile_calls_where(&self, keep: impl Fn(Option<usize>) -> bool) -> bool {
        (self.blocks.iter().enumerate())
            .any(|(index, block)| keep(self.name_owner(index)) && calls(block, |target| target.0.traits().volatile))
    }

    /// Whether the formula, or a defined name it uses, calls RAND, RANDBETWEEN or RANDARRAY.
    pub fn draws(&self) -> bool {
        let draws = |target: &Target| matches!(target.0.spelling(), "RAND" | "RANDBETWEEN" | "RANDARRAY");
        self.blocks.iter().any(|block| calls(block, draws))
    }

    /// Whether the formula itself carries Excel's volatile token: it calls RAND, RANDBETWEEN,
    /// RANDARRAY, NOW, TODAY, OFFSET, INDIRECT, CELL, INFO, SHEET, SHEETS or FORMULATEXT
    /// (VOLATILITY.md P1). The catalogue also sets this token for WEBSERVICE, pending an Excel
    /// measurement. A syntactic call counts even if a lazy function never asks for it, and so does
    /// the function handed on by name (`=LET(f,RAND,f())`, VOLATILITY.md section 3).
    /// Running a volatile defined name supplies an event
    /// ([`CompiledPlan::name_body_volatile`]).
    pub fn volatile(&self) -> bool {
        self.volatile_calls_where(|owner| owner.is_none())
    }

    /// Whether the instructions of `block` read an array held in a cell of an array (GROUPBY's and
    /// PIVOTBY's cells can hold one) as the array it is: everywhere in an array formula
    /// ([`crate::array_form`]) and in a formula that names CELL
    /// ([`calc_catalogue::arguments::shows_answer_over_whole`]), and in a LAMBDA's body in any formula.
    /// Anywhere else such an array is read as a legacy formula reads a reference
    /// ([`calc_func::value::CalcArray::boxed`]). The name CELL counts where it is written, as a call
    /// never run or as a function value (Excel 16.0.20625, cfr2 fx-fn-b9u-4, U standing for 3;1;4 where
    /// it is read whole: `=IF(FALSE,CELL("row",A1),COUNT(U))`,
    /// `=LET(f,LAMBDA(r,CELL("row",r)),COUNT(U))` and
    /// `=LET(f,CELL,f("row",XLOOKUP(COUNT(U),B1:B5,A1:A5)))` are 3).
    pub(super) fn reads_whole(&self, block: usize) -> bool {
        self.whole.get(block).copied().unwrap_or(true)
    }

    /// Whether the plan may read the clock or the random stream anywhere, a defined name's
    /// body included.
    pub fn reads_volatile_inputs(&self) -> bool {
        self.volatile_calls_where(|_| true)
    }

    /// Whether the plan uses a defined name.
    pub fn has_names(&self) -> bool {
        self.name_ranges
            .iter()
            .any(|_| true)
    }

    /// Whether the body of the name that starts at block `body` has the volatile token in its
    /// own blocks (a name it uses is another event).
    pub fn name_body_volatile(&self, body: usize) -> bool {
        self.volatile_calls_where(|owner| owner == Some(body))
    }

    /// User-function names the plan may call, including untaken lazy branches. A user call
    /// alone is nonvolatile; actual Application.Volatile requests are evaluation effects.
    pub fn user_calls(&self) -> impl Iterator<Item = &str> {
        self.blocks
            .iter()
            .flatten()
            .filter_map(|instruction| match instruction {
                Instruction::UserCall { name, .. } => Some(name.as_str()),
                _ => None,
            })
    }

    /// User calls with their source workbook and exact provider target. Unqualified calls
    /// have no source; `[0]!` retains index zero with no external target.
    pub fn user_call_sources(&self) -> impl Iterator<Item = (&str, Option<&UserFunctionSource>)> {
        self.blocks
            .iter()
            .flatten()
            .filter_map(|instruction| match instruction {
                Instruction::UserCall { name, source, .. } => {
                    Some((name.as_str(), source.as_ref()))
                }
                _ => None,
            })
    }
}

/// The source identity of a workbook-qualified procedure, preserved in the compiled plan.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UserFunctionSource {
    /// Workbook qualifier retained from the written formula.
    pub book: crate::reference::ExternalBookRef,
    /// Exact external-link target; `None` for this workbook.
    pub target: Option<String>,
}

/// What the user functions an evaluation ran asked of the formula's volatility
/// (`Application.Volatile`, `xlfVolatile`): three states, because "asked for nothing" and "asked
/// for nonvolatile" are different evidence, though both leave the formula nonvolatile
/// (measured, EXCEL_CALC_PROBES.md P17: the last executed request wins, a branch not taken asks
/// nothing, and a re-evaluation starts nonvolatile).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UdfVolatility {
    /// No user function ran a request in this evaluation.
    #[default]
    NoRequest,
    /// The last request executed: `true` volatile, `false` nonvolatile.
    Set(bool),
}

impl UdfVolatility {
    /// Whether the evaluation leaves the formula volatile: only a last request of `true` does.
    pub const fn requests_volatile(self) -> bool {
        matches!(self, UdfVolatility::Set(true))
    }

    /// The formula's volatility after the evaluation (VOLATILITY.md F2): the last request when
    /// one ran, otherwise the formula's own token `token`.
    pub const fn decide(self, token: bool) -> bool {
        match self {
            UdfVolatility::Set(request) => request,
            UdfVolatility::NoRequest => token,
        }
    }
}

/// Effects observed while evaluating one formula, separate from its immutable plan and result.
/// Each evaluation starts with no volatility request; the last executed host request sets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserFunctionEffects {
    pub(crate) calls: usize,
    pub(crate) volatility: UdfVolatility,
    /// Whether `volatility` was last set by running a defined name or by the shape of SUMIF's ranges (an event, no
    /// callback).
    pub(crate) volatility_from_name: bool,
    pub(crate) invocations: Vec<UserCallRecord>,
    pub(crate) reevaluation: Option<calc_func::UserReevaluationReason>,
    /// The cell whose pending producer made a native call get status 64 in this evaluation.
    /// The call's apparent result is discarded and the evaluation ends at its return.
    pub(crate) unwound: Option<calc_func::value::CellKey>,
    pub(crate) callable_reads: Vec<crate::CallableBindingProof>,
    pub(crate) external_inputs: Vec<calc_func::RtdRead>,
    pub(crate) next_name: u64,
    pub(crate) name_invocations: Vec<NameInvocation>,
    pub(crate) omitted_name_invocations: u64,
    /// The first function that did something its arguments don't account for, by its name in the formula.
    pub(crate) beyond: Option<(Box<str>, calc_func::BeyondArguments)>,
    /// Such a function ends the evaluation: its value is for nobody ([`UserFunctionEffects::watching`]).
    pub(crate) watching: bool,
    /// Only functions that promise to use their arguments alone are called.
    pub(crate) withheld: bool,
    /// What functions are called for.
    pub(crate) purpose: calc_func::CallPurpose,
    /// Functions are called also where the values are only looked at ([`UserFunctionEffects::asked`]).
    pub(crate) asked: bool,
}

/// Maximum number of name-body invocation records retained per formula evaluation.
pub const MAX_RECORDED_NAME_INVOCATIONS: usize = 1024;

/// One executed definition body, scoped by its producing formula invocation.
/// This records context and result kind, without introducing a name-value cache.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NameInvocation {
    /// Execution ordinal within the producing formula evaluation.
    pub ordinal: u64,
    /// Ordinal of the enclosing name invocation, when there is one.
    pub parent: Option<u64>,
    /// Resolved definition and version used for this invocation.
    pub definition: crate::reference::BoundName,
    /// Calling cell and definition scope in effect during the invocation.
    pub context: crate::reference::NameEvaluationContext,
    /// Index in the producing formula's plan, not a standalone reuse key.
    pub body: usize,
    /// The kind of result the definition produced.
    pub result: NameResultKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
/// A summary of a name body’s result for evaluation telemetry.
pub enum NameResultKind {
    /// An empty value.
    Empty,
    /// An omitted value.
    Missing,
    /// A numeric value.
    Number,
    /// A text value.
    Text,
    /// A logical value.
    Logical,
    /// A worksheet error and its code.
    Error(WorksheetErrorCode),
    /// A reference with a bounded sample of its areas.
    Reference {
        /// Areas retained for diagnostics.
        areas: Vec<GridArea>,
        /// Number of additional areas omitted from the record.
        omitted_areas: usize,
    },
    /// An array and its dimensions.
    Array(ArrayShape),
    /// A callable value.
    Callable,
    /// A body that stopped with an evaluation refusal.
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Execution record of one registered user-function call.
pub struct UserCallRecord {
    /// Invocation identity assigned by the evaluator.
    pub id: u64,
    /// Identity of the enclosing user invocation, if any.
    pub parent: Option<u64>,
    /// Resolved callable slot and generation.
    pub callable: crate::CallableHandle,
    /// Provider’s serialization lane, when it has one.
    pub state_lane: Option<u64>,
    /// Compiled position of the call in the formula.
    pub call_site: u32,
    /// Nested execution path identifying this occurrence of the call.
    pub occurrence: Vec<u32>,
    /// Whether this invocation ran to completion.
    pub completed: bool,
    /// Whether the provider executed a non-preemptible call.
    pub non_preemptible: bool,
}

impl UserFunctionEffects {
    /// For an evaluation that a function ends when it does something its arguments don't account for. A function whose
    /// registration tells as much is not called.
    pub fn watching(purpose: calc_func::CallPurpose) -> Self {
        Self { watching: true, purpose, ..Self::default() }
    }

    /// For a value that a person asks for while they type a formula ([`calc_func::CallPurpose::Entry`]), or a program. The
    /// cells hold what they show, so a function may read them and the workbook. One that gives its value later, or takes
    /// it from a live source, has none.
    pub fn asked(purpose: calc_func::CallPurpose) -> Self {
        Self { asked: true, purpose, ..Self::default() }
    }

    /// Whether a function that does this ends the evaluation.
    pub(crate) fn ends(&self, what: &calc_func::BeyondArguments) -> bool {
        use calc_func::BeyondArguments::{HeldBack, Later, LiveData};
        self.watching || self.asked && matches!(what, Later | LiveData | HeldBack(_))
    }

    /// As [`Self::watching`], and no function is called but those that promise to use their arguments alone.
    pub fn withholding(purpose: calc_func::CallPurpose) -> Self {
        Self { withheld: true, ..Self::watching(purpose) }
    }

    /// Conservative callback/request evidence, excluding passive definition-body telemetry.
    pub fn has_observable_effects(&self) -> bool {
        self.calls != 0
            || (self.volatility != UdfVolatility::NoRequest && !self.volatility_from_name)
            || !self.invocations.is_empty()
            || self.reevaluation.is_some()
            || !self.callable_reads.is_empty()
            || !self.external_inputs.is_empty()
    }

    /// Returns the retained name-body invocation records.
    pub fn name_invocations(&self) -> &[NameInvocation] {
        &self.name_invocations
    }
    /// Returns how many name-body records exceeded the recording limit.
    pub fn omitted_name_invocations(&self) -> u64 {
        self.omitted_name_invocations
    }
    /// The first thing a function did in the evaluation that its arguments don't account for, with the function's name.
    pub fn beyond_arguments(&self) -> Option<(&str, calc_func::BeyondArguments)> {
        self.beyond.as_ref().map(|(name, what)| (&**name, what.clone()))
    }
    /// Returns the RTD inputs observed by the evaluation.
    pub fn external_inputs(&self) -> &[calc_func::RtdRead] {
        &self.external_inputs
    }
    /// Returns the requested reevaluation reason, if any.
    pub fn reevaluation(&self) -> Option<calc_func::UserReevaluationReason> {
        self.reevaluation
    }
    /// Returns the callable binding facts read by the evaluation.
    pub fn callable_reads(&self) -> &[crate::CallableBindingProof] {
        &self.callable_reads
    }
    /// Returns the registered user-function invocation records.
    pub fn invocations(&self) -> &[UserCallRecord] {
        &self.invocations
    }
    /// Returns the number of user-function calls recorded.
    pub fn calls(&self) -> usize {
        self.calls
    }
    /// What the evaluation's user functions asked of the formula's volatility.
    pub fn volatility(&self) -> UdfVolatility {
        self.volatility
    }
    /// Whether the evaluation left the formula volatile ([`UdfVolatility::requests_volatile`]).
    pub fn volatile(&self) -> bool {
        self.volatility.requests_volatile()
    }
}

/// How a call admits a range of more than one cell, or an array, given to a parameter that takes
/// one value (an operator's operand included). Compile decides it from the formula's form and
/// the argument's place in the formula (the `legacy` module).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Admission {
    /// The call runs on each element (a range as the array of its values), and its result is the
    /// array of the results: a dynamic-array formula, or an array parameter of a legacy one.
    Lift,
    /// As [`Self::Lift`], except that a reference held in a group's cell gives the cell implicit
    /// intersection picks where such a cell is not read whole ([`CompiledPlan::reads_whole`]): a
    /// dynamic-array formula away from an array parameter.
    LiftUnlessHeld,
    /// A range gives the cell implicit intersection picks, and an array its first element: a
    /// legacy formula's single-value place on the way to its result.
    IntersectAll,
    /// A range gives the cell implicit intersection picks, and an array lifts: a legacy formula
    /// inside a parameter that takes a reference (SUM's).
    IntersectReferences,
    /// A range or an array there is refused: a legacy formula whose evaluation at this place is
    /// not modelled.
    Refuse,
}

/// The count of a [`Instruction::UserCall`] that takes every value of its block's own stack: a call through a value.
const FRAME_ARGUMENTS: usize = usize::MAX;

/// Whether an old array formula runs `target` once for each reference of an array of them given as argument `index`.
/// SUMPRODUCT and others that work on arrays take all of them together (Excel 16.0.20729, engine case
/// ms-csefit-sumproduct).
fn runs_for_each_reference(target: Target, index: usize) -> bool {
    use calc_catalogue::lookup::{COLUMNS, ROWS};
    use calc_func::LegacyPlace;
    target.0.parameter_class(index) != Some(calc_func::ParameterClass::Value)
        && (matches!(target.0.id(), ROWS | COLUMNS)
            || !matches!(
                target.0.legacy_place(index),
                Some(LegacyPlace::ArrayAlways | LegacyPlace::ArrayAlwaysRepeated | LegacyPlace::ArrayAtRoot | LegacyPlace::ArrayAtRootRepeated)
            )
            || target.0.traits().lift_dynamic_references)
}

/// One step of a plan.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Instruction {
    /// An engine-neutral user function, bound once to a checked callable slot.
    UserCall {
        name: String,
        binding: Option<crate::CallableHandle>,
        source: Option<UserFunctionSource>,
        argc: usize,
    },
    /// Pushes the literal's value.
    Literal(Literal),
    /// Pushes an omitted argument ([`CalcValue::missing`]).
    Omitted,
    /// Pushes reference operand `.0` of the plan as the instance placed it: a reference to its
    /// area, or `#REF!` where it could not be placed.
    Reference(usize),
    /// Pushes the 3-D reference of the `count` reference operands from `first`, one per sheet of
    /// its span in sheet order, as the instance placed them ([`ReferenceLike::three_d`]), or
    /// `#REF!` where one could not be placed.
    Reference3D { first: usize, count: usize },
    /// Pops `argc` values, calls `target` with them and pushes the result. With `retain`, the
    /// arguments as the call received them (each reference to a value parameter replaced by its
    /// cell's value) stay on the stack beneath the result instead of being popped. With
    /// `synthetic`, compile inserted the call (a negation of the near-zero check) and the formula
    /// did not write it.
    ///
    /// `admission` says how a range or an array given to a single-value parameter is admitted.
    Call {
        target: Target,
        argc: usize,
        retain: bool,
        synthetic: bool,
        admission: Admission,
    },
    /// Calls the lazy entry `target`, whose argument `i` is block `first_block + i`; it pushes the
    /// result. When its first argument, which decides, is an array (or a range admitted as one),
    /// every argument runs and the call lifts over the arrays.
    LazyCall {
        target: Target,
        first_block: usize,
        argc: usize,
        admission: Admission,
        /// Selected range arguments of a lifted call retain its enclosing array
        /// context independently of scalar selector admission.
        lifted_admission: Admission,
        /// IFERROR's and IFNA's fallback is given on as the reference it is: where the call is what a LAMBDA
        /// or a defined name gives (Excel 16.0.20729, engine cases ms-lastrows-blank, -area and -na; ms-emptybranch-lambda, -parameter, -wrapped and -named:
        /// `=ISREF(LAMBDA(x,IFNA(x,B1))(A1))` over #N/A is TRUE, `=ISREF(IFNA(A1,B1))`,
        /// `=LAMBDA(x,ISREF(IFNA(x,B1)))(A1)` and `=ISREF(LET(x,A1,IFNA(x,B1)))` FALSE).
        fallback_reference: bool,
    },
    /// Pops two references and pushes the reference from the top-left of the two to their
    /// bottom-right (the range operator `:` between references that are not one written range).
    Range,
    /// Pops two references and pushes their intersection (the intersection operator, a space).
    Intersect,
    /// Pops `.0` references and pushes the multi-area reference of all their areas (the union
    /// operator `,`).
    Union(usize),
    /// Pops a value and pushes the one value implicit intersection takes of it (`@`).
    Implicit,
    /// Pops the data rows of several table columns and pushes the cells of them in the formula's own
    /// row (`Sales[[#This Row],[Jan]:[Mar]]`, `Sales[@]`), #VALUE! when it has none there.
    ThisRow,
    /// Pops a value and pushes, for a reference of one area, the cell implicit intersection takes
    /// of it (#VALUE! when there is none), and any other value as it is: the `@` a legacy formula
    /// writes before a reference given to TYPE or TRANSPOSE (`legacy::intersects_reference`).
    /// In a formula stored as a dynamic array it takes only what a group's cell held, and only where
    /// that is not read whole ([`CompiledPlan::reads_whole`]): such a reference as above, and an array
    /// as its first element.
    ImplicitReference,
    /// Implicit intersection of an array a defined name gives, as the `@` Excel writes before a name
    /// under an operator of a legacy formula takes of it. Any other value stays as it is.
    ImplicitName,
    /// Takes of a range of offsets, in an OFFSET within a name, the one in line with the cell; an array stays whole.
    ImplicitOffset,
    /// The array of its cells for a reference of several cells, for the operand of a legacy formula that is the answer
    /// of TAKE, DROP and their kind. Any other value stays as it is.
    WholeReference,
    /// Changes nothing. The call after it, INDEX or XLOOKUP over an array of positions or keys, gives an array of
    /// references in an array formula over several cells, for it stands where a function takes a reference.
    KeepReferences,
    /// Pops the result of ROW, COLUMN or FILTERXML in a legacy formula and pushes the one value
    /// implicit intersection takes of it, as the `@` Excel writes before such a call does. The error
    /// these give in an array of one element, for a computed array of one element where a reference
    /// belongs, has no `@` and stays in its array (Excel 16.0.20625, sweep280 onecell3, 2026-12-17:
    /// `=TYPE(ROW(INDEX({1;2;3},1)))` is 64, `=TYPE(@ROW(INDEX({1;2;3},1)))` 16).
    ImplicitResult,
    /// Pops LET's result and pushes it as a LET name holds a value (run.rs `handed_on`): a box's
    /// worked-out array with no one value boxed, a value box as its first element (Excel
    /// 16.0.20625, sweep280 whole r13 bx3, r14 fg2: `=LET(v,B,N(v))` is 6 and
    /// `=COUNTA(LET(v,B,N(v))+0)` 1 for B the box {6;1} or {7;2}).
    HandOn,
    /// Replace FORMULATEXT's or ISFORMULA's retained operand and result by an array of the
    /// result, preserving the shape of a valid one-cell reference: at an array place, and
    /// `boxed` as INDEX's source. With `own_cell` the call was given no reference and read the
    /// formula's own cell, a cell held as a cell (ROW(), COLUMN()): no operand was retained.
    FormulaTextSource { boxed: bool, own_cell: bool },
    /// Pops a reference to one cell and pushes the reference to the range spilled from it (`#`).
    Spill,
    /// Pushes local `.0` of the current frame: a LET name or a LAMBDA parameter.
    Local(u32),
    /// Pops a value into local `.0` of the current frame, forgetting the locals after it.
    Store(u32),
    /// Pushes a LAMBDA value whose body is block `block`: it takes `params` arguments, the first
    /// `required` of them required, and captures the current frame's first `captured` locals.
    Lambda {
        block: usize,
        params: u32,
        required: u32,
        captured: u32,
    },
    /// Pops `argc` arguments and the value beneath them, which must be a LAMBDA value, and pushes
    /// the result of calling it.
    Invoke { argc: usize },
    /// Pushes the function value of the catalogue entry `.0`: a function named where a LAMBDA
    /// value is taken (`GROUPBY(A2:A9,B2:B9,SUM)`, which a file stores as `_xleta.SUM`), which a
    /// call of it calls with the arguments it is given (dc-h9u).
    Function(Target),
    /// Pushes the plan's external reference `.0` (dc-ylr): a reference to the cells of the sheet
    /// the workbook's link to the other book caches.
    External(usize),
    /// Runs block `.0`, a defined name's formula, in a frame of its own and pushes its value.
    Name(NameTarget),
    /// Pushes a copy of the value `.0` places below the top of the stack (0 is the top).
    Copy(usize),
    /// Starts the check of the formula's final infix `+` or `-`, whose call retained its two
    /// operands beneath its result. A result that is not a non-zero number needs no check: the
    /// operands are popped, the result stays, and the next `skip` instructions (the rest of the
    /// check) do not run.
    NearZeroGuard { skip: usize },
    /// Ends the check of the formula's final infix `+` or `-`. It pops, from the top, the
    /// negations of the operation's right and left operands, its result and its two operands, and
    /// pushes the result, or refuses it as [`EvalFault::NearZeroFinalSum`]. Compile emits the two
    /// negations as calls of their own, between the guard and this check.
    NearZeroCheck,
}

/// Where each argument of the call at `at` of `block` is written, when all of them are literals, references and calls.
fn argument_spans(block: &[Instruction], at: usize, argc: usize) -> Option<Vec<std::ops::Range<usize>>> {
    let mut spans = Vec::with_capacity(argc);
    let mut end = if at > 0 && matches!(block[at - 1], Instruction::KeepReferences) { at - 1 } else { at };
    for _ in 0..argc {
        let last = end.checked_sub(1)?;
        let start = match &block[last] {
            Instruction::Literal(_) | Instruction::Omitted | Instruction::Reference(_) => last,
            Instruction::Call { argc: 0, retain: false, .. } => last,
            Instruction::Call { argc, retain: false, .. } => argument_spans(block, last, *argc)?.first()?.start,
            _ => return None,
        };
        spans.push(start..end);
        end = start;
    }
    spans.reverse();
    Some(spans)
}

/// The identifier bound to a definition body; anonymous fixture catalogues omit it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct NameTarget {
    block: usize,
    binding: Option<crate::reference::BoundName>,
    definition_sheet: Option<calc_func::value::SheetId>,
}

/// A literal operand. A number is held as its bits, so that a plan is hashed and compared by the
/// exact binary64 it pushes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Literal {
    Number(u64),
    Text(ExcelText),
    Logical(bool),
    Error(WorksheetErrorCode),
    /// An array constant: `rows` by `cols` scalar literals in row-major order.
    Array {
        rows: usize,
        cols: usize,
        cells: Box<[Literal]>,
    },
    Empty,
}

impl Literal {
    /// The value the literal pushes: a whole number written in the formula is held as written
    /// ([`CalcValue::written`]), while an array constant holds ordinary numbers.
    fn value(&self) -> CalcValue {
        match self {
            Literal::Number(bits) => CalcValue::written(f64::from_bits(*bits)),
            other => other.element(),
        }
    }

    /// The value the literal is as an element of an array constant.
    fn element(&self) -> CalcValue {
        match self {
            Literal::Empty => CalcValue::empty(),
            Literal::Number(bits) => CalcValue::number(f64::from_bits(*bits)),
            Literal::Text(text) => CalcValue::text(text.clone()),
            Literal::Logical(b) => CalcValue::logical(*b),
            Literal::Error(code) => CalcValue::error(*code),
            Literal::Array { rows, cols, cells } => {
                let shape = ArrayShape {
                    rows: *rows,
                    cols: *cols,
                };
                let cells = cells.iter().map(Literal::element).collect();
                CalcValue::array(
                    CalcArray::new(shape, cells)
                        .expect("compile gives an array constant its shape"),
                )
            }
        }
    }
}

/// A resolved catalogue entry, compared and hashed by its stable function ID.
#[derive(Clone, Copy, Debug)]
struct Target(FunctionCallTarget<'static>);

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.0.id() == other.0.id()
    }
}

impl Eq for Target {}

impl Hash for Target {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.id().hash(state);
    }
}

/// One name body in one owning plan. `body` is local to that plan; another caller context
/// can lower the same name to a different body. Retaining this record owns that plan.
#[derive(Clone, Debug)]
pub struct NameMemoCandidate {
    /// Owning formula plan that contains the compiled body.
    pub plan: Arc<CompiledPlan>,
    /// Identity of the defined name.
    pub name: calc_func::value::NameId,
    /// Index of the definition body within the owning plan.
    pub body: usize,
    /// Whether the body may participate in certified reuse.
    pub eligibility: NameMemoEligibility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Result of screening a name body for memoization.
pub enum NameMemoEligibility {
    /// Still requires the owning plan/binding proofs, caller and definition-sheet context,
    /// workbook, numeric/semantic environment, scenario and a valid executed read certificate.
    /// This is not a reusable value or a certificate, even when `cell_reads` is false.
    RequiresReadCertificate {
        /// Whether the body may read cell values.
        cell_reads: bool,
    },
    /// A reason this definition cannot be reused through this path.
    Ineligible(NameMemoBlocker),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Construct that rules out reuse of a name body.
pub enum NameMemoBlocker {
    /// A volatile function call.
    Volatile,
    /// A call to a registered user function.
    UserFunction,
    /// A read of an external workbook input.
    ExternalInput,
    /// Construction or use of a callable value.
    CallableValue,
    /// A read or write of a frame-local binding.
    LocalEnvironment,
    /// A function whose effects lack a reuse classification.
    UnclassifiedFunction,
    /// A recursive name definition.
    RecursiveDefinition,
}

/// Interner metadata counts, not byte or resident-memory measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanCacheStats {
    /// Total weak plan entries still held in the cache.
    pub entries: usize,
    /// Entries whose bytecode is still owned elsewhere.
    pub live: usize,
    /// Expired entries still awaiting collection.
    pub expired: usize,
}

/// The plans a caller has compiled, with weak ownership and semantic collision checks.
/// Instances, continuations and closures own their plans; the interner never retains bytecode
/// by itself. Each insertion visits four metadata buckets to collect expired allocations.
#[derive(Clone, Debug, Default)]
pub struct PlanCache {
    plans: HashMap<u64, Vec<Weak<CompiledPlan>>>,
    sweep: VecDeque<u64>,
}

impl PlanCache {
    /// Creates an empty plan interner.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns counts of live and expired cache entries.
    pub fn stats(&self) -> PlanCacheStats {
        let entries = self.plans.values().map(Vec::len).sum();
        let live = self
            .plans
            .values()
            .flatten()
            .filter(|plan| plan.strong_count() != 0)
            .count();
        PlanCacheStats {
            entries,
            live,
            expired: entries - live,
        }
    }

    /// Collect all expired metadata; live owners and their identities are unchanged.
    pub fn evict_expired(&mut self) -> usize {
        let before = self.stats().entries;
        self.plans.retain(|_, bucket| {
            bucket.retain(|plan| plan.strong_count() != 0);
            !bucket.is_empty()
        });
        self.sweep.retain(|key| self.plans.contains_key(key));
        before - self.stats().entries
    }

    fn sweep_expired(&mut self) {
        for _ in 0..4 {
            let Some(key) = self.sweep.pop_front() else {
                break;
            };
            let expired = self.plans.get_mut(&key).is_none_or(|bucket| {
                bucket.retain(|plan| plan.strong_count() != 0);
                bucket.is_empty()
            });
            if expired {
                self.plans.remove(&key);
            } else {
                self.sweep.push_back(key);
            }
        }
    }

    /// A live plan equal to `plan`, or a new caller-owned allocation.
    fn share(&mut self, plan: CompiledPlan) -> Arc<CompiledPlan> {
        let key = self.plans.hasher().hash_one(&plan);
        if let Some(bucket) = self.plans.get_mut(&key) {
            bucket.retain(|plan| plan.strong_count() != 0);
            if let Some(held) = bucket
                .iter()
                .filter_map(Weak::upgrade)
                .find(|held| held.as_ref() == &plan)
            {
                return held;
            }
        }
        let plan = Arc::new(plan);
        if !self.plans.contains_key(&key) {
            self.sweep.push_back(key);
        }
        self.plans
            .entry(key)
            .or_default()
            .push(Arc::downgrade(&plan));
        self.sweep_expired();
        plan
    }
}

/// A plan placed at an anchor: each of its reference operands as the grid area it names there,
/// or the [`PlacementError`] (a worksheet `#REF!`) when it names none.
#[derive(Clone, Debug)]
pub struct FormulaInstance {
    plan: Arc<CompiledPlan>,
    anchor: FormulaAnchor,
    /// Shared by the evaluations under way, each of which holds the instance it runs.
    areas: Arc<[Result<GridArea, PlacementError>]>,
}

impl FormulaInstance {
    /// Returns the shared plan owned by this instance.
    pub fn plan(&self) -> &Arc<CompiledPlan> {
        &self.plan
    }

    /// Returns the anchor at which the plan was placed.
    pub fn anchor(&self) -> FormulaAnchor {
        self.anchor
    }

    /// The placed areas, one per entry of [`CompiledPlan::references`], in its order.
    pub fn areas(&self) -> &[Result<GridArea, PlacementError>] {
        &self.areas
    }

    /// The plan's external reference `index` (dc-ylr).
    pub(crate) fn external(&self, index: usize) -> &ExternalOperand {
        &self.plan.externals[index]
    }

    /// The value reference operand `index` pushes: a cell as `E2` is written, an area as `E2:E2`.
    fn reference(&self, index: usize) -> CalcValue {
        match self.areas[index] {
            // A reference written in the formula is held as written until a function, an
            // operator or a LET name gives it on ([`CalcValue::written_reference`]).
            Ok(area) => CalcValue::written_reference(placed(self.plan.references[index].shape, area)),
            Err(placement) => CalcValue::error(placement.worksheet_error()),
        }
    }

    /// The 3-D reference the `count` operands from `first` push.
    fn reference_3d(&self, first: usize, count: usize) -> CalcValue {
        let mut areas = Vec::with_capacity(count);
        for placed in &self.areas[first..first + count] {
            match placed {
                Ok(area) => areas.push(*area),
                Err(placement) => return CalcValue::error(placement.worksheet_error()),
            }
        }
        match ReferenceLike::three_d(areas) {
            Ok(reference) => CalcValue::reference(reference),
            Err(_) => CalcValue::error(WorksheetErrorCode::Ref),
        }
    }
}

/// The reference a placed operand of `shape` names: a cell held as a cell, every other shape as
/// an area ([`ReferenceLike::is_cell`]).
pub(crate) fn placed(shape: crate::reference::ReferenceShape, area: GridArea) -> ReferenceLike {
    match shape {
        crate::reference::ReferenceShape::Cell(_) => ReferenceLike::cell(area.first()),
        _ => ReferenceLike::area(area),
    }
}

/// Places `plan` at `anchor`: the formula the plan was compiled from, copied to `anchor`.
pub fn instantiate(plan: &Arc<CompiledPlan>, anchor: FormulaAnchor) -> FormulaInstance {
    FormulaInstance {
        plan: Arc::clone(plan),
        anchor,
        areas: plan
            .references
            .iter()
            .zip(plan.wrapped.iter())
            .map(|(operand, wrapped)| {
                if *wrapped {
                    operand.instantiate_wrapped(anchor)
                } else {
                    operand.instantiate(anchor)
                }
            })
            .collect(),
    }
}

mod context;
pub use context::{
    FactInvalidation, FactRead, FactSubject, FormulaEvaluationContext, ObservableFacets,
    PassServices, ReadDenial, ReadPolicy, ReadPurpose, ReadRequest, SemanticEnvironment,
};

/// Observes one evaluation from inside the evaluator (plan sections 6.5 and 10.1). [`evaluate`]
/// shows it each catalogue call the evaluation runs, as the call returns, and then the outcome
/// the evaluation returns, before returning it. It is shown these borrowed and is given no reader,
/// stack or plan, so it cannot change what the evaluation reads or returns: what it is shown is
/// the evaluator's own account of the evaluation, made before any caller publishes a result.
pub trait EvaluationObserver {
    /// A catalogue call ran and returned, with a value or a fault. A call is shown only once its
    /// function ran: a call whose arguments the evaluation could not supply is not shown. The
    /// arguments of a lazy call run inside it, so their calls are shown before it.
    fn called(&mut self, call: ExecutedCall);

    /// The call `reference.target()` resolved reference text to an area as it ran (INDIRECT's),
    /// a reference the formula does not write: the evaluation's dynamic read footprint, beside the
    /// references its plan holds ([`CompiledPlan::references`]). Shown as that call returns, before
    /// the call itself is shown to [`EvaluationObserver::called`]; text that names no reference
    /// (#REF!) shows nothing. The default records nothing.
    fn resolved(&mut self, reference: ResolvedReference) {
        let _ = reference;
    }

    /// A node of the formula ran and produced `node.value()`, in the order the evaluator ran it
    /// (operands before the operation, only the lazy arguments the call asked for). Shown only for
    /// a plan compiled by [`compile_traced`]. The default records nothing (dc-wupc4).
    fn evaluated(&mut self, node: EvaluatedNode<'_>) {
        let _ = node;
    }

    /// Whether the observer still wants [`EvaluationObserver::evaluated`]: when it answers false the
    /// evaluator stops preparing nodes to show (no value copies, no display reads), so a bounded
    /// observer bounds the work as well as its memory (dc-ivzbx). The default is true.
    fn wants_nodes(&self) -> bool {
        true
    }

    /// A LAMBDA body is entered: the body's nodes shown to [`EvaluationObserver::evaluated`] until
    /// the matching [`EvaluationObserver::lambda_left`] belong to this run of it (dc-ivzbx).
    fn lambda_entered(&mut self, entry: LambdaEntry<'_>) {
        let _ = entry;
    }

    /// The LAMBDA body entered last has completed, or its evaluation stopped.
    fn lambda_left(&mut self) {}

    /// The evaluation's outcome, exactly as [`evaluate`] returns it, in a report only the
    /// evaluator makes.
    fn returned(&mut self, report: EvaluationReport<'_>);
}

/// A run of a LAMBDA body, as [`EvaluationObserver::lambda_entered`] is shown it: the function
/// whose kernel called the LAMBDA back (REDUCE, MAP, BYROW, ...) and which call of that function's
/// this is, counting from 0. A LAMBDA called directly by the formula has no calling function.
#[derive(Clone, Copy, Debug)]
pub struct LambdaEntry<'e> {
    caller: Option<&'e str>,
    iteration: usize,
}

impl<'e> LambdaEntry<'e> {
    /// The spelling of the function that called the LAMBDA back, none for a direct call.
    pub fn caller(&self) -> Option<&'e str> {
        self.caller
    }

    /// Which call this is among the calls the same function made, from 0.
    pub fn iteration(&self) -> usize {
        self.iteration
    }
}

/// What one evaluation returned, as [`EvaluationObserver::returned`] is shown it: the anchor of
/// the instance evaluated, the numeric mode it ran under and its outcome, exactly as [`evaluate`]
/// returns it (with cell-result dereferencing unless the context requests a reference result).
///
/// Only the evaluator makes one: its fields are private and it has no constructor, so code
/// outside this package that is shown a report can read it and pass it on, but cannot make one or
/// change one. It is neither `Clone` nor `Copy`, so it is passed on at most once. Making one
/// outside this package does not compile, because its fields are private (E0451; stable rustdoc
/// does not check the error code, only that compiling fails):
///
/// ```compile_fail
/// use calc_fml::EvaluationReport;
/// use calc_fml::reference::FormulaAnchor;
/// use calc_func::value::{CalcValue, CellKey, IdAllocator, NumericMode, SheetId};
///
/// let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
/// let anchor = FormulaAnchor::new(CellKey::new(sheets.issue().unwrap(), 1, 1).unwrap());
/// let value = CalcValue::number(12.0);
/// let _report = EvaluationReport {
///     anchor,
///     numeric: &NumericMode::Fast,
///     outcome: Ok(&value),
/// };
/// ```
#[derive(Debug)]
pub struct EvaluationReport<'e> {
    anchor: FormulaAnchor,
    numeric: &'e NumericMode,
    outcome: Result<&'e CalcValue, &'e EvalFault>,
}

impl<'e> EvaluationReport<'e> {
    /// The anchor of the instance evaluated: the cell the formula belongs to.
    pub fn anchor(&self) -> FormulaAnchor {
        self.anchor
    }

    /// The numeric mode the evaluation ran under.
    pub fn numeric_mode(&self) -> &'e NumericMode {
        self.numeric
    }

    /// The value the evaluation returned, or the fault that stopped it.
    pub fn outcome(&self) -> Result<&'e CalcValue, &'e EvalFault> {
        self.outcome
    }
}

/// One catalogue call an evaluation ran, as [`EvaluationObserver::called`] is shown it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExecutedCall {
    target: FunctionCallTarget<'static>,
    synthetic: bool,
}

impl ExecutedCall {
    /// The catalogue entry called: an operator or a function.
    pub fn target(self) -> FunctionCallTarget<'static> {
        self.target
    }

    /// Whether compile inserted the call rather than the formula writing it. The only such calls
    /// are the two negations of the check of a final `+` or `-` ([`EvalFault::NearZeroFinalSum`]):
    /// calls of the catalogue's prefix `-`, as a negation the formula writes (`=-A1`) is too, so
    /// only this flag tells them apart.
    pub fn synthetic(self) -> bool {
        self.synthetic
    }
}

/// An area a call resolved from reference text as an evaluation ran, as
/// [`EvaluationObserver::resolved`] is shown it: the area and the catalogue call (INDIRECT) that
/// resolved it. Only the evaluator makes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedReference {
    target: FunctionCallTarget<'static>,
    area: GridArea,
}

impl ResolvedReference {
    /// The catalogue entry whose call resolved the text.
    pub fn target(self) -> FunctionCallTarget<'static> {
        self.target
    }

    /// The area the text named, on its sheet.
    pub fn area(self) -> GridArea {
        self.area
    }
}

/// A node of a traced evaluation with the value it produced, or none when the evaluation never ran
/// it (dc-wupc4).
#[derive(Clone, Debug)]
pub struct RecordedNode {
    pub span: crate::syntax::TextSpan,
    pub kind: crate::syntax::SyntaxKind,
    /// The LET name the value was stored under, as written.
    pub binding: Option<String>,
    /// The value, or None for a node skipped (the untaken branch of IF).
    pub value: Option<CalcValue>,
    /// The LAMBDA body runs the node ran in, outermost first; empty for a node of the formula's own text.
    pub lambda: Vec<RecordedLambda>,
}

/// The run of a LAMBDA body a [`RecordedNode`] ran in (dc-ivzbx).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedLambda {
    /// The function that called the LAMBDA back (REDUCE, MAP, ...), none for a direct call.
    pub caller: Option<String>,
    /// Which call of that function's this is, from 0.
    pub iteration: usize,
}

/// What a [`NodeRecorder`] kept (dc-ivzbx).
#[derive(Clone, Debug, Default)]
pub struct RecordedNodes {
    pub nodes: Vec<RecordedNode>,
    /// The evaluation showed more nodes than the recorder keeps; the rest were not kept and no
    /// node is reported skipped.
    pub truncated: bool,
}

/// The nodes a [`NodeRecorder`] keeps before it stops: the evaluation of a LAMBDA over a million
/// elements runs its body a million times, and a trace lists 120 steps.
pub const MAX_RECORDED_NODES: usize = 4096;

/// An [`EvaluationObserver`] that keeps each node it is shown, for a plan compiled by
/// [`compile_traced`], up to a limit ([`MAX_RECORDED_NODES`] by default): past it the evaluator is
/// told it wants no more nodes and [`NodeRecorder::truncated`] is true. [`NodeRecorder::finish`] adds
/// the nodes the evaluation never ran.
#[derive(Debug)]
pub struct NodeRecorder {
    nodes: Vec<RecordedNode>,
    limit: usize,
    truncated: bool,
    lambdas: Vec<RecordedLambda>,
}

impl Default for NodeRecorder {
    fn default() -> Self {
        Self::with_limit(MAX_RECORDED_NODES)
    }
}

impl NodeRecorder {
    /// A recorder that keeps at most `limit` nodes.
    pub fn with_limit(limit: usize) -> Self {
        NodeRecorder {
            nodes: Vec::new(),
            limit,
            truncated: false,
            lambdas: Vec::new(),
        }
    }

    /// Whether the evaluation showed more nodes than the limit, so some were not kept.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The nodes in the order they ran, then the nodes of `plan` that never ran, by position. After
    /// a truncation no node is reported skipped: the evaluation may have run it past the limit.
    pub fn finish(self, plan: &CompiledPlan) -> RecordedNodes {
        let mut nodes = self.nodes;
        if self.truncated {
            return RecordedNodes { nodes, truncated: true };
        }
        let seen: std::collections::HashSet<_> =
            nodes.iter().map(|node| (node.span, node.kind)).collect();
        let mut skipped: Vec<RecordedNode> = plan
            .traced_nodes()
            .filter(|node| !seen.contains(&(node.span(), node.kind())))
            .map(|node| RecordedNode {
                span: node.span(),
                kind: node.kind(),
                binding: None,
                value: None,
                lambda: Vec::new(),
            })
            .collect();
        skipped.sort_by_key(|node| (node.span.start, std::cmp::Reverse(node.span.len)));
        nodes.extend(skipped);
        RecordedNodes { nodes, truncated: false }
    }
}

impl EvaluationObserver for NodeRecorder {
    fn called(&mut self, _: ExecutedCall) {}

    fn evaluated(&mut self, node: EvaluatedNode<'_>) {
        if self.nodes.len() >= self.limit {
            self.truncated = true;
            return;
        }
        self.nodes.push(RecordedNode {
            span: node.span,
            kind: node.kind,
            binding: node.binding.map(str::to_owned),
            value: Some(node.value.clone()),
            lambda: self.lambdas.clone(),
        });
    }

    fn wants_nodes(&self) -> bool {
        self.nodes.len() < self.limit
    }

    fn lambda_entered(&mut self, entry: LambdaEntry<'_>) {
        self.lambdas.push(RecordedLambda {
            caller: entry.caller().map(str::to_owned),
            iteration: entry.iteration(),
        });
    }

    fn lambda_left(&mut self) {
        self.lambdas.pop();
    }

    fn returned(&mut self, _: EvaluationReport<'_>) {}
}

/// Storage the caller owns and reuses across evaluations: the operand stack and the call scratch
/// of each level of lazy calls. It holds nothing from one evaluation to the next.
#[derive(Debug, Default)]
pub struct EvalScratch {
    stack: Vec<CalcValue>,
    calls: Vec<FunctionCallScratch>,
    /// The locals of every frame of the evaluation (LET names, LAMBDA parameters and captures),
    /// each frame above its caller's.
    locals: Vec<CalcValue>,
    /// The argument storage eager calls reuse (dc-dxm: kept between evaluations).
    arguments: Vec<CalcValue>,
    /// The evaluation's floating-point status ([`calc_func::FloatStatus`]): clear as it starts,
    /// kept while it is suspended, reaching no other evaluation.
    float_status: calc_func::FloatStatus,
    /// What a lifted WEEKNUM's elements left for the next ones ([`run`]): the evaluation's, kept
    /// while it is suspended.
    element_week: run::ElementWeek,
}

impl EvalScratch {
    /// Creates empty evaluation scratch storage.
    pub fn new() -> Self {
        Self::default()
    }
}

/// One evaluation of an instance: the mutable state [`evaluate`] works in, kept apart from the
/// plan's immutable instructions. A frame is made for one call and consumed by it.
#[derive(Debug)]
pub struct EvalFrame<'a> {
    instance: &'a FormulaInstance,
    scratch: &'a mut EvalScratch,
}

impl<'a> EvalFrame<'a> {
    /// A frame for one evaluation of `instance`, working in `scratch`'s storage.
    pub fn new(instance: &'a FormulaInstance, scratch: &'a mut EvalScratch) -> Self {
        scratch.stack.clear();
        scratch.locals.clear();
        scratch.float_status.take();
        scratch.element_week = Default::default();
        EvalFrame { instance, scratch }
    }
}
