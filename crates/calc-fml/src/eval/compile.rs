//! Lowering a parsed formula into a [`CompiledPlan`].
//!
//! Literals and array constants, bound references and the reference operators, the arithmetic,
//! comparison and concatenation operators, implicit intersection (`@`) and spill references
//! (`#`), calls of catalogue functions, LET and LAMBDA, calls of LAMBDA values, and defined names
//! compile; everything else is refused with a typed [`CompileError`] that names the construct and
//! the work package that owns it, never compiled into an approximation.
//!
//! A number literal becomes its nearest binary64 here, once, under no numeric mode (ties to even,
//! at most 15 significant digits); that Excel converts every such literal to the same binary64 is
//! not measured by this package. A plan holds no folded constant: every operation runs at
//! evaluation, under the caller's mode.
//!
//! Lowering walks the tree on a stack of its own [`Task`]s, not on the native stack: a node's
//! operands are lowered before the instruction that consumes them, in source order, so a formula
//! nested as deep as its 8,192 characters allow (`=1+1+...+1`, `=((...(1)...))`, `=--...-1`)
//! lowers without recursion. A defined name's formula is lowered, once per plan, into a block of
//! its own when the formula first uses the name; that lowering nests at most
//! [`MAX_NAME_NESTING`] names deep.
//!
//! Names are resolved as Excel resolves them (ported from OxFml's binder and evaluator,
//! `binding/mod.rs` and `eval/mod.rs`): a name written as a value is a LET name or LAMBDA
//! parameter in scope (the innermost, regardless of case), else a defined name; a name written as
//! a call is a built-in function first (Excel 16.0, 2026-10-23:
//! `=LET(gcd,LAMBDA(a,b,a+b),gcd(48,36))` is GCD's 12), else a LET name or parameter holding a
//! LAMBDA, else a defined name. The file forms Excel writes are read too: `_xlfn.` before a
//! function, `_xlpm.` before a LET name or LAMBDA parameter, `_xlop.` before an optional LAMBDA
//! parameter, `_xlfn.SINGLE(x)` for `@x` and `_xlfn.ANCHORARRAY(x)` for `x#` (OxFml's
//! `binding/excel_prefix.rs`, measured on Excel 16.0 on 2026-09-15).

use super::entry::{GrammarRule, Rejection, check_entry};
use super::legacy::Place;
use super::{
    Admission, CompiledPlan, FormulaForm, Instruction, Literal, NameTarget, PlanCache, Target,
    UserFunctionSource,
};
use crate::parse_formula;
use crate::reference::{
    BindError, BoundName, ExternalBookRef, ExternalOperand, FormulaAnchor, NameBindingProof,
    NameDefinition, NameScope, ReferenceCatalog, ReferenceNotation, ReferenceOperand, SheetTarget,
    TableLookup, bind_references, external_name_parts, external_operand, qualified_call,
    qualified_name, qualified_sheet_call,
};
use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, SyntaxTree, TextSpan, Token, TokenKind};
use calc_func::value::{CellKey, ExcelText, SheetId, WorksheetErrorCode};
use calc_func::{Notation, ParameterClass, catalogue};
use std::collections::HashMap;
use std::sync::Arc;

/// Why a formula did not compile: a claim about Excel ([`CompileError::Rejected`]), a gap of
/// this compiler ([`CompileError::NotModelled`]), or a reference binding refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileError {
    /// Excel's formula entry refuses this formula too ([`check_entry`]): a claim, scored against
    /// Excel like a value.
    Rejected {
        /// Source span of the rejected entry.
        span: TextSpan,
        /// Excel entry rule that refused the formula.
        rule: Rejection,
    },
    /// A construct this compiler does not model: a typed refusal.
    NotModelled {
        /// Source span of the unsupported construct.
        span: TextSpan,
        /// Compiler capability missing for this construct.
        gap: Gap,
    },
    /// A reference that binding refused.
    Reference {
        /// Source span of the reference.
        span: TextSpan,
        /// Reason the reference could not bind.
        error: BindError,
    },
}

/// What [`CompileError::NotModelled`] does not model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gap {
    /// Formula syntax this compiler does not lower yet: `construct` says what it is and `owner`
    /// names the work package that owns it.
    Construct {
        /// Description of the unsupported construct.
        construct: &'static str,
        /// Work package responsible for the construct.
        owner: &'static str,
    },
    /// No catalogue entry is written this way: a function the catalogue does not hold yet, or a
    /// name Excel does not know (whose `#NAME?` result is not modelled either).
    UnknownFunction {
        /// Function name as written in the formula.
        spelling: String,
    },
    /// A number literal whose Excel value is not modelled: more than 15 significant digits
    /// (which Excel rounds to 15 at entry), beyond binary64's range, or in or below its subnormal
    /// range. Owned by bead dc-m3u (numeric text policy).
    NumberLiteral,
}

impl CompileError {
    /// The span the error names.
    pub fn span(&self) -> TextSpan {
        match self {
            CompileError::Rejected { span, .. }
            | CompileError::NotModelled { span, .. }
            | CompileError::Reference { span, .. } => *span,
        }
    }

    /// The rule Excel's entry refuses the formula by, for a rejection.
    pub fn rejection(&self) -> Option<Rejection> {
        match self {
            CompileError::Rejected { rule, .. } => Some(*rule),
            _ => None,
        }
    }

    /// The work package that owns a construct this compiler does not lower.
    pub fn owner(&self) -> Option<&'static str> {
        match self {
            CompileError::NotModelled {
                gap: Gap::Construct { owner, .. },
                ..
            } => Some(owner),
            _ => None,
        }
    }
}

/// A rejection by the grammar's syntax rule at `span`.
fn syntax(span: TextSpan) -> CompileError {
    CompileError::Rejected {
        span,
        rule: Rejection::Grammar(GrammarRule::Syntax),
    }
}

/// A rejection by the grammar rule `rule` at `span`.
fn grammar(span: TextSpan, rule: GrammarRule) -> CompileError {
    CompileError::Rejected {
        span,
        rule: Rejection::Grammar(rule),
    }
}

/// A name no catalogue entry is written as.
fn unknown(span: TextSpan, spelling: String) -> CompileError {
    CompileError::NotModelled {
        span,
        gap: Gap::UnknownFunction { spelling },
    }
}

/// The work package that owns the refusals of the constructs this module lowers and does not
/// model: L1 (dc-mzk) lowered them, and L3 (dc-m3u) took over its open refusals.
const OWNER: &str = "dc-b1l";

/// The work package that owns the defined names a catalogue does not model.
const NAMES_OWNER: &str = "dc-b1l";

/// Work package L3, which owns tables, 3-D references, names with relative references and the
/// calls of names no defined name holds.
const L3: &str = "dc-b1l";

/// How many defined names deep one name's formula may use another's while it is lowered.
pub const MAX_NAME_NESTING: usize = 32;

/// Compiles the formula `tree` in its legacy form ([`FormulaForm::Legacy`]), as a user enters it:
/// [`compile_with`] under that form.
///
/// It reads the formula as a user enters it: a function is written by its plain name, and also
/// with recognized file prefixes. Use [`compile_loaded`] for formula text stored in a workbook file.
pub fn compile(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(
        tree,
        false,
        FormulaForm::Legacy,
        notation,
        anchor,
        catalog,
        cache,
        None,
    )
}

/// [`compile`] for a formula whose text is as a file stores it (the text of a worksheet's `<f>`
/// element, as the document model holds every formula), in its legacy form, the form of every
/// formula a file holds without dynamic-array cell metadata: a call that writes, without the
/// prefix `_xlfn.`, a function a file stores with that prefix ([`calc_func::FilePrefix::Xlfn`]) is
/// an unknown name to Excel's load, and gives `#NAME?` where it is called, whatever its arguments,
/// which are not compiled. Every other formula compiles as [`compile`] compiles it.
pub fn compile_loaded(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(
        tree,
        true,
        FormulaForm::Legacy,
        notation,
        anchor,
        catalog,
        cache,
        None,
    )
}

/// [`compile_loaded`] in the form `form`: an array formula a file holds is compiled in the
/// dynamic-array form, which lifts as an array formula does.
pub fn compile_loaded_with(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    form: FormulaForm,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(tree, true, form, notation, anchor, catalog, cache, None)
}

/// Compiles the formula `tree`, as a user enters it, in the form `form`, its references read in
/// `notation` and bound for a formula anchored at `anchor` through `catalog`, and returns the plan
/// `cache` holds for its normal form.
///
/// The plan does not depend on the anchor: binding gives each relative coordinate as an offset
/// from it, so the same formula copied to another anchor compiles to the same plan. Each call
/// lowers the tree and binds its references; the cache only shares the resulting plan. A defined
/// name the formula uses is compiled into the plan from the definition `catalog` gives, so a plan
/// holds the names' formulas as they were when it was compiled.
pub fn compile_with(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    form: FormulaForm,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(tree, false, form, notation, anchor, catalog, cache, None)
}

/// Compiles with caller-owned user functions, without depending on their execution engines.
/// Plans hold checked slots and generations; evaluation receives the callable table through its services.
#[allow(clippy::too_many_arguments)]
pub fn compile_with_functions(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    form: FormulaForm,
    functions: &crate::CallableTable,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(
        tree,
        false,
        form,
        notation,
        anchor,
        catalog,
        cache,
        Some((&functions.bindings(), true)),
    )
}

/// [`compile_loaded_with`] with the caller's current user-function registry.
#[allow(clippy::too_many_arguments)]
pub fn compile_loaded_with_functions(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    form: FormulaForm,
    functions: &crate::CallableTable,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(
        tree,
        true,
        form,
        notation,
        anchor,
        catalog,
        cache,
        Some((&functions.bindings(), true)),
    )
}

/// Compile against the executable-free projection of the current callable table.
/// The catalog decides unresolved-call behavior: a lookup projection does not prove
/// that every workbook macro or external provider has been represented.
#[allow(clippy::too_many_arguments)]
pub fn compile_loaded_with_bindings(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    form: FormulaForm,
    functions: &crate::CallableBindings,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_as(
        tree,
        true,
        form,
        notation,
        anchor,
        catalog,
        cache,
        Some((functions, false)),
    )
}

/// [`compile_loaded_with_bindings`] for the evaluation trace (dc-dnbcq.1): the plan also holds each
/// value-pushing node's source span, so an evaluation with an observer is shown each node
/// ([`EvaluationObserver::evaluated`]). The plan is its own allocation, never a cache's.
pub fn compile_loaded_traced_with_bindings(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    form: FormulaForm,
    functions: &crate::CallableBindings,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_analyzed_as(
        tree,
        true,
        form,
        notation,
        anchor,
        catalog,
        &mut PlanCache::new(),
        Some((functions, false)),
        false,
        true,
        None,
    )
    .map(|analysis| analysis.plan)
}

/// Name-source evidence from the same lowering that creates the executable plan.
/// Spans and caller context never participate in semantic interning.
#[derive(Debug)]
pub struct NameAnalysis {
    /// Executable plan produced by the canonical compiler.
    pub plan: Arc<CompiledPlan>,
    /// Resolved or unresolved name occurrences retained with their source spans.
    pub uses: Vec<crate::reference::NameUse>,
}

#[allow(clippy::too_many_arguments)]
/// Compiles a stored formula and records its name occurrences for diagnostics.
pub fn analyze_loaded_names(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    form: FormulaForm,
    functions: &crate::CallableBindings,
) -> Result<NameAnalysis, CompileError> {
    compile_analyzed_as(
        tree,
        true,
        form,
        notation,
        anchor,
        catalog,
        cache,
        Some((functions, false)),
        true,
        false,
        None,
    )
}

fn compile_as(
    tree: &SyntaxTree,
    loaded: bool,
    form: FormulaForm,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    functions: Option<(&crate::CallableBindings, bool)>,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_analyzed_as(
        tree, loaded, form, notation, anchor, catalog, cache, functions, false, false,
        None,
    )
    .map(|analysis| analysis.plan)
}

/// [`compile_with_functions`] for the evaluation trace (dc-wupc4): the plan also holds, for each node that
/// pushes a value, its source span and the instruction that completes it, so an evaluation that
/// attaches an [`EvaluationObserver`] is shown each node as it runs
/// ([`EvaluationObserver::evaluated`]). The plan is its own allocation (a plan the cache shares
/// holds no spans, since formulas differing only in spacing share one); the nodes of a defined
/// name's formula are not traced, their spans being in another text.
pub fn compile_traced(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    form: FormulaForm,
    functions: Option<&crate::CallableTable>,
) -> Result<Arc<CompiledPlan>, CompileError> {
    let bindings = functions.map(|functions| functions.bindings());
    compile_analyzed_as(
        tree,
        false,
        form,
        notation,
        anchor,
        catalog,
        &mut PlanCache::new(),
        bindings.as_ref().map(|bindings| (bindings, true)),
        false,
        true,
        None,
    )
    .map(|analysis| analysis.plan)
}

/// [`compile_traced`] against bindings alone, for a workbook whose owner knows its callables but gives
/// this evaluation no runtime to call them.
pub fn compile_traced_with_bindings(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    form: FormulaForm,
    functions: &crate::CallableBindings,
) -> Result<Arc<CompiledPlan>, CompileError> {
    compile_analyzed_as(
        tree,
        false,
        form,
        notation,
        anchor,
        catalog,
        &mut PlanCache::new(),
        Some((functions, false)),
        false,
        true,
        None,
    )
    .map(|analysis| analysis.plan)
}

/// The cell a name stands for when it spells a label of the list: the column of that label in the
/// record the criterion is worked out for.
pub(super) type Labels<'l> =
    dyn Fn(&[u16]) -> Result<Option<ReferenceOperand>, calc_func::CallAbandoned> + 'l;

/// Compiles the formula of a D function's criterion as its cell compiles it, except that a name
/// neither the workbook nor a table holds is looked up in `labels`.
pub(super) fn compile_criterion(
    formula: &crate::reference::CellFormula<'_>,
    functions: Option<&crate::CallableTable>,
    labels: &Labels<'_>,
) -> Result<Arc<CompiledPlan>, CompileError> {
    let bindings = functions.map(|functions| functions.bindings());
    compile_analyzed_as(
        &parse_formula(&formula.text),
        true,
        formula.form,
        ReferenceNotation::A1,
        formula.anchor,
        &*formula.catalog,
        &mut PlanCache::new(),
        bindings.as_ref().map(|bindings| (bindings, false)),
        false,
        false,
        Some(labels),
    )
    .map(|analysis| analysis.plan)
}

/// [`compile_with`], or with `loaded` the text as a file stores it ([`compile_loaded`]).
fn compile_analyzed_as(
    tree: &SyntaxTree,
    loaded: bool,
    form: FormulaForm,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
    cache: &mut PlanCache,
    functions: Option<(&crate::CallableBindings, bool)>,
    collect_name_uses: bool,
    trace: bool,
    labels: Option<&Labels<'_>>,
) -> Result<NameAnalysis, CompileError> {
    if let Err(rejection) = check_entry(tree, loaded) {
        return Err(CompileError::Rejected {
            span: rejection.span,
            rule: rejection.rule,
        });
    }
    let Some(expression) = tree.expression() else {
        return Err(syntax(tree.root().span()));
    };
    let mut lowering = Lowering {
        form,
        anchor,
        catalog,
        labels,
        functions: functions.map(|(bindings, _)| bindings),
        complete_registry: functions.is_some_and(|(_, complete)| complete),
        sites: HashMap::new(),
        blocks: vec![Vec::new()],
        references: Vec::new(),
        wrapped: Vec::new(),
        externals: Vec::new(),
        notation,
        in_name: false,
        name_ranges: Vec::new(),
        gives_references: Vec::new(),
        scope: Vec::new(),
        floor: 0,
        names: HashMap::new(),
        name_bindings: Vec::new(),
        callable_bindings: Vec::new(),
        registered: Vec::new(),
        name_context: crate::reference::NameEvaluationContext::for_formula(anchor),
        name_uses: collect_name_uses.then(Vec::new),
        last_name: None,
        last_name_sheet: None,
        nesting: 0,
        loaded,
        trace: trace.then(Vec::new),
    };
    let sites = sites(tree, notation, anchor, catalog);
    lowering.lower_root(expression, sites, 0, true, Place::Value)?;
    let whole = lowering.whole_blocks(expression)?;
    let mut plan = CompiledPlan {
        whole,
        blocks: lowering
            .blocks
            .into_iter()
            .map(Vec::into_boxed_slice)
            .collect(),
        references: lowering.references.into_boxed_slice(),
        wrapped: lowering.wrapped.into_boxed_slice(),
        externals: lowering.externals.into_boxed_slice(),
        name_bindings: lowering.name_bindings.into_boxed_slice(),
        callable_bindings: lowering.callable_bindings.into_boxed_slice(),
        registered: lowering.registered.into_boxed_slice(),
        name_ranges: lowering.name_ranges.into_boxed_slice(),
        trace: {
            let mut marks = lowering.trace.unwrap_or_default();
            marks.sort_by_key(|mark| (mark.block, mark.at));
            marks.into_boxed_slice()
        },
        form,
        indirect_spill_anchor: form == FormulaForm::Dynamic,
        over_numbers: false,
        over_plain: false,
        user_calls: false,
    };
    plan.over_numbers = plan.is_over_numbers();
    plan.over_plain = plan.is_over_plain();
    plan.user_calls = plan.blocks.iter().flatten().any(|instruction| matches!(instruction, Instruction::UserCall { .. }));
    if plan.calls().any(|call| matches!(call.spelling(), "OFFSET" | "INDEX"))
        && let Some(array) = super::legacy::indirect_spill_anchor(expression)
    {
        plan.indirect_spill_anchor = array;
    }
    Ok(NameAnalysis {
        plan: cache.share(plan),
        uses: lowering.name_uses.unwrap_or_default(),
    })
}

/// A site's binding and whether it takes the formula's row by implicit intersection.
type Site = (Result<ReferenceOperand, BindError>, bool);

type Sites = HashMap<TextSpan, Site>;

#[derive(Clone, Copy)]
enum Position {
    Call,
    Value,
}

enum Resolved {
    BuiltIn(calc_func::FunctionCallTarget<'static>),
    Local(u32),
    Defined(NameDefinition),
    Table(TableLookup),
    Registered(crate::CallableHandle),
    Reference,
    Unknown,
}

fn sites(
    tree: &SyntaxTree,
    notation: ReferenceNotation,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
) -> Sites {
    bind_references(tree, notation, anchor, catalog)
        .into_iter()
        .map(|site| (site.span, (site.binding, site.this_row)))
        .collect()
}

struct Lowering<'c> {
    form: FormulaForm,
    anchor: FormulaAnchor,
    catalog: &'c dyn ReferenceCatalog,
    /// The labels of the list a D function's criterion is compiled for.
    labels: Option<&'c Labels<'c>>,
    functions: Option<&'c crate::CallableBindings>,
    complete_registry: bool,
    /// The binder's sites of the tree being lowered, by span; each is taken once, by the node it
    /// spans.
    sites: Sites,
    blocks: Vec<Vec<Instruction>>,
    references: Vec<ReferenceOperand>,
    /// Whether each reference is placed with its relative offsets wrapping around the grid's
    /// edge: the references of a defined name's formula.
    wrapped: Vec<bool>,
    /// The external references, in the order compile met them (dc-ylr).
    externals: Vec<ExternalOperand>,
    /// The notation the formula's references are read in.
    notation: ReferenceNotation,
    /// Whether the references being bound now belong to a defined name's formula.
    in_name: bool,
    /// The blocks `[first, end)` each defined name's body was lowered into, nested ones inside.
    name_ranges: Vec<(usize, usize)>,
    /// The calls in a dynamic form that stand where a function takes a reference ([`Instruction::KeepReferences`]).
    gives_references: Vec<TextSpan>,
    /// The LET names and LAMBDA parameters in scope, innermost last, each with its local slot.
    scope: Vec<(String, u32)>,
    /// The first entry of `scope` the tree being lowered sees: a defined name's formula sees none
    /// of the formula that uses it.
    floor: usize,
    /// The block of each defined name compiled into the plan, by its upper-case spelling and
    /// definition.
    names: HashMap<
        (
            String,
            String,
            Option<calc_func::value::NameId>,
            Option<calc_func::value::SheetId>,
        ),
        NameTarget,
    >,
    name_bindings: Vec<NameBindingProof>,
    callable_bindings: Vec<crate::CallableBindingProof>,
    registered: Vec<(u64, usize)>,
    name_context: crate::reference::NameEvaluationContext,
    name_uses: Option<Vec<crate::reference::NameUse>>,
    last_name: Option<BoundName>,
    last_name_sheet: Option<calc_func::value::SheetId>,
    /// How many defined names' formulas are being lowered, one inside another.
    nesting: usize,
    /// Whether the formula's text is as a file stores it ([`compile_loaded`]).
    loaded: bool,
    /// The marks of a traced compile ([`compile_traced`]); `None` otherwise.
    trace: Option<Vec<super::TraceMark>>,
}

/// One step of the lowering, on the lowering's own stack: the steps a node pushes run in the
/// reverse order of their pushing, so it pushes the instruction that consumes its operands first
/// and its first operand last.
enum Task<'t> {
    /// Append to block `block` the instructions that push the value of `node`, which holds the
    /// place `place` of a legacy formula. `tail` says whether that value is the formula's result
    /// for the check of a final `+` or `-`: the root expression only. Parentheses, a prefix sign,
    /// the arguments of every call (IF's, IFS's, CHOOSE's and IFERROR's included) and LET's result
    /// end it. Excel adjusts only the formula's root operation (dc-b1l, measured in Excel
    /// 16.0.20430 through COM on 2026-10-25, `Range.Formula2`): `=IF(TRUE,(1+7*POWER(2,-52))-1)`,
    /// `=IFS(TRUE,...)` and `=CHOOSE(1,...)` are 7*2^-52, as `=IFERROR(0.5-0.4-0.1,1)` is
    /// -2.7755575615628914e-17 (bead dc-ibp2's capture).
    Lower {
        node: &'t SyntaxNode,
        tail: bool,
        block: usize,
        place: Place,
    },
    /// Append `instruction` to block `block`, after its operands' instructions.
    Emit {
        block: usize,
        instruction: Instruction,
    },
    /// Keep a direct FORMULATEXT source's reference extent for INDEX.
    IndexSource { block: usize },
    /// Intersect the operand just lowered into block `block` when it is a defined name.
    NamedOperand { block: usize },
    /// Append to block `block` the check of the formula's final `+` or `-`, written `operator`.
    FinalSumCheck { block: usize, operator: &'t Token },
    /// Append to block `block` the store of the value on top of the stack into the next local,
    /// and bring `name` into scope as that local: a LET name after its value.
    Declare { block: usize, name: String },
    /// Bring `name` into scope as the next local without storing anything: a LAMBDA parameter,
    /// which the call fills.
    Bind { name: String },
    /// Take the last `.0` names out of scope.
    Unbind(usize),
    /// Records that the node at `span` completes at the last instruction of `block`, unless it
    /// added none since `start` (dc-wupc4).
    Mark {
        block: usize,
        start: usize,
        span: TextSpan,
        kind: SyntaxKind,
    },
}

impl<'c> Lowering<'c> {
    /// Which blocks read an array held in a cell whole ([`CompiledPlan::reads_whole`]), for the
    /// formula `expression`.
    fn whole_blocks(&self, expression: &SyntaxNode) -> Result<Box<[bool]>, CompileError> {
        let names = |wanted: fn(&str) -> bool| {
            self.blocks.iter().flatten().any(|instruction| match instruction {
                Instruction::Call { target, .. }
                | Instruction::LazyCall { target, .. }
                | Instruction::Function(target) => wanted(target.0.spelling()),
                _ => false,
            })
        };
        // INDEX boxes a single value it gives as a whole row or column. A rank of AGGREGATE and a match type given as a
        // range are its first cell in an array formula and the one of the formula's row in any other (ms-rankcut-*).
        if !names(|spelling| matches!(spelling, "GROUPBY" | "PIVOTBY" | "INDEX" | "AGGREGATE" | "MATCH")) {
            return Ok(Box::default());
        }
        let definition = |_: Option<&str>, name: &str| {
            let folded = calc_func::value::fold_workbook_name(name);
            self.names.keys().find(|key| key.0 == folded).map(|key| key.1.as_str())
        };
        let everywhere = names(calc_catalogue::arguments::shows_answer_over_whole)
            || self.form == FormulaForm::Dynamic
                && crate::array_form::walk(expression, crate::array_form::Question::ReadsWhole, &definition, &[])
                    .map(|walked| walked.inside || walked.several)
                    .map_err(|_| unsupported(expression.span(), "a formula nested more deeply than this package walks", OWNER))?;
        let mut whole = vec![everywhere; self.blocks.len()];
        // A LAMBDA's body, and the blocks below it.
        let mut below: Vec<usize> = Vec::new();
        for instruction in self.blocks.iter().flatten() {
            if let Instruction::Lambda { block, .. } = instruction {
                below.push(*block);
            }
        }
        while let Some(block) = below.pop() {
            whole[block] = true;
            for instruction in &self.blocks[block] {
                if let Instruction::LazyCall { first_block, argc, .. } = instruction {
                    below.extend(*first_block..first_block + argc);
                }
            }
        }
        Ok(whole.into_boxed_slice())
    }

    /// Resolve one name through the catalogue and the caller-owned layers in Excel's order.
    fn resolve(&mut self, text: &str, position: Position, span: TextSpan) -> Resolved {
        let function = catalogue()
            .resolve_surface(Notation::Call, file_function(text))
            .ok();
        if matches!(position, Position::Call) {
            if let Some(target) = function {
                return Resolved::BuiltIn(target);
            }
            if file_unprefixed(text).len() != text.len() {
                return Resolved::Unknown;
            }
            if self.sites.contains_key(&span) {
                return Resolved::Reference;
            }
        }
        if let Some(slot) = self.local(&parameter_key(text)) {
            return Resolved::Local(slot);
        }
        let scope = NameScope::Formula(self.name_context.lookup_sheet());
        let definition = self.lookup_name(text, scope, span);
        if !matches!(definition, NameDefinition::Unknown) {
            return Resolved::Defined(definition);
        }
        if matches!(position, Position::Value) {
            let table = self.catalog.table(text);
            if matches!(table, TableLookup::Found(_)) {
                return Resolved::Table(table);
            }
        }
        if matches!(position, Position::Call) {
            self.watch_callable(None, text);
        }
        if let Some(handle) = self
            .functions
            .and_then(|functions| functions.bind(None, text))
        {
            return Resolved::Registered(handle);
        }
        if matches!(position, Position::Value) && !self.loaded {
            if let Some(target) = function {
                return Resolved::BuiltIn(target);
            }
        }
        Resolved::Unknown
    }

    /// The local slot the next name brought into scope takes.
    fn depth(&self) -> u32 {
        u32::try_from(self.scope.len() - self.floor).expect("fewer than 2^32 locals")
    }

    /// The slot of the innermost LET name or LAMBDA parameter `key` in scope.
    fn local(&self, key: &str) -> Option<u32> {
        self.scope[self.floor..]
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, slot)| *slot)
    }

    /// Whether `node` is a range or a defined name, in parentheses or not.
    fn is_reference(&self, node: &SyntaxNode) -> bool {
        match node.kind() {
            SyntaxKind::GroupingExpr => node.child_nodes().next().is_some_and(|inner| self.is_reference(inner)),
            SyntaxKind::IdentifierExpr => self.local(&parameter_key(&node.text())).is_none(),
            kind => matches!(kind, SyntaxKind::RangeExpr | SyntaxKind::QualifiedReferenceExpr),
        }
    }

    /// How a call at `place` admits a range or an array given to a single-value parameter.
    fn admission(&self, place: Place) -> Admission {
        match self.form {
            FormulaForm::Dynamic => match place {
                Place::Array | Place::ArrayAggregate | Place::Lambda => Admission::Lift,
                Place::Value | Place::Aggregate | Place::Unknown => Admission::LiftUnlessHeld,
            },
            FormulaForm::Legacy => place.admission(),
        }
    }

    /// Where a legacy formula intersects a range and lifts an array, Excel intersects a defined name
    /// under an operator or given to a parameter that takes one value, whatever its formula gives (Excel
    /// 16.0.20625, dc-o5wvo, Years the name `=SEQUENCE(4)` or `={1;2;3;4}`, Hour a number: `Range.Formula`
    /// `=SUM(Years*Hour)` reads back as `=SUM(@Years*@Hour)`, `=SUM(+Owed)` as `=SUM(+@Owed)`,
    /// `=SUM(ABS(Owed))` as `=SUM(ABS(@Owed))`, `=SUM(IFERROR(Owed,0))` as `=SUM(IFERROR(@Owed,0))` and `=SUM(IF(TRUE,Owed*1))` as `=SUM(IF(TRUE,@Owed*1))`,
    /// each taking the first value; `=SUMPRODUCT(Owed*2)` stays and takes all).
    fn take_operand(&self, operand: &SyntaxNode, place: Place, block: usize, tasks: &mut Vec<Task<'_>>) {
        // An ordinary formula takes one value of a range in the body of a LAMBDA too; a parameter has its `@` in the text:
        // `=SUM(MAP(B2:B4,LAMBDA(x,@x+@C2:C4)))` (Excel 16.0.20729, engine case shown-lambda-helpers).
        if self.form == FormulaForm::Legacy
            && place == Place::Lambda
            && super::legacy::spelled_reference_is_range(operand) == Some(true)
        {
            tasks.push(Task::Emit { block, instruction: Instruction::Implicit });
        }
        if self.form == FormulaForm::Legacy && place == Place::Aggregate {
            // `=SUM(TAKE(B2:B4,3)+1)` adds three cells (Excel 16.0.20729, engine cases ms-typehash-take and -drop).
            if gives_a_value(operand) {
                tasks.push(Task::Emit { block, instruction: Instruction::WholeReference });
            }
            tasks.push(Task::NamedOperand { block });
        }
    }

    /// Lowers `expression`, whose reference sites are `sites`, into block `block`, and each
    /// argument of a lazy call or LAMBDA body inside it into the block it is given, in source
    /// order.
    fn lower_root(
        &mut self,
        expression: &SyntaxNode,
        sites: Sites,
        block: usize,
        tail: bool,
        place: Place,
    ) -> Result<(), CompileError> {
        let outer = std::mem::replace(&mut self.sites, sites);
        let mut tasks = vec![Task::Lower {
            node: expression,
            tail,
            block,
            place,
        }];
        let mut outcome = Ok(());
        while let Some(task) = tasks.pop() {
            let step = match task {
                Task::Lower {
                    node,
                    tail,
                    block,
                    place,
                } => {
                    if self.trace.is_some() && self.nesting == 0 {
                        tasks.push(Task::Mark {
                            block,
                            start: self.blocks[block].len(),
                            span: node.span(),
                            kind: node.kind(),
                        });
                    }
                    self.expression(node, tail, block, place, &mut tasks)
                }
                Task::Mark {
                    block,
                    start,
                    span,
                    kind,
                } => {
                    let len = self.blocks[block].len();
                    if len > start && let Some(trace) = self.trace.as_mut() {
                        trace.push(super::TraceMark {
                            block,
                            at: len - 1,
                            span,
                            kind,
                            binding: None,
                        });
                    }
                    Ok(())
                }
                Task::Emit { block, instruction } => {
                    self.blocks[block].push(instruction);
                    Ok(())
                }
                Task::NamedOperand { block } => {
                    if matches!(self.blocks[block].last(), Some(Instruction::Name(_))) {
                        self.blocks[block].push(Instruction::ImplicitName);
                    }
                    Ok(())
                }
                Task::IndexSource { block } => {
                    match self.blocks[block].last_mut() {
                        Some(Instruction::FormulaTextSource { boxed, .. }) => *boxed = true,
                        Some(Instruction::Call { target, argc: 1, retain, .. })
                            if target.0.id() == calc_catalogue::ported::host_facts::FORMULATEXT =>
                        {
                            *retain = true;
                            self.blocks[block].push(Instruction::FormulaTextSource {
                                boxed: true,
                                own_cell: false,
                            });
                        }
                        _ => {}
                    }
                    Ok(())
                }
                Task::FinalSumCheck { block, operator } => {
                    final_sum_check(operator, &mut self.blocks[block])
                }
                Task::Declare { block, name } => {
                    let last = self.blocks[block].len().checked_sub(1);
                    if let (Some(last), Some(trace)) = (last, self.trace.as_mut())
                        && let Some(mark) = trace
                            .iter_mut()
                            .rev()
                            .find(|mark| mark.block == block)
                        && mark.at == last
                        && mark.binding.is_none()
                    {
                        mark.binding = Some(name.clone());
                    }
                    let slot = self.depth();
                    self.blocks[block].push(Instruction::Store(slot));
                    self.scope.push((name, slot));
                    Ok(())
                }
                Task::Bind { name } => {
                    let slot = self.depth();
                    self.scope.push((name, slot));
                    Ok(())
                }
                Task::Unbind(count) => {
                    let keep = self.scope.len() - count;
                    self.scope.truncate(keep);
                    Ok(())
                }
            };
            if let Err(error) = step {
                outcome = Err(error);
                break;
            }
        }
        self.sites = outer;
        outcome
    }

    /// Lowers `node` into block `block`: a leaf at once, and an operation as the tasks that lower
    /// its operands and then emit it, pushed onto `tasks`. `tail` and `place` are as
    /// [`Task::Lower`] says.
    fn expression<'t>(
        &mut self,
        node: &'t SyntaxNode,
        tail: bool,
        block: usize,
        place: Place,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        let span = node.span();
        match node.kind() {
            SyntaxKind::NumberLiteralExpr => {
                if !self.reference(node, block)? {
                    self.blocks[block].push(Instruction::Literal(number(node)?));
                }
            }
            SyntaxKind::IdentifierExpr => {
                if !self.reference(node, block)? {
                    let text = only_token(node).map(Token::text).unwrap_or_default();
                    if text.contains('[') {
                        // A bracket group binding left alone: `[y]` outside a LAMBDA's
                        // parameters and outside every table. Excel 16.0.20430 (2026-10-25,
                        // dc-10y) reads each such identifier of a file's formula in a cell
                        // outside every table as #REF!: `SUM([Qty])` as `SUM(#REF!)`, and
                        // `[@Qty]`, `SUM([#All])`, `[[Qty]]`, `[Qty]+1`, `ISREF([Qty])` (FALSE),
                        // `IFERROR([Qty],5)` (5) and `SUM([Qty],1)` likewise. (`x[1]`, also
                        // #REF! there, binds as a table x the workbook does not hold, which
                        // stays refused.)
                        self.blocks[block].push(Instruction::Literal(Literal::Error(
                            WorksheetErrorCode::Ref,
                        )));
                        return Ok(());
                    }
                    if text.eq_ignore_ascii_case("TRUE") {
                        self.blocks[block].push(Instruction::Literal(Literal::Logical(true)));
                    } else if text.eq_ignore_ascii_case("FALSE") {
                        self.blocks[block].push(Instruction::Literal(Literal::Logical(false)));
                    } else if let Some(slot) = self.local(&parameter_key(text)) {
                        self.blocks[block].push(Instruction::Local(slot));
                    } else if let Some(function) = without_prefix(text, calc_catalogue::FUNCTION_VALUE_PREFIX) {
                        // dc-h9u: a function named where a LAMBDA value is taken, as a file
                        // stores it.
                        let target = catalogue()
                            .resolve_surface(Notation::Call, file_function(function))
                            .map(Target)
                            .map_err(|_| unknown(span, text.to_owned()))?;
                        self.blocks[block].push(Instruction::Function(target));
                    } else {
                        let scope = NameScope::Formula(self.name_context.lookup_sheet());
                        // A function typed bare where a LAMBDA value is taken (Excel 16.0.20527,
                        // UI30: `=MAP({1,2,3},SUM)`, `=BYROW(A1:B2,SUM)`) is the function's value
                        // when no defined name has the text; a VBA or add-in function of that
                        // name, or of any bare name, is #VALUE! there, and one named like a
                        // built-in shadows it. A file stores the value as `_xleta.SUM`, so a
                        // bare identifier of a loaded formula stays a name. The bare name of a C API add-in's
                        // function is a hidden name for its register ID (Excel XLL SDK, xlfRegister), which
                        // PyXLL's arguments of the type `function` take. Where the formula calls that number, it
                        // calls the function (Excel 16.0.20729: `=LET(g,F,g(4))`, `=LAMBDA(f,f(4))(F)` and
                        // `=LET(g,F+0,g(4))` are `F(4)`; `=MAP({1,2},F)` is #VALUE!).
                        let id = |handle| self.functions.and_then(|functions| functions.register_id(handle));
                        if self.functions.and_then(|functions| functions.bind(None, text)).and_then(id).is_some()
                            && let Resolved::Registered(handle) = self.resolve(text, Position::Value, span)
                            && let Some(id) = self.functions.and_then(|functions| functions.register_id(handle))
                        {
                            self.watch_callable(None, text);
                            if !self.registered.iter().any(|(held, _)| *held == id) {
                                self.registered.push((id, self.blocks.len()));
                                self.blocks.push(vec![Instruction::UserCall {
                                    name: calc_func::value::fold_workbook_name(text),
                                    binding: Some(handle),
                                    source: None,
                                    argc: super::FRAME_ARGUMENTS,
                                }]);
                            }
                            self.blocks[block].push(Instruction::Literal(Literal::Number(f64::to_bits(id as f64))));
                            return Ok(());
                        }
                        if !self.loaded {
                            match self.resolve(text, Position::Value, span) {
                                Resolved::Registered(_) => {
                                    self.blocks[block].push(Instruction::Literal(Literal::Error(
                                        WorksheetErrorCode::Value,
                                    )));
                                    return Ok(());
                                }
                                Resolved::BuiltIn(target) => {
                                    self.blocks[block].push(Instruction::Function(Target(target)));
                                    return Ok(());
                                }
                                Resolved::Table(table) => {
                                    debug_assert!(matches!(table, TableLookup::Found(_)));
                                }
                                _ => {}
                            }
                        }
                        self.defined_name(text, scope, span, block)?;
                    }
                }
            }
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                if let Some((book, call)) = qualified_call(node) {
                    let sheet = qualified_sheet_call(node)
                        .and_then(|(sheet, _)| self.catalog.sheet_named(&sheet));
                    return self.qualified_user_call(book, call, sheet, span, block, tasks);
                }
                if !self.reference(node, block)? {
                    // dc-g9q: `[0]!Name`, a defined name qualified by the formula's own workbook,
                    // as a file stores one: the name as the formula's sheet sees it.
                    if let Some(name) = own_workbook_name(node) {
                        let scope = NameScope::Formula(self.name_context.lookup_sheet());
                        self.defined_name(name.text(), scope, span, block)?;
                        return Ok(());
                    }
                    if let Some((book, sheet, name)) = external_name_parts(node) {
                        return self.external_name(&book, sheet.as_deref(), &name, span, block);
                    }
                    let Some((sheet, name)) = qualified_name(node) else {
                        return Err(unsupported(span, "a sheet-qualified name", OWNER));
                    };
                    if name.text().contains('[') {
                        return Err(unsupported(
                            span,
                            "a sheet-qualified structured reference",
                            L3,
                        ));
                    }
                    let Some(sheet) = self.catalog.sheet_named(&sheet) else {
                        return Err(CompileError::Reference {
                            span,
                            error: BindError::UnknownSheet { name: sheet },
                        });
                    };
                    // A quoted name, as Excel shows a name A1 text would read as a reference
                    // (`D!'A1'`).
                    let text = name.text();
                    let text = match text.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')) {
                        Some(quoted) => quoted.replace("''", "'"),
                        None => text.to_owned(),
                    };
                    self.defined_name(&text, NameScope::Sheet(sheet), span, block)?;
                }
            }
            SyntaxKind::RangeExpr => {
                if !self.reference(node, block)? {
                    let mut operands = node.child_nodes();
                    let (Some(left), Some(right)) = (operands.next(), operands.next()) else {
                        return Err(syntax(span));
                    };
                    tasks.push(Task::Emit {
                        block,
                        instruction: Instruction::Range,
                    });
                    for operand in [right, left] {
                        self.lower_reference_operand(operand, block, place, tasks);
                    }
                }
            }
            SyntaxKind::TrimRangeExpr => {
                // dc-h9u: TRIMRANGE of the range, with both trim arguments 1 (`.:`, leading),
                // 2 (`:.`, trailing) or 3 (`.:.`, both).
                let operator: String = node
                    .children()
                    .iter()
                    .filter_map(|child| match child {
                        SyntaxChild::Token(token) => Some(token.text()),
                        SyntaxChild::Node(_) => None,
                    })
                    .collect();
                let Some(mode) = calc_catalogue::unheld::trim_reference_mode(&operator) else {
                    return Err(syntax(span));
                };
                let mode = f64::from(mode);
                let target = catalogue()
                    .resolve(calc_catalogue::offset::TRIMRANGE)
                    .map(Target)
                    .map_err(|_| syntax(span))?;
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Call {
                        target,
                        argc: 3,
                        retain: false,
                        synthetic: false,
                        admission: self.admission(place),
                    },
                });
                for _ in 0..2 {
                    tasks.push(Task::Emit {
                        block,
                        instruction: Instruction::Literal(Literal::Number(f64::to_bits(mode))),
                    });
                }
                if !self.reference(node, block)? {
                    let mut operands = node.child_nodes();
                    let (Some(left), Some(right)) = (operands.next(), operands.next()) else {
                        return Err(syntax(span));
                    };
                    tasks.push(Task::Emit {
                        block,
                        instruction: Instruction::Range,
                    });
                    for operand in [right, left] {
                        self.lower_reference_operand(operand, block, place, tasks);
                    }
                }
            }
            SyntaxKind::IntersectionExpr => {
                let mut operands = node.child_nodes();
                let (Some(left), Some(right)) = (operands.next(), operands.next()) else {
                    return Err(syntax(span));
                };
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Intersect,
                });
                for operand in [right, left] {
                    self.lower_reference_operand(operand, block, place, tasks);
                }
            }
            SyntaxKind::UnionExpr => {
                let operands: Vec<&SyntaxNode> = node.child_nodes().collect();
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Union(operands.len()),
                });
                for operand in operands.into_iter().rev() {
                    self.lower_reference_operand(operand, block, place, tasks);
                }
            }
            SyntaxKind::QuotedIdentifierExpr => {
                // Excel shows a name that A1 text would read as a reference in quotes (`'B3'`, the
                // name B3 of a formula it read in R1C1, crate::reference::read_entry_in_r1c1);
                // typed, a quoted name is refused ([`super::reading`]).
                let quoted = only_token(node).map(Token::text).unwrap_or_default();
                let Some(name) = quoted.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')) else {
                    return Err(syntax(span));
                };
                let scope = NameScope::Formula(self.name_context.lookup_sheet());
                self.defined_name(&name.replace("''", "'"), scope, span, block)?;
            }
            SyntaxKind::StringLiteralExpr => {
                self.blocks[block].push(Instruction::Literal(text(node)?))
            }
            SyntaxKind::ErrorLiteralExpr => {
                let code = only_token(node)
                    .and_then(Token::error_code)
                    .ok_or(syntax(span))?;
                self.blocks[block].push(Instruction::Literal(Literal::Error(code)));
            }
            SyntaxKind::ArrayLiteralExpr => {
                self.blocks[block].push(Instruction::Literal(array(node)?));
            }
            SyntaxKind::OmittedArgExpr => self.blocks[block].push(Instruction::Omitted),
            SyntaxKind::GroupingExpr => {
                let inner = node.child_nodes().next().ok_or(syntax(span))?;
                tasks.push(Task::Lower {
                    node: inner,
                    tail: false,
                    block,
                    place,
                });
            }
            SyntaxKind::BinaryExpr => {
                let (left, operator, right) = match node.children() {
                    [
                        SyntaxChild::Node(left),
                        SyntaxChild::Token(operator),
                        SyntaxChild::Node(right),
                    ] => (left, operator, right),
                    _ => return Err(syntax(span)),
                };
                let target = target(Notation::Infix, operator)?;
                let final_sum =
                    tail && matches!(operator.kind(), TokenKind::Plus | TokenKind::Minus);
                if final_sum {
                    tasks.push(Task::FinalSumCheck { block, operator });
                }
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Call {
                        target,
                        argc: 2,
                        retain: final_sum,
                        synthetic: false,
                        admission: self.admission(place),
                    },
                });
                for operand in [right, left] {
                    self.take_operand(operand, place, block, tasks);
                    tasks.push(Task::Lower {
                        node: operand,
                        tail: false,
                        block,
                        place: place.operand(),
                    });
                }
            }
            SyntaxKind::PrefixExpr => {
                let (operator, operand) = match node.children() {
                    [SyntaxChild::Token(operator), SyntaxChild::Node(operand)] => {
                        (operator, operand)
                    }
                    _ => return Err(syntax(span)),
                };
                if operator.kind() == TokenKind::At {
                    tasks.push(Task::Emit {
                        block,
                        instruction: Instruction::Implicit,
                    });
                    // What the sign stands before is read at its own place: `=SUM(@CHOOSE({1},A1,A1+1))` is A1 (Excel
                    // 16.0.20729, engine case ms-matchgrid-choice).
                    tasks.push(Task::Lower {
                        node: operand,
                        tail: false,
                        block,
                        place,
                    });
                    return Ok(());
                }
                let target = target(Notation::Prefix, operator)?;
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Call {
                        target,
                        argc: 1,
                        retain: false,
                        synthetic: false,
                        admission: self.admission(place),
                    },
                });
                self.take_operand(operand, place, block, tasks);
                // Excel does not adjust a sum under a prefix sign: `=-((1+7*POWER(2,-52))-1)` is
                // -7*2^-52 (dc-b1l).
                tasks.push(Task::Lower {
                    node: operand,
                    tail: false,
                    block,
                    place: place.operand(),
                });
            }
            SyntaxKind::PostfixExpr => {
                let (operand, operator) = match node.children() {
                    [SyntaxChild::Node(operand), SyntaxChild::Token(operator)] => {
                        (operand, operator)
                    }
                    _ => return Err(syntax(span)),
                };
                if operator.kind() == TokenKind::Hash {
                    tasks.push(Task::Emit {
                        block,
                        instruction: Instruction::Spill,
                    });
                    tasks.push(Task::Lower {
                        node: operand,
                        tail: false,
                        block,
                        place: Place::Unknown,
                    });
                    return Ok(());
                }
                let target = target(Notation::Postfix, operator)?;
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Call {
                        target,
                        argc: 1,
                        retain: false,
                        synthetic: false,
                        admission: self.admission(place),
                    },
                });
                tasks.push(Task::Lower {
                    node: operand,
                    tail: false,
                    block,
                    place: place.operand(),
                });
            }
            SyntaxKind::CallExpr => self.call(node, tail, block, place, tasks)?,
            SyntaxKind::InvokeExpr => {
                let (callee, list) = match node.children() {
                    [SyntaxChild::Node(callee), SyntaxChild::Node(list)] => (callee, list),
                    _ => return Err(syntax(span)),
                };
                let arguments: Vec<&SyntaxNode> = list.child_nodes().collect();
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Invoke {
                        argc: arguments.len(),
                    },
                });
                for argument in arguments.into_iter().rev() {
                    self.lower_given_value(argument, block, Place::Unknown, tasks);
                }
                tasks.push(Task::Lower {
                    node: callee,
                    tail: false,
                    block,
                    place,
                });
            }
            // The parser gives each of these a diagnostic, refused above, or never places them
            // under an expression.
            SyntaxKind::MissingExpr
            | SyntaxKind::UnsupportedExpr
            | SyntaxKind::FormulaRoot
            | SyntaxKind::ArgumentList => return Err(syntax(span)),
        }
        Ok(())
    }

    /// A call by name, lowered into block `block`: LET, LAMBDA and the file forms of `@` and `#`;
    /// a catalogue function, whose eager arguments are pushed in order before the call and whose
    /// lazy arguments each become a block of their own, run only when the function asks for it;
    /// or a call of the LAMBDA value a LET name, LAMBDA parameter or defined name holds.
    fn call<'t>(
        &mut self,
        node: &'t SyntaxNode,
        tail: bool,
        block: usize,
        place: Place,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        let span = node.span();
        let (name, list) = match node.children() {
            [SyntaxChild::Token(name), SyntaxChild::Node(list)] => (name, list),
            _ => return Err(syntax(span)),
        };
        let arguments: Vec<&SyntaxNode> = list.child_nodes().collect();
        let argc = arguments.len();
        if let Some(procedure) =
            without_prefix(name.text(), calc_catalogue::USER_DEFINED_FUNCTION_PREFIX)
        {
            return self.forced_user_call(name, procedure, &arguments, block, tasks);
        }
        let spelling = file_unprefixed(name.text());
        let prefixed = spelling.len() != name.text().len();
        match binding_call(spelling) {
            Some(BindingCall::Let) => {
                return self.let_call(span, &arguments, tail, block, place, tasks);
            }
            Some(BindingCall::Lambda) => {
                return self.lambda(span, &arguments, block, place, tasks);
            }
            None => {}
        }
        if let Some(operator) = catalogue().resolve_operator_alias(spelling) {
            let [operand] = arguments[..] else {
                return Err(syntax(span));
            };
            let instruction = match operator.notation() {
                Notation::Prefix => Instruction::Implicit,
                Notation::Postfix => Instruction::Spill,
                _ => return Err(syntax(span)),
            };
            tasks.push(Task::Emit { block, instruction });
            tasks.push(Task::Lower {
                node: operand,
                tail: false,
                block,
                place: if operator.notation() == Notation::Prefix { place } else { Place::Unknown },
            });
            return Ok(());
        }
        // dc-h9u: a trim reference as a file stores it (Excel 16.0.20527 saves `C1:.C20` as
        // `_xlfn._TRO_TRAILING(C1:C20)`, `C1.:C20` as `_TRO_LEADING` and `C1.:.C20` as
        // `_TRO_ALL`): TRIMRANGE of the range with both trim arguments 2, 1 or 3.
        let trim = calc_catalogue::unheld::trim_reference_file_mode(spelling).map(f64::from);
        if let (true, Some(mode)) = (prefixed, trim) {
            let [operand] = arguments[..] else {
                return Err(syntax(span));
            };
            let target = catalogue()
                .resolve(calc_catalogue::offset::TRIMRANGE)
                .map(Target)
                .map_err(|_| syntax(span))?;
            tasks.push(Task::Emit {
                block,
                instruction: Instruction::Call {
                    target,
                    argc: 3,
                    retain: false,
                    synthetic: false,
                    admission: self.admission(place),
                },
            });
            for _ in 0..2 {
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::Literal(Literal::Number(f64::to_bits(mode))),
                });
            }
            tasks.push(Task::Lower {
                node: operand,
                tail: false,
                block,
                place: place.argument(
                    target.0.spelling(),
                    0,
                    Some(ParameterClass::Reference),
                    false,
                ),
            });
            return Ok(());
        }
        let resolved = self.resolve(name.text(), Position::Call, name.span());
        let target = match resolved {
            Resolved::BuiltIn(target) => Target(target),
            other => {
                return self.named_call(
                    name,
                    unknown(name.span(), name.text().to_owned()),
                    other,
                    &arguments,
                    block,
                    tasks,
                );
            }
        };
        // The Lists-in-Cells functions (FLATTEN, HAS, HASALL, HASANY) are names Excel 16.0.20625
        // does not hold, as a file's call of them loads: #NAME? from the name alone, whatever the
        // arguments and however many, the formula text kept (sweep280 cfr2 N11 and whole r7 arr1:
        // `=HASANY(#REF!,1)`, `=FLATTEN()`, `=HASALL(D2,A4,1,2,3,4,5)` and `=HAS(G1:G3,1)` over
        // three errors are #NAME?, `=ERROR.TYPE(HAS(1,1))` 5). So until an Excel with lists in
        // cells; their version-3 kernels stay deferred (dc-nk93).
        let unheld_list = matches!(
            target.0.implementation(),
            calc_func::Implementation::Deferred { class: calc_func::Deferral::ListsInCells }
        );
        if unheld_list || self.loaded && unknown_on_load(name.text(), target) {
            self.blocks[block].push(Instruction::Literal(Literal::Error(
                WorksheetErrorCode::Name,
            )));
            return Ok(());
        }
        // Excel's entry check, which [`check_entry`] made on the whole formula before lowering
        // began; asked again here for a defined name's formula, which it does not read.
        let forms: Vec<calc_func::OperandForm> = arguments
            .iter()
            .map(|argument| super::entry::operand_form(argument, self.loaded))
            .collect();
        if let Err(rule) = target.0.check_entry(&forms) {
            return Err(CompileError::Rejected {
                span,
                rule: Rejection::Function {
                    function: target.0.id(),
                    rule,
                },
            });
        }
        let spelled = target.0.spelling();
        if let calc_func::EntryKind::HostRoute { provider, route } = target.0.kind()
            && (route != calc_func::HostRouteKind::Rtd || !prefixed)
        {
            // A change of the host route rebinds this plan.
            self.watch_callable(Some(provider), spelled);
            if self
                .functions
                .is_some_and(|f| f.contains_for(Some(provider), spelled))
            {
                self.user_call(
                    spelled,
                    Some(UserFunctionSource {
                        book: ExternalBookRef::Number(0),
                        target: Some(provider.to_owned()),
                    }),
                    &arguments,
                    block,
                    tasks,
                );
                return Ok(());
            }
        }
        // A host route without its provider, or a deferred built-in, is a typed refusal.
        let target = call_target(name)?;
        let demand = target.0.argument_demand();
        let lazy = demand.is_lazy();
        let value_place = place.argument(spelled, 0, Some(ParameterClass::Value), lazy);
        let admission = self.admission(value_place);
        let mut three_d: Vec<Option<Vec<Instruction>>> = Vec::with_capacity(argc);
        for (index, argument) in arguments.iter().enumerate() {
            match self
                .three_d_argument(argument, target, index, argc, !lazy, self.form == FormulaForm::Legacy && place == Place::Value)
                .transpose()?
            {
                Some(ThreeD::CallIs(code)) => {
                    self.blocks[block].push(Instruction::Literal(Literal::Error(code)));
                    return Ok(());
                }
                Some(ThreeD::Arguments(instructions)) => three_d.push(Some(instructions)),
                None => three_d.push(None),
            }
        }
        if !lazy {
            // Excel writes `@` before ROW and COLUMN in a legacy formula, except where an array is
            // taken (dc-b1l, measured in Excel 16.0.20430 on 2026-10-25: `Range.Formula`
            // `=SUM(ROW(B3:B5))` reads back as `=SUM(@ROW(B3:B5))`, 3, and
            // `=MATCH(4,ROW(B3:B5),0)` as `=MATCH(4,@ROW(B3:B5),0)`, #N/A; `=SUMPRODUCT(ROW(B3:B5))`
            // and `=ROWS(ROW(B3:B5))` keep no `@`, 12 and 3). FILTERXML behaves
            // likewise: catalogue dcuar_text!D1293 captures SUM(FILTERXML(...))
            // as the first matching node, rather than the sum of all nodes.
            if self.form == FormulaForm::Legacy
                && !matches!(place, Place::Array | Place::Lambda)
                && target.0.traits().intersect_legacy_result
            {
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::ImplicitResult,
                });
            }
            // A 3-D reference spread over one argument per sheet adds arguments.
            let spread: usize = three_d
                .iter()
                .flatten()
                .map(|instructions| instructions.len() - 1)
                .sum();
            // A function that answers per cell, row or column of its reference, as an array of its
            // shape (the catalogue's `shaped_by_reference`: FORMULATEXT, ISFORMULA, ROW and COLUMN),
            // keeps that shape where a formula takes an array (ROWS's,
            // COLUMNS's and INDEX's array, down through operators and the value parameters of
            // eager functions): there a reference held as a cell gives an array of one too
            // ([`Instruction::FormulaTextSource`]), while an area of one cell gives its one value,
            // as everywhere else (Excel 16.0.20625, sweep280 lookup r13 C-cols, D-cols, E-cols, H-cols,
            // I-cols and r14 A-kind, E2 a constant: `=COLUMNS(+FORMULATEXT(E2))`,
            // `=COLUMNS(FORMULATEXT(E2)&"")`, `=COLUMNS(LEN(FORMULATEXT(E2)))`, `=ROWS(+FORMULATEXT(Z1))`,
            // `=ROWS(ISFORMULA(E2)/0)` and `=ROWS(-ROW(E2)/0)` are 1, while `=ROWS(-FORMULATEXT(E2:E2))`,
            // `=ROWS(-ROW(E2:E2)/0)`, `=COLUMNS(SUM(FORMULATEXT(E2)))`, `=COLUMNS(CHOOSE(1,FORMULATEXT(E2)))`,
            // `=ROWS(TRANSPOSE(FORMULATEXT(E2)))`, `=COLUMNS(IF(TRUE,FORMULATEXT(E2)))` and
            // `=COLUMNS(LET(f,FORMULATEXT(E2),f))` are #N/A or #DIV/0!, `=TYPE(+FORMULATEXT(E2))` is 16; a
            // reference holding an error is no array there: `=COLUMNS(G2+0)` over `=NA()` is #N/A).
            // Given no reference, ROW and COLUMN read the formula's own cell, a cell held as a
            // cell, and keep its shape alike (Excel 16.0.20625, cfr2 fx-fn-bhq-4:
            // `=COLUMNS(ROW()/0)`, `=ROWS(-COLUMN()/0)` and `=COLUMNS(LEN(ROW())/0)` are 1, as
            // `=ROWS(-ROW(E2)/0)` is).
            let cells_shaped = place == Place::Array
                && argc <= 1
                && spread == 0
                && target.0.traits().shaped_by_reference;
            if cells_shaped {
                tasks.push(Task::Emit {
                    block,
                    instruction: Instruction::FormulaTextSource {
                        boxed: false,
                        own_cell: argc == 0,
                    },
                });
            }
            tasks.push(Task::Emit {
                block,
                instruction: Instruction::Call {
                    target,
                    argc: argc + spread,
                    retain: cells_shaped && argc == 1,
                    synthetic: false,
                    admission,
                },
            });
            if matches!(target.0.id(), calc_catalogue::lookup::INDEX | calc_catalogue::lookup::XLOOKUP)
                && (self.gives_references.contains(&span)
                    // What a name gives stays a reference, also where a list of one place chooses it: ISREF of the name
                    // `=INDEX(B1:B2,FILTER(A1,C1))` is TRUE and `B1:Name` a range (Excel 16.0.20729, engine cases
                    // ms-lastrows-arrayrow and -filtertwo).
                    || self.in_name && tail && target.0.id() == calc_catalogue::lookup::INDEX)
                // N over a call makes one array of the positions: `=SUM(INDEX(A1:A3,N(IF(1,{1;2;3}))))` adds all three
                // (Excel 16.0.20729, engine case ms-csefit-coerce).
                && !arguments.iter().skip(1).any(|argument| over_a_call(argument, "N"))
            {
                tasks.push(Task::Emit { block, instruction: Instruction::KeepReferences });
            }
            for (index, argument) in arguments.into_iter().enumerate().rev() {
                if let Some(instructions) = three_d[index].take() {
                    for instruction in instructions.into_iter().rev() {
                        tasks.push(Task::Emit { block, instruction });
                    }
                    continue;
                }
                if index == 0 && target.0.id() == calc_catalogue::lookup::INDEX {
                    tasks.push(Task::IndexSource { block });
                }
                // SWITCH's and TAKE's answers are values there: `=TYPE(SWITCH(1,1,A1:A2))` and
                // `=TYPE(TAKE(A1:A3,2))` are 64, stored as ordinary formulas (Excel 16.0.20625, dc-i2k9s).
                if place != Place::Lambda
                    && target.0.legacy_place(index).is_some_and(|legacy| {
                        legacy.intersects_reference(place == Place::Array)
                            // `=COUNTIF(B2#,@B2#)` takes one value of it, `=TYPE(B2#)` all.
                            && (!gives_a_value(argument)
                                || self.form == FormulaForm::Legacy
                                    && legacy == calc_func::LegacyPlace::IntersectReference
                                    && place == Place::Value
                                    && super::legacy::fills_from_cell(argument))
                    })
                {
                    let takes_one =
                        self.form == FormulaForm::Legacy && calc_catalogue::arguments::takes_one_choice(spelled, index);
                    let one = takes_one && super::legacy::gives_a_choice(argument);
                    tasks.push(Task::Emit {
                        block,
                        instruction: if one { Instruction::Implicit } else { Instruction::ImplicitReference },
                    });
                    if takes_one {
                        tasks.push(Task::NamedOperand { block });
                    }
                }
                // In a name OFFSET takes of a range of offsets the one in the row of the formula's cell, as an
                // ordinary formula does: `=OFFSET($B$1,$A$2:$A$3,0,2)` is #VALUE! in row 1 (Excel 16.0.20729, engine
                // cases ms-lastrows-aligned and -location). A name there is taken as the range it stands for, with its sheet or without.
                if self.in_name && index > 0 && target.0.id() == calc_catalogue::offset::OFFSET && self.is_reference(argument) {
                    tasks.push(Task::Emit { block, instruction: Instruction::ImplicitOffset });
                }
                let class = target.0.parameter_class(index);
                let under = place.argument(spelled, index, class, false);
                if class == Some(ParameterClass::Value) {
                    self.take_operand(argument, under, block, tasks);
                } else if self.form == FormulaForm::Dynamic
                    && argument.kind() == SyntaxKind::CallExpr
                    && super::runs_for_each_reference(target, index)
                {
                    self.gives_references.push(argument.span());
                }
                tasks.push(Task::Lower {
                    node: argument,
                    tail: false,
                    block,
                    place: under,
                });
            }
            return Ok(());
        }
        let first_block = self.blocks.len();
        self.blocks.resize_with(first_block + argc, Vec::new);
        tasks.push(Task::Emit {
            block,
            instruction: Instruction::LazyCall {
                target,
                first_block,
                argc,
                admission,
                // At the root as below an aggregate: a range that goes along with an array is taken whole, and one value
                // of the result is shown.
                lifted_admission: self.admission(if place == Place::Value { Place::Aggregate } else { place }),
                fallback_reference: tail
                    && (place == Place::Lambda || self.in_name)
                    && demand == calc_func::ArgumentDemand::FallbackOnError,
            },
        });
        for (index, argument) in arguments.into_iter().enumerate().rev() {
            if let Some(instructions) = three_d[index].take() {
                for instruction in instructions.into_iter().rev() {
                    tasks.push(Task::Emit {
                        block: first_block + index,
                        instruction,
                    });
                }
                continue;
            }
            let class = target.0.parameter_class(index);
            let under = place.argument(spelled, index, class, true);
            if class == Some(ParameterClass::Value) {
                self.take_operand(argument, under, first_block + index, tasks);
            }
            tasks.push(Task::Lower {
                node: argument,
                tail: false,
                block: first_block + index,
                place: under,
            });
        }
        Ok(())
    }

    /// Keep the binding fact for a call so a changed VBA project or add-in can rebind the plan.
    fn watch_callable(&mut self, provider: Option<&str>, name: &str) {
        let proof = crate::CallableBindingProof {
            provider: provider.map(str::to_owned),
            name: calc_func::value::fold_workbook_name(name),
            bound: self.functions.and_then(|f| f.bind(provider, name)),
            non_function: provider.is_none()
                && self.functions.is_some_and(|f| f.is_non_function(name)),
        };
        if !self.callable_bindings.contains(&proof) {
            self.callable_bindings.push(proof);
        }
    }
    /// A call written `_xludf.<procedure>(...)`. In a loaded file it names the user function
    /// `procedure` and never the built-in of that name (Excel 16.0.20527 reopening local.xlsm:
    /// `_xludf.SUM(2)` and `_xludf.ACOT(2)` run the VBA procedures, 202 and 302, beside the
    /// built-ins' 2 and 0.4636; stripped.xlsx, the same book without VBA, gives #NAME?). With no
    /// such registration it is an unknown call. Entered, the prefix is part of an unknown name:
    /// Excel gives #NAME? for a typed `=_xludf.SUM(2)` (VBA_UDF_NAMES_IN_FILES.md section 3).
    fn forced_user_call<'t>(
        &mut self,
        name: &Token,
        procedure: &str,
        arguments: &[&'t SyntaxNode],
        block: usize,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        if self.loaded {
            self.watch_callable(None, procedure);
            if self
                .functions
                .is_some_and(|functions| functions.contains_for(None, procedure))
            {
                self.user_call(procedure, None, arguments, block, tasks);
                return Ok(());
            }
        }
        if !self.loaded
            || self.complete_registry
            || self.catalog.unknown_calls_are_names()
            || self
                .functions
                .is_some_and(|f| f.is_non_function(procedure) || f.holds_workbook_project())
        {
            self.blocks[block].push(Instruction::Literal(Literal::Error(
                WorksheetErrorCode::Name,
            )));
            return Ok(());
        }
        Err(unknown(name.span(), name.text().to_owned()))
    }

    fn named_call<'t>(
        &mut self,
        name: &Token,
        unknown: CompileError,
        resolved: Resolved,
        arguments: &[&'t SyntaxNode],
        block: usize,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        let spelling = file_unprefixed(name.text());
        // In a workbook, an unrecognised future-function name follows the same
        // #NAME? policy as an ordinary unknown call (Excel 16.0.20527, HJD D12).
        // Keep refusals for reserved prefixes and functions known only to the file table.
        if spelling.len() != name.text().len()
            && (!self.loaded
                || calc_catalogue::FILE_NAME_PREFIXES
                    .iter()
                    .any(|prefix| without_prefix(spelling, prefix).is_some())
                || calc_catalogue::file_prefix(&spelling.to_ascii_uppercase()).is_some())
        {
            return Err(unknown);
        }
        if let Resolved::Reference = resolved {
            let (operand, this_row) = self
                .sites
                .remove(&name.span())
                .expect("the resolved reference");
            // Use the existing reference invocation route: it produces #REF!
            // without looking up a same-spelled VBA procedure or dereferencing
            // a cell to seek a closure. Keep the ordinary argument lowering.
            let operand = operand.map_err(|error| CompileError::Reference {
                span: name.span(),
                error,
            })?;
            self.push_reference(operand, this_row, block);
        } else if let Resolved::Local(slot) = resolved {
            self.blocks[block].push(Instruction::Local(slot));
        } else {
            match resolved {
                Resolved::Defined(NameDefinition::Formula(definition)) => {
                    let name_block = self.name_block(name.text(), &definition, name.span())?;
                    self.blocks[block].push(Instruction::Name(name_block));
                }
                // A defined name's formula may call the functions of the macro language that a cell's may not.
                Resolved::Unknown if self.in_name && {
                    self.watch_callable(Some(crate::callable::MACRO_FUNCTIONS), spelling);
                    self.functions.is_some_and(|f| f.contains_for(Some(crate::callable::MACRO_FUNCTIONS), spelling))
                } => {
                    let source = UserFunctionSource {
                        book: ExternalBookRef::Number(0),
                        target: Some(crate::callable::MACRO_FUNCTIONS.to_owned()),
                    };
                    self.user_call(spelling, Some(source), arguments, block, tasks);
                    return Ok(());
                }
                // No defined name: Excel's #NAME? when the workbook can hold no function of its
                // own (Excel 16.0, 2026-10-23: `=FOO(1)` is #NAME? and `=IFERROR(FOO(1),3)` is
                // 3) or when a known procedure cannot be called from a cell (dc-tey4.5).
                // The arguments are not evaluated: Excel's #NAME? comes from the name alone.
                Resolved::Registered(handle) => {
                    debug_assert_eq!(
                        self.functions
                            .and_then(|functions| functions.bind(None, spelling)),
                        Some(handle)
                    );
                    self.user_call(spelling, None, arguments, block, tasks);
                    return Ok(());
                }
                Resolved::Unknown
                    if self.complete_registry
                        || self.catalog.unknown_calls_are_names()
                        || self.functions.is_some_and(|f| {
                            f.is_non_function(spelling) || f.holds_workbook_project()
                        }) =>
                {
                    self.blocks[block].push(Instruction::Literal(Literal::Error(
                        WorksheetErrorCode::Name,
                    )));
                    return Ok(());
                }
                _ => return Err(unknown),
            }
        }
        tasks.push(Task::Emit {
            block,
            instruction: Instruction::Invoke {
                argc: arguments.len(),
            },
        });
        for argument in arguments.iter().rev() {
            self.lower_given_value(argument, block, Place::Unknown, tasks);
        }
        Ok(())
    }

    /// Pushes the task that lowers `node`, a value a LAMBDA is given, a LET name's value or LET's
    /// calculation, into block `block`. A 3-D reference goes through there to the function that is
    /// given it at last (Excel 16.0.20729, engine cases ms-inorder-let and -lambda:
    /// `=SUM(LET(t,1,North:East!A1))` and `=LAMBDA(t,SUM(t))(North:East!A1)` sum both sheets), and as
    /// the formula's own value it is #VALUE! (dc-b1l, Excel 16.0.20527 through Touchstone,
    /// 2026-11-16, cell-context family three-d: `=LAMBDA(x,x)(Ja:Ma!A1)`, `=LET(x,1,Ja:Ma!A1)`),
    /// where elsewhere it is #REF!.
    fn lower_given_value<'t>(
        &mut self,
        node: &'t SyntaxNode,
        block: usize,
        place: Place,
        tasks: &mut Vec<Task<'t>>,
    ) {
        if let Some((operand, wrapped)) = self.span_operand(node) {
            let instruction = match self.push_span(operand, wrapped) {
                Some((first, count)) => Instruction::Reference3D { first, count },
                None => Instruction::Literal(Literal::Error(WorksheetErrorCode::Ref)),
            };
            tasks.push(Task::Emit { block, instruction });
            return;
        }
        tasks.push(Task::Lower {
            node,
            tail: false,
            block,
            place,
        });
    }

    fn user_call<'t>(
        &mut self,
        name: &str,
        source: Option<UserFunctionSource>,
        arguments: &[&'t SyntaxNode],
        block: usize,
        tasks: &mut Vec<Task<'t>>,
    ) {
        tasks.push(Task::Emit {
            block,
            instruction: Instruction::UserCall {
                binding: self.functions.and_then(|functions| {
                    functions.bind(source.as_ref().and_then(|s| s.target.as_deref()), name)
                }),
                name: calc_func::value::fold_workbook_name(name),
                source,
                argc: arguments.len(),
            },
        });
        for argument in arguments.iter().rev() {
            tasks.push(Task::Lower {
                node: argument,
                tail: false,
                block,
                place: Place::Unknown,
            });
        }
    }

    fn qualified_user_call<'t>(
        &mut self,
        book: ExternalBookRef,
        call: &'t SyntaxNode,
        sheet: Option<SheetId>,
        qualified_span: TextSpan,
        block: usize,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        let span = call.span();
        let name = call.tokens().into_iter().next().ok_or(syntax(span))?;
        // A name edit replaces the complete qualifier and callee, leaving its
        // argument list in place. Recording only the token would duplicate the
        // sheet qualifier when the existing rewrite supplies a qualified name.
        let name_span = TextSpan::covering(qualified_span, name.span());
        let list = call.child_nodes().next().ok_or(syntax(span))?;
        let arguments: Vec<_> = list.child_nodes().collect();
        let own = book == ExternalBookRef::Number(0)
            || match &book {
                ExternalBookRef::File(name) => self
                    .catalog
                    .workbook_name()
                    .is_some_and(|held| calc_func::value::workbook_names_equal(held, name)),
                _ => false,
            };
        if sheet.is_some() && (own || self.catalog.external_function_target(&book).is_some()) {
            return Err(unsupported(
                span,
                "a call qualifier naming both a sheet and a workbook provider",
                "dc-hsa5.6",
            ));
        }
        let target = if own || sheet.is_some() {
            None
        } else {
            Some(
                self.catalog
                    .external_function_target(&book)
                    .ok_or_else(|| {
                        unsupported(
                            span,
                            "a user function whose provider link is unresolved",
                            "dc-snz.9",
                        )
                    })?,
            )
        };
        if own || sheet.is_some() {
            let scope = sheet
                .map(NameScope::Sheet)
                .unwrap_or_else(|| NameScope::Formula(self.name_context.lookup_sheet()));
            match self.lookup_name(name.text(), scope, name_span) {
                NameDefinition::Formula(definition) => {
                    let name_block = self.name_block(name.text(), &definition, name_span)?;
                    self.blocks[block].push(Instruction::Name(name_block));
                    tasks.push(Task::Emit {
                        block,
                        instruction: Instruction::Invoke {
                            argc: arguments.len(),
                        },
                    });
                    for argument in arguments.iter().rev() {
                        tasks.push(Task::Lower {
                            node: argument,
                            tail: false,
                            block,
                            place: Place::Unknown,
                        });
                    }
                    return Ok(());
                }
                NameDefinition::NotModelled => {
                    return Err(unsupported(
                        span,
                        "a qualified function name",
                        if sheet.is_some() {
                            "dc-hsa5.6"
                        } else {
                            "dc-snz.9"
                        },
                    ));
                }
                NameDefinition::Unknown if sheet.is_some() => {
                    return Err(unsupported(
                        span,
                        "a sheet-qualified callee without a defined name",
                        "dc-hsa5.6",
                    ));
                }
                NameDefinition::Unknown => {}
            }
        }
        if let Some(addin) = target
            .as_deref()
            .and_then(|library| catalogue().resolve_addin(library, name.text()))
        {
            tasks.push(Task::Emit {
                block,
                instruction: Instruction::Call {
                    target: Target(addin),
                    argc: arguments.len(),
                    retain: false,
                    synthetic: false,
                    admission: self.admission(Place::Unknown),
                },
            });
            for argument in arguments.iter().rev() {
                tasks.push(Task::Lower {
                    node: argument,
                    tail: false,
                    block,
                    place: Place::Unknown,
                });
            }
            return Ok(());
        }
        self.watch_callable(target.as_deref(), name.text());
        if self
            .functions
            .is_some_and(|f| f.contains_for(target.as_deref(), name.text()))
        {
            self.user_call(
                name.text(),
                Some(UserFunctionSource { book, target }),
                &arguments,
                block,
                tasks,
            );
        } else if self.complete_registry
            || (own
                && (self.catalog.unknown_calls_are_names()
                    || self.functions.is_some_and(|f| f.holds_workbook_project())))
            || (target.is_some() && self.functions.is_some_and(|f| f.holds_open_workbooks()))
        {
            // A workbook that can hold no function of its own gives its own qualified call
            // #NAME?, as it does an unqualified one (Excel 16.0.20527 reopening stripped.xlsx,
            // local.xlsm without its VBA: `stripped.xlsx!MyFunc(2)` and
            // `stripped.xlsx!Module1.MyFunc(2)` are #NAME?; VBA_UDF_NAMES_IN_FILES.md section 3).
            // A call whose link names a file no open workbook publishes the function from is
            // #NAME? where the host publishes every open workbook's project (section 2: with
            // neither provider open, all of consumer.xlsx's qualified calls). The miss is
            // watched: the provider opening at that path binds it.
            self.blocks[block].push(Instruction::Literal(Literal::Error(
                WorksheetErrorCode::Name,
            )));
        } else if self.functions.is_some() {
            // A failed qualified binding must remain eligible for registration changes.
            return Err(unknown(name.span(), name.text().to_owned()));
        } else {
            return Err(unsupported(
                span,
                "a workbook-qualified user function without a registry",
                "dc-snz.6",
            ));
        }
        Ok(())
    }

    /// `LET(name1, value1, [name2, value2, ...], calculation)`: each value is stored in a local
    /// of its own, in order, its name in scope for the values after it and for the calculation.
    /// Every value runs, whether or not a later expression uses it.
    fn let_call<'t>(
        &mut self,
        span: TextSpan,
        arguments: &[&'t SyntaxNode],
        tail: bool,
        block: usize,
        place: Place,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        let argc = arguments.len();
        if argc < 3 || argc.is_multiple_of(2) {
            return Err(grammar(span, GrammarRule::BindingArguments));
        }
        // In a legacy formula the calculation stands where the LET does: `=LET(x,B2#,@x+1)`,
        // `=LET(x,B2#,SUM(@x+1))` (Excel 16.0.20729, engine cases shown-spill and ms-typehash-let-ref). In a formula stored
        // as a dynamic array LET's calculation is at a place of its own, as the formula's root is, also
        // below a place that takes an array (Excel 16.0.20625, eval1 q15, q16, B the array {3;9;4} a
        // group's cell holds: `=LET(b,B,SUMPRODUCT(TYPE(b)))` 64, `=SUMPRODUCT(LET(b,B,TYPE(b)))` 1).
        let (given, place) = match (self.form, place) {
            // What a name is given stands there too: `=LET(t,WRAPCOLS(C1#,2,(B1,B2)),SUM(t))` (ms-delimgrid-unionlet).
            (FormulaForm::Legacy, _) => (place, place),
            (FormulaForm::Dynamic, Place::Lambda) => (Place::Unknown, Place::Lambda),
            (FormulaForm::Dynamic, _) => (Place::Unknown, Place::Value),
        };
        let pairs = argc / 2;
        tasks.push(Task::Unbind(pairs));
        tasks.push(Task::Emit {
            block,
            instruction: Instruction::HandOn,
        });
        // LET's result is not adjusted: `=LET(a,1,(1+7*POWER(2,-52))-a)` is 7*2^-52 (dc-b1l).
        let _ = tail;
        self.lower_given_value(arguments[argc - 1], block, place, tasks);
        for pair in (0..pairs).rev() {
            let name = self.declared_name(arguments[2 * pair])?;
            if name.1 {
                return Err(syntax(arguments[2 * pair].span()));
            }
            tasks.push(Task::Declare {
                block,
                name: name.0,
            });
            // A value left out is an omitted argument, as a LAMBDA's left-out argument is
            // (sweep280 money r17 NM1, Excel 16.0.20625: `=LET(x,,ISOMITTED(x))` is TRUE, and
            // `x` reads as blank: `=LET(x,,x+1)` 1, `=LET(x,,ISBLANK(x))` TRUE).
            self.lower_given_value(arguments[2 * pair + 1], block, given, tasks);
        }
        Ok(())
    }

    /// `LAMBDA([parameter1, ...], calculation)`: the LAMBDA value, its body lowered into a block
    /// of its own with its parameters in scope after the names it captures.
    fn lambda<'t>(
        &mut self,
        span: TextSpan,
        arguments: &[&'t SyntaxNode],
        block: usize,
        place: Place,
        tasks: &mut Vec<Task<'t>>,
    ) -> Result<(), CompileError> {
        let Some((body, parameters)) = arguments.split_last() else {
            return Err(grammar(span, GrammarRule::BindingArguments));
        };
        if body.kind() == SyntaxKind::OmittedArgExpr {
            return Err(syntax(body.span()));
        }
        let mut names = Vec::with_capacity(parameters.len());
        let mut required = 0;
        for parameter in parameters {
            let (name, optional) = self.declared_name(parameter)?;
            if names.contains(&name) {
                return Err(grammar(
                    parameter.span(),
                    GrammarRule::DuplicateLambdaParameter,
                ));
            }
            if optional {
                // A parameter after an optional one is optional too.
            } else if required == names.len() {
                required += 1;
            } else {
                return Err(syntax(parameter.span()));
            }
            names.push(name);
        }
        let _ = place;
        // The body is no legacy place, whatever place the LAMBDA has ([`Place::Lambda`]).
        let body_block = self.blocks.len();
        self.blocks.push(Vec::new());
        let captured = self.depth();
        self.blocks[block].push(Instruction::Lambda {
            block: body_block,
            params: u32::try_from(names.len()).expect("at most 253 parameters"),
            required: u32::try_from(required).expect("at most 253 parameters"),
            captured,
        });
        tasks.push(Task::Unbind(names.len()));
        // The final `+` or `-` of the body is adjusted near zero as a formula's is
        // ([`final_sum_check`]): Excel 16.0.20729 gives 0 for the third total of
        // `=SCAN(0,A1:A3,LAMBDA(t,v,t+v))` over 1E15, 0.125 and -1E15, and for REDUCE's (engine
        // cases gist-scan-plus, gist-scan-minus, gist-scan-direction).
        tasks.push(Task::Lower {
            node: body,
            tail: true,
            block: body_block,
            place: Place::Lambda,
        });
        for name in names.into_iter().rev() {
            tasks.push(Task::Bind { name });
        }
        Ok(())
    }

    /// The name a LET name or LAMBDA parameter node declares, upper case and without its file
    /// prefix, and whether it is optional (`[y]`, or `_xlop.y` in a file). A node that is no
    /// name, or whose name Excel does not declare ([`declarable`]), is refused as syntax Excel
    /// does not accept.
    fn declared_name(&mut self, node: &SyntaxNode) -> Result<(String, bool), CompileError> {
        let span = node.span();
        let refused = syntax(span);
        if node.kind() != SyntaxKind::IdentifierExpr {
            return Err(refused);
        }
        let text = only_token(node).map(Token::text).ok_or(refused.clone())?;
        let (name, optional) = declared_spelling(text);
        if optional {
            // An optional parameter, which a formula inside a table may also read as a
            // structured reference: as a parameter it is a name.
            self.sites.remove(&span);
        } else if self.sites.contains_key(&span) {
            return Err(refused);
        }
        if !declarable(name) {
            return Err(refused);
        }
        Ok((parameter_key(name), optional))
    }

    fn lookup_name(&mut self, name: &str, scope: NameScope, span: TextSpan) -> NameDefinition {
        let proof = self
            .catalog
            .name_binding(name, scope, self.name_context.definition);
        self.last_name = proof.as_ref().and_then(|proof| proof.resolved);
        if let Some(uses) = &mut self.name_uses {
            uses.push(crate::reference::NameUse {
                span,
                context: self.name_context,
                resolved: self.last_name,
            });
        }
        self.last_name_sheet = self
            .last_name
            .and_then(|name| match name.scope {
                calc_func::value::NameScope::Sheet(sheet) => Some(sheet),
                calc_func::value::NameScope::Workbook => self.name_context.definition_sheet,
            })
            .or_else(|| {
                if proof.is_none() {
                    match scope {
                        NameScope::Sheet(sheet) => Some(sheet),
                        _ => None,
                    }
                } else {
                    None
                }
            });
        if let Some(mut proof) = proof {
            proof.parent = self.name_context.definition;
            if !self.name_bindings.contains(&proof) {
                self.name_bindings.push(proof);
            }
        }
        self.catalog.defined_name(name, scope)
    }

    /// Pushes onto block `block` the value of the defined name `name` seen from `scope`: its
    /// formula's block, #NAME? when the workbook holds no such name, or the refusal of a name the
    /// catalogue cannot say.
    /// A defined name of another workbook (`[2]!Rate`, `'[2]Sheet'!Rate`, dc-9cyc, dc-x8v4): the
    /// reference the workbook's link to that book lists for it, read from the link's cache like
    /// any other external reference. A name the link does not list, or one that refers to
    /// anything but one reference, stays refused.
    fn external_name(
        &mut self,
        book: &ExternalBookRef,
        sheet: Option<&str>,
        name: &str,
        span: TextSpan,
        block: usize,
    ) -> Result<(), CompileError> {
        let refused = || unsupported(span, "a defined name of another workbook", OWNER);
        let Some(refers) = self.catalog.external_name(book, sheet, name) else {
            return Err(refused());
        };
        let refers = refers.strip_prefix('=').unwrap_or(&refers);
        if refers.eq_ignore_ascii_case("#REF!") {
            self.blocks[block].push(Instruction::Literal(Literal::Error(
                WorksheetErrorCode::Ref,
            )));
            return Ok(());
        }
        let spelled = match book {
            ExternalBookRef::Number(number) => number.to_string(),
            ExternalBookRef::File(file) => file.clone(),
        };
        let text = match refers.strip_prefix('\'') {
            Some(rest) => format!("='[{spelled}]{rest}"),
            None => format!("=[{spelled}]{refers}"),
        };
        let tree = parse_formula(&text);
        if !tree.diagnostics().is_empty() {
            return Err(refused());
        }
        let Some(expression) = tree.expression() else {
            return Err(refused());
        };
        let a1 = CellKey::new(self.name_context.lookup_sheet(), 1, 1).expect("A1 lies on the grid");
        match external_operand(expression, ReferenceNotation::A1, FormulaAnchor::new(a1)) {
            Some(operand) => {
                self.blocks[block].push(Instruction::External(self.externals.len()));
                self.externals.push(operand);
                Ok(())
            }
            None => Err(refused()),
        }
    }

    fn defined_name(
        &mut self,
        name: &str,
        scope: NameScope,
        span: TextSpan,
        block: usize,
    ) -> Result<(), CompileError> {
        match self.lookup_name(name, scope, span) {
            NameDefinition::Formula(definition) => {
                let name_block = self.name_block(name, &definition, span)?;
                self.blocks[block].push(Instruction::Name(name_block));
            }
            NameDefinition::Unknown => {
                // A table's name alone names its data rows (Excel 16.0, 2026-10-23:
                // `=ROWS(Sales)` is 3 and `=SUM(Sales)` sums the data rows; a file stores it as
                // `Sales[]`). Tables and defined names share one namespace.
                let table = match scope {
                    NameScope::Formula(_) => self.catalog.table(name),
                    NameScope::Sheet(_) => TableLookup::Unknown,
                };
                match table {
                    TableLookup::Found(table) => {
                        self.push_reference(table.data_body(), false, block);
                    }
                    TableLookup::Unknown | TableLookup::NotModelled => {
                        let label = match (scope, self.labels) {
                            (NameScope::Formula(_), Some(labels)) => {
                                let name: Vec<u16> = name.encode_utf16().collect();
                                labels(&name).map_err(|calc_func::CallAbandoned| {
                                    unsupported(span, "a name compared with a list's label", "dc-bto1m")
                                })?
                            }
                            _ => None,
                        };
                        match label {
                            Some(cell) => self.push_reference(cell, false, block),
                            None => self.blocks[block].push(Instruction::Literal(Literal::Error(
                                WorksheetErrorCode::Name,
                            ))),
                        }
                    }
                }
            }
            NameDefinition::NotModelled => {
                return Err(unsupported(span, "a defined name", NAMES_OWNER));
            }
        }
        Ok(())
    }

    /// The block of the defined name `name` whose formula is `definition`, compiled into the plan
    /// the first time the formula uses it. Its references are bound as a file stores them,
    /// relative to cell A1 of the formula's sheet, and placed at the formula's cell with each
    /// relative offset wrapping around the grid's edge
    /// ([`ReferenceOperand::instantiate_wrapped`]): Excel 16.0 (2026-10-23) stores `RC[-1]` as
    /// `Nm!XFD1` and reads `=LeftCell` in C3 as B3 and in A1 as XFD1.
    /// It sees no LET name or LAMBDA parameter of the formula that uses it. A name that uses
    /// itself is given its own block, so a LAMBDA a name holds may call that name.
    fn name_block(
        &mut self,
        name: &str,
        definition: &str,
        span: TextSpan,
    ) -> Result<NameTarget, CompileError> {
        let key = (
            calc_func::value::fold_workbook_name(name),
            definition.to_owned(),
            self.last_name.map(|name| name.id),
            self.last_name_sheet,
        );
        if let Some(block) = self.names.get(&key) {
            return Ok(*block);
        }
        if self.nesting >= MAX_NAME_NESTING {
            return Err(unsupported(
                span,
                "defined names nested more deeply than this package lowers",
                OWNER,
            ));
        }
        let bound = self.last_name;
        let definition_sheet = self.last_name_sheet;
        let text = if definition.starts_with('=') {
            definition.to_owned()
        } else {
            format!("={definition}")
        };
        let tree = parse_formula(&text);
        let refused = || unsupported(span, "a defined name whose formula does not compile", OWNER);
        if !tree.diagnostics().is_empty() {
            return Err(refused());
        }
        let Some(expression) = tree.expression() else {
            return Err(refused());
        };
        let a1 = CellKey::new(definition_sheet.unwrap_or(self.anchor.sheet()), 1, 1)
            .expect("A1 lies on the grid");
        let sites = sites(
            &tree,
            ReferenceNotation::A1,
            FormulaAnchor::new(a1),
            self.catalog,
        );
        let block = self.blocks.len();
        self.blocks.push(Vec::new());
        let target = NameTarget {
            block,
            binding: bound,
            definition_sheet,
        };
        self.names.insert(key, target);
        let child_context = self
            .name_context
            .child(target.binding.map(|name| name.id), definition_sheet);
        let name_context = std::mem::replace(&mut self.name_context, child_context);
        let floor = std::mem::replace(&mut self.floor, self.scope.len());
        let in_name = std::mem::replace(&mut self.in_name, true);
        self.nesting += 1;
        // Excel works a name's formula out as an array, also for a formula entered in the legacy way
        // (Excel 16.0.20625, dc-o5wvo, Owed the name `=Years*Hour`, Years `=SEQUENCE(4)`: `=SUM(Owed)`,
        // `=MAX(Owed)`, `=INDEX(Owed,2)` and `=ROWS(Owed)` entered through `Range.Formula` take all of
        // it, 10030, 4012, 2006 and 4).
        let form = std::mem::replace(&mut self.form, FormulaForm::Dynamic);
        // Its final `+` or `-` is adjusted near zero as a formula's is, also below another operation: with
        // `=A1+A2` in Total, 1E15 and -1E15 with 0.125 more, `=Total` and `=1*Total` are 0 (Excel 16.0.20729,
        // engine case near-zero-lambda).
        let lowered = self.lower_root(expression, sites, block, true, Place::Unknown);
        self.form = form;
        self.nesting -= 1;
        self.name_ranges.push((block, self.blocks.len()));
        self.in_name = in_name;
        self.floor = floor;
        self.name_context = name_context;
        lowered.map_err(|error| match error {
            CompileError::NotModelled { .. } => error,
            _ => refused(),
        })?;
        Ok(target)
    }

    /// Pushes onto block `block` the reference `node` binds to, when binding gave it a site;
    /// `false` when it is not a reference. A structured reference's `#This Row` is followed by
    /// implicit intersection. A 3-D reference here, where no function takes it, is #REF!: Excel
    /// 16.0 (2026-10-23) gives `=Ja:Ma!A1`, `=Ja:Ma!A1+1`, `=ABS(Ja:Ma!A1)` and
    /// `=IFERROR(Ja:Ma!A1,"e")` #REF!, #REF!, #REF! and "e".
    fn reference(&mut self, node: &SyntaxNode, block: usize) -> Result<bool, CompileError> {
        let span = node.span();
        match self.sites.remove(&span) {
            None => Ok(false),
            // dc-ylr: a reference to another workbook is a reference to the sheet the workbook's
            // link to that book caches, placed when the formula runs. A defined name's is bound
            // as a file stores it, relative to A1 of the formula's sheet, and wraps when placed.
            Some((Err(BindError::ExternalWorkbook), _)) => {
                let (notation, anchor) = if self.in_name {
                    let a1 = CellKey::new(self.name_context.lookup_sheet(), 1, 1)
                        .expect("A1 lies on the grid");
                    (ReferenceNotation::A1, FormulaAnchor::new(a1))
                } else {
                    (self.notation, self.anchor)
                };
                match external_operand(node, notation, anchor) {
                    Some(mut operand) => {
                        operand.wrapped = self.in_name;
                        self.blocks[block].push(Instruction::External(self.externals.len()));
                        self.externals.push(operand);
                        Ok(true)
                    }
                    None => Err(CompileError::Reference {
                        span,
                        error: BindError::ExternalWorkbook,
                    }),
                }
            }
            Some((Err(error), _)) => Err(CompileError::Reference { span, error }),
            Some((Ok(operand), _)) if matches!(operand.sheet, SheetTarget::Span { .. }) => {
                self.blocks[block].push(Instruction::Literal(Literal::Error(
                    WorksheetErrorCode::Ref,
                )));
                Ok(true)
            }
            Some((Ok(operand), this_row)) => {
                self.push_reference(operand, this_row, block);
                Ok(true)
            }
        }
    }

    /// Pushes the task that lowers `operand`, an operand of the range, intersection or union
    /// operator, into block `block`. A 3-D reference there is #VALUE! (Excel 16.0, 2026-10-23:
    /// `=SUM(Ja:Ma!A1:A2 Ja:Ma!A1)` is #VALUE!), where elsewhere it is #REF!.
    fn lower_reference_operand<'t>(
        &mut self,
        operand: &'t SyntaxNode,
        block: usize,
        place: Place,
        tasks: &mut Vec<Task<'t>>,
    ) {
        let span = operand.span();
        if let Some((Ok(bound), _)) = self.sites.get(&span)
            && matches!(bound.sheet, SheetTarget::Span { .. })
        {
            self.sites.remove(&span);
            tasks.push(Task::Emit {
                block,
                instruction: Instruction::Literal(Literal::Error(WorksheetErrorCode::Value)),
            });
            return;
        }
        // A name that gives several references gives its first one here: `=SUM(B1:Parts)` with Parts
        // `=OFFSET(B1,{0;1},0,2)` adds B1:B2, and so in a union and an intersection (Excel 16.0.20729, engine cases
        // ms-lastrows-*). Written in the formula itself the same call is #VALUE!.
        tasks.push(Task::NamedOperand { block });
        tasks.push(Task::Lower {
            node: operand,
            tail: false,
            block,
            place,
        });
    }

    /// Pushes `operand` onto block `block`, followed with `this_row` by what takes the formula's own
    /// row of it.
    fn push_reference(&mut self, mut operand: ReferenceOperand, this_row: bool, block: usize) {
        if self.in_name
            && operand.sheet == SheetTarget::Anchor
            && let Some(sheet) = self.name_context.definition_sheet
        {
            operand.sheet = SheetTarget::Sheet(sheet);
        }
        // One column of the formula's row is one cell; several stay the cells of that row
        // (`=SUM(Sales[[#This Row],[Jan]:[Mar]])`, on any column, in or beside the table). Of a table with one
        // data row implicit intersection would take that row anywhere, where a formula in another row has none
        // (#VALUE!; Excel 16.0.20729, engine case ms-columncalc-shrink).
        let across = match &operand.shape {
            crate::reference::ReferenceShape::Area { first, last } => first.column != last.column || first.row == last.row,
            crate::reference::ReferenceShape::Cell(_) => true,
            _ => false,
        };
        self.blocks[block].push(Instruction::Reference(self.references.len()));
        self.references.push(operand);
        self.wrapped.push(self.in_name);
        if this_row {
            self.blocks[block].push(if across { Instruction::ThisRow } else { Instruction::Implicit });
        }
    }

    /// The 3-D reference that the defined name `node` stands for, bound as [`Self::name_block`] binds a
    /// name's formula. As an argument it is what the reference itself is: with RegionData
    /// `=North:South!$B$2`, `=SUM(RegionData)`, `=SHEETS(RegionData)` and `=COUNT(RegionData)` read every
    /// sheet of it, also in parentheses and through a name that stands for that name, where the reference
    /// itself in parentheses is none (Excel 16.0.20729, engine cases creator-span-named, -retarget, -contract
    /// and spanwrap-functions).
    fn named_span(&mut self, node: &SyntaxNode) -> Option<ReferenceOperand> {
        self.span_of_name(node, self.name_context.lookup_sheet(), 0)
    }

    fn span_of_name(
        &mut self,
        node: &SyntaxNode,
        lookup: calc_func::value::SheetId,
        depth: usize,
    ) -> Option<ReferenceOperand> {
        if node.kind() == SyntaxKind::GroupingExpr {
            return self.span_of_name(node.child_nodes().next()?, lookup, depth);
        }
        let name = match node.kind() {
            SyntaxKind::IdentifierExpr => only_token(node)?.text(),
            SyntaxKind::QualifiedReferenceExpr => own_workbook_name(node)?.text(),
            _ => return None,
        };
        if depth == 0 && node.kind() == SyntaxKind::IdentifierExpr && self.local(&parameter_key(name)).is_some() {
            return None;
        }
        let scope = NameScope::Formula(lookup);
        // Few names hold one, so the rest are told apart before anything is parsed or noted as used.
        let NameDefinition::Formula(definition) = self.catalog.defined_name(name, scope) else {
            return None;
        };
        let direct = definition.contains('!') && definition.contains(':');
        let another = depth < MAX_NAME_NESTING && !definition.contains(['!', '$', '(', '"', '{', '+', '-', '*', '/']);
        if !direct && !another {
            return None;
        }
        let tree = parse_formula(&format!("={}", definition.strip_prefix('=').unwrap_or(&definition)));
        let expression = tree.expression().filter(|_| tree.diagnostics().is_empty())?;
        if !direct {
            // The name of another name, whose own use is not in this formula's text.
            let uses = self.name_uses.take();
            let found = self.span_of_name(expression, lookup, depth + 1);
            self.name_uses = uses;
            if found.is_some() {
                self.lookup_name(name, scope, node.span());
            }
            return found;
        }
        // `North:South!$B$2`, in quotes `'North:East End'!$B$2`, or with a second end `North:South!$B$2:$B$3`.
        if !matches!(
            expression.kind(),
            SyntaxKind::SheetSpan3DReferenceExpr | SyntaxKind::QualifiedReferenceExpr | SyntaxKind::RangeExpr
        ) {
            return None;
        }
        self.lookup_name(name, scope, node.span());
        let sheet = self.last_name_sheet.unwrap_or(self.anchor.sheet());
        let a1 = CellKey::new(sheet, 1, 1).expect("A1 lies on the grid");
        let mut sites = sites(&tree, ReferenceNotation::A1, FormulaAnchor::new(a1), self.catalog);
        match sites.remove(&expression.span())? {
            (Ok(operand), _) if matches!(operand.sheet, SheetTarget::Span { .. }) => Some(operand),
            _ => None,
        }
    }

    /// When argument `index` of a call of `spelling` is a 3-D reference, what it becomes there:
    /// the reference across its sheets for a function that takes one, the error a function gives
    /// one it does not take, or the refusal of a function whose handling of it is not measured.
    /// `None` when the argument is no 3-D reference.
    fn three_d_argument(
        &mut self,
        node: &SyntaxNode,
        target: Target,
        index: usize,
        argc: usize,
        may_spread: bool,
        one_value: bool,
    ) -> Option<Result<ThreeD, CompileError>> {
        let span = node.span();
        let (operand, wrapped) = self.span_operand(node)?;
        let place = target.0.three_d_place(index, argc);
        if place == calc_func::ThreeDPlace::ValueError {
            return Some(Ok(ThreeD::CallIs(WorksheetErrorCode::Value)));
        }
        let handed_on = !one_value && target.0.id() == calc_catalogue::lookup::CHOOSE && index == 1;
        if place == calc_func::ThreeDPlace::ReferenceError && !handed_on {
            return Some(Ok(ThreeD::Arguments(vec![Instruction::Literal(
                Literal::Error(WorksheetErrorCode::Ref),
            )])));
        }
        // IF, CHOOSE, IFERROR and IFNA give the reference itself; IFS and SWITCH, and XLOOKUP for what it does not
        // find, give #VALUE! for it (engine case ms-inorder-tests: `=SUM(IFS(North!B1,North:East!A1,TRUE,0))`).
        if place == calc_func::ThreeDPlace::ArgumentValueError && !target.0.argument_demand().is_lazy() {
            return Some(Ok(ThreeD::Arguments(vec![Instruction::Literal(
                Literal::Error(WorksheetErrorCode::Value),
            )])));
        }
        if place == calc_func::ThreeDPlace::Unknown {
            return Some(Err(unsupported(
                span,
                "a 3-D reference given to a function whose handling of it is not measured",
                L3,
            )));
        }
        let Some((start, count)) = self.push_span(operand, wrapped) else {
            return Some(Err(CompileError::Reference {
                span,
                error: BindError::SheetSpan,
            }));
        };
        // A function that reads every argument alike (SUM's numbers, CONCAT's texts, NPV's values
        // after its rate) reads a 3-D reference there as one argument per sheet, in sheet order;
        // any other is given the reference across its sheets. A branch, a fallback or a selected
        // value goes on to what reads the call's result (`ThreeDPlace::ArgumentValueError`).
        let spreads = may_spread && place == calc_func::ThreeDPlace::Spread;
        Some(Ok(ThreeD::Arguments(if spreads {
            (start..start + count)
                .map(Instruction::Reference)
                .collect()
        } else {
            vec![Instruction::Reference3D {
                first: start,
                count,
            }]
        })))
    }

    /// The 3-D reference that `node` is, or that the defined name `node` stands for, and whether its offsets wrap
    /// around the grid's edge.
    fn span_operand(&mut self, node: &SyntaxNode) -> Option<(ReferenceOperand, bool)> {
        let span = node.span();
        match self.sites.get(&span) {
            Some((Ok(operand), _)) if matches!(operand.sheet, SheetTarget::Span { .. }) => {
                let operand = operand.clone();
                self.sites.remove(&span);
                Some((operand, self.in_name))
            }
            Some(_) => None,
            None => Some((self.named_span(node)?, true)),
        }
    }

    /// Adds the operand of each sheet of the 3-D reference `operand`: the first one's index and how many they are;
    /// `None` when its sheets are gone.
    fn push_span(&mut self, operand: ReferenceOperand, wrapped: bool) -> Option<(usize, usize)> {
        let SheetTarget::Span { first, last } = operand.sheet else {
            return None;
        };
        let sheets = self.catalog.sheet_span(first, last)?;
        let start = self.references.len();
        for sheet in &sheets {
            self.references.push(ReferenceOperand { sheet: SheetTarget::Sheet(*sheet), shape: operand.shape });
            self.wrapped.push(wrapped);
        }
        Some((start, sheets.len()))
    }
}

/// What a 3-D reference given as an argument becomes.
enum ThreeD {
    /// The instructions that push the argument, or the arguments it spreads into.
    Arguments(Vec<Instruction>),
    /// The call's result is this error, whatever its other arguments.
    CallIs(WorksheetErrorCode),
}

/// The key a LET name or LAMBDA parameter is matched by: without a leading `_xlpm.` (any ASCII
/// case), under the simple Unicode case fold Excel matches parameters by (dc-cpr:
/// `=LET(Größe,21,GRÖßE*2)` finds the parameter, `GRÖSSE` does not and is read as a defined
/// name; calc-value's `parameter_names_equal`). A defined name's block is keyed by the full fold,
/// as defined names compare.
/// The name a LET or LAMBDA declaration spells, without its brackets (`[y]`) or file prefix
/// (`_xlop.y`, `_xlpm.x`), and whether it is an optional parameter.
pub(crate) fn declared_spelling(text: &str) -> (&str, bool) {
    match text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        Some(inner) => (inner, true),
        None => match without_prefix(text, calc_catalogue::OPTIONAL_PARAMETER_PREFIX) {
            Some(inner) => (inner, true),
            None => (without_prefix(text, calc_catalogue::PARAMETER_PREFIX).unwrap_or(text), false),
        },
    }
}

/// Whether Excel declares `name` as a LET name or LAMBDA parameter (sweep280 money r17 NM1 to
/// NM3, Excel 16.0.20625, entered with and without brackets): the characters of Excel's name
/// classes ([`calc_func::name_character`]) but no `.` (`a.b`, `a.` and `[a.b]` are refused), at
/// most 249 UTF-16 units, the 255 of a name less the 6 of the file prefix `_xlpm.` (249 `a`s
/// enter, 250 do not) and not TRUE or FALSE in any case. A name that is a cell reference is the
/// reading's to refuse ([`super::reading`]: `A1` and `R1C1` enter, `RC1` and `R1` are references
/// in both notations and are refused).
pub(super) fn declarable(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| calc_func::name_character(first, true))
        && chars.all(|c| c != '.' && calc_func::name_character(c, false))
        && name.encode_utf16().count() <= 249
        && !name.eq_ignore_ascii_case("TRUE")
        && !name.eq_ignore_ascii_case("FALSE")
}

pub(crate) fn parameter_key(text: &str) -> String {
    calc_func::value::fold_parameter_name(without_prefix(text, calc_catalogue::PARAMETER_PREFIX).unwrap_or(text))
}

/// An array constant: rows of number, text, logical and error constants (a number may carry a
/// sign), separated by `,` within a row and `;` between rows, every row as long as the first.
/// An element follows the `{` and every separator: Excel refuses `{}`, `{1,}`, `{1,2,}`, `{1, }`,
/// `{"a",}` and `{1;}` at entry as it refuses `{,1}` and `{1,,2}`, and takes `{1 , 2}` (Excel
/// 16.0.20625, sweep280 dist r15 ARRCONST: 40 formulas). Anything else inside the braces is
/// syntax Excel does not accept.
fn array(node: &SyntaxNode) -> Result<Literal, CompileError> {
    let span = node.span();
    let mut rows: Vec<Vec<Literal>> = vec![Vec::new()];
    let mut awaiting_element = false;
    for child in node.children() {
        match child {
            SyntaxChild::Token(token) => match token.kind() {
                TokenKind::Comma | TokenKind::Semicolon | TokenKind::RBrace if awaiting_element => {
                    return Err(syntax(token.span()));
                }
                TokenKind::LBrace | TokenKind::Comma => awaiting_element = true,
                TokenKind::Semicolon => {
                    rows.push(Vec::new());
                    awaiting_element = true;
                }
                TokenKind::RBrace => {}
                _ => return Err(syntax(token.span())),
            },
            SyntaxChild::Node(element) => {
                let literal = array_element(element)?;
                rows.last_mut().expect("a row").push(literal);
                awaiting_element = false;
            }
        }
    }
    let cols = rows[0].len();
    if rows.iter().any(|row| row.len() != cols) {
        return Err(syntax(span));
    }
    let count = rows.len();
    Ok(Literal::Array {
        rows: count,
        cols,
        cells: rows.into_iter().flatten().collect(),
    })
}

fn array_element(node: &SyntaxNode) -> Result<Literal, CompileError> {
    let span = node.span();
    match node.kind() {
        SyntaxKind::NumberLiteralExpr => number(node),
        SyntaxKind::StringLiteralExpr => text(node),
        SyntaxKind::ErrorLiteralExpr => only_token(node)
            .and_then(Token::error_code)
            .map(Literal::Error)
            .ok_or(syntax(span)),
        SyntaxKind::IdentifierExpr => {
            let text = only_token(node).map(Token::text).unwrap_or_default();
            if text.eq_ignore_ascii_case("TRUE") {
                Ok(Literal::Logical(true))
            } else if text.eq_ignore_ascii_case("FALSE") {
                Ok(Literal::Logical(false))
            } else {
                Err(syntax(span))
            }
        }
        SyntaxKind::PrefixExpr => match node.children() {
            [SyntaxChild::Token(sign), SyntaxChild::Node(operand)]
                if operand.kind() == SyntaxKind::NumberLiteralExpr
                    && matches!(sign.kind(), TokenKind::Minus | TokenKind::Plus) =>
            {
                let Literal::Number(bits) = number(operand)? else {
                    unreachable!("number gives a number literal")
                };
                let value = f64::from_bits(bits);
                let signed = if sign.kind() == TokenKind::Minus && value != 0.0 {
                    -value
                } else {
                    value
                };
                Ok(Literal::Number(signed.to_bits()))
            }
            _ => Err(syntax(span)),
        },
        _ => Err(syntax(span)),
    }
}

fn unsupported(span: TextSpan, construct: &'static str, owner: &'static str) -> CompileError {
    CompileError::NotModelled {
        span,
        gap: Gap::Construct { construct, owner },
    }
}

/// The name of `[0]!Name`: a qualified operand whose qualifier is the workbook index 0, the
/// formula's own workbook, and whose operand is a name.
fn own_workbook_name(node: &SyntaxNode) -> Option<&Token> {
    if node.kind() != SyntaxKind::QualifiedReferenceExpr {
        return None;
    }
    let [SyntaxChild::Token(qualifier), ..] = node.children() else {
        return None;
    };
    if qualifier.text() != "[0]" && qualifier.text() != "[0]!" {
        return None;
    }
    let target = node.child_nodes().next()?;
    match target.children() {
        [SyntaxChild::Token(token)] if target.kind() == SyntaxKind::IdentifierExpr => Some(token),
        _ => None,
    }
}

/// The catalogue entry written as `token` in `notation`.
fn target(notation: Notation, token: &Token) -> Result<Target, CompileError> {
    catalogue()
        .resolve_surface(notation, token.text())
        .map(Target)
        .map_err(|_| unknown(token.span(), token.text().to_owned()))
}

/// Whether `node` is a call whose answer Excel reads as a value that may hold a reference, not as a reference
/// operand ([`calc_catalogue::ResultForm::is_reference_operand`]).
fn gives_a_value(node: &SyntaxNode) -> bool {
    let mut node = node;
    while node.kind() == SyntaxKind::GroupingExpr
        && let Some(inner) = node.child_nodes().next()
    {
        node = inner;
    }
    // What fills from a cell is taken whole in an ordinary formula too: `=SUM(B2#*D2#)`, `=TYPE(B2#)` is 64 (Excel
    // 16.0.20729, engine cases ms-typehash-*).
    if node.kind() == SyntaxKind::PostfixExpr {
        return node.text().ends_with('#');
    }
    node.kind() == SyntaxKind::CallExpr
        && node.tokens().iter().find(|token| !token.kind().is_trivia()).is_some_and(|name| {
            let name = file_function(name.text()).to_ascii_uppercase();
            name == "ANCHORARRAY" || calc_catalogue::named(&name).is_some_and(|d| {
                d.result().may_be_reference_or_callable()
                    && d.result() != calc_catalogue::ResultForm::Unknown
                    && !d.result().is_reference_operand()
            })
        })
}

/// Whether `node` is a call of `name` over another call.
fn over_a_call(node: &SyntaxNode, name: &str) -> bool {
    matches!(node.children(), [SyntaxChild::Token(called), SyntaxChild::Node(list)]
        if node.kind() == SyntaxKind::CallExpr
            && called.text().eq_ignore_ascii_case(name)
            && list.child_nodes().any(|argument| argument.kind() == SyntaxKind::CallExpr))
}

/// The catalogue entry a named call written `name` calls: the entry of its spelling after the
/// prefixes a file stores before a function's name ([`file_unprefixed`]). A refusal keeps the
/// spelling as written.
fn call_target(name: &Token) -> Result<Target, CompileError> {
    let target = catalogue()
        .resolve_surface(Notation::Call, file_function(name.text()))
        .map_err(|_| unknown(name.span(), name.text().to_owned()))?;
    let gap = match target.implementation() {
        calc_func::Implementation::NotHeld { owner } => Some(Gap::Construct {
            construct: "an unheld built-in function",
            owner,
        }),
        calc_func::Implementation::Deferred { class } => Some(Gap::Construct {
            construct: "a deferred built-in function",
            owner: class.owner(),
        }),
        _ => None,
    };
    match gap {
        Some(gap) => Err(CompileError::NotModelled {
            span: name.span(),
            gap,
        }),
        None => Ok(Target(target)),
    }
}

/// Whether a file's call written `spelling`, of the catalogue entry `target`, names a function a
/// file stores with a prefix without that prefix: Excel's load reads such a name as an unknown
/// one. A spelling with `_xlfn.` names the function whatever prefix a file stores it with
/// ([`file_unprefixed`]). An entry whose file prefix is not known is read by its plain name.
pub(super) fn unknown_on_load(spelling: &str, target: Target) -> bool {
    calc_catalogue::missing_file_prefix(spelling, target.0.id())
}

/// The invariant catalogue spelling for the way a file writes the call.
pub(super) fn file_function(spelling: &str) -> &str {
    calc_catalogue::invariant_call_spelling(spelling)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BindingCall {
    Let,
    Lambda,
}

/// Calls which introduce local bindings rather than dispatching through the catalogue.
pub(crate) fn binding_call(spelling: &str) -> Option<BindingCall> {
    match catalogue()
        .resolve_surface(Notation::Call, spelling)
        .ok()?
        .kind()
    {
        calc_func::EntryKind::Binding(calc_func::BindingForm::Let) => Some(BindingCall::Let),
        calc_func::EntryKind::Binding(calc_func::BindingForm::Lambda) => Some(BindingCall::Lambda),
        _ => None,
    }
}

/// `spelling` without a leading `_xlfn.`, and without a `_xlws.` right after that, each matched
/// in any ASCII case; any other spelling unchanged. Excel reads a function it knows after
/// `_xlfn.` or `_xlfn._xlws.`, in any case, as that function, also one it stores without a prefix
/// (`_xlfn.SUM`), and reads `_xlws.` alone as an unknown name (#NAME?); in a file it loads, so are
/// `_xlfn._xlfn.` and `_xlws._xlfn.`. A formula a user enters may spell a function a file stores
/// with a prefix without it (`MAXIFS`); a file that does is read by [`unknown_on_load`].
pub(crate) fn file_unprefixed(spelling: &str) -> &str {
    calc_catalogue::file_unprefixed(spelling)
}

/// The rest of `text` when its first bytes are the ASCII `prefix` in any ASCII case. Bytes equal
/// to ASCII bytes are ASCII themselves, so the rest starts on a character boundary.
pub(crate) fn without_prefix<'t>(text: &'t str, prefix: &str) -> Option<&'t str> {
    calc_catalogue::strip_ascii_prefix(text, prefix)
}

/// Appends the check of the formula's final `+` or `-`, written `operator`, after the call that
/// computed it and retained its two operands. When the result is a non-zero number, each operand
/// is copied and negated by a call of the catalogue's prefix `-`, which reads it as a number by
/// the same worksheet coercion as the operation, and [`Instruction::NearZeroCheck`] compares the
/// result with the larger negation. The negations are marked synthetic: the formula did not write
/// them, and an observer of the evaluation's calls must not count them as its own.
fn final_sum_check(operator: &Token, out: &mut Vec<Instruction>) -> Result<(), CompileError> {
    let negate = catalogue()
        .resolve_surface(Notation::Prefix, "-")
        .map(Target)
        .map_err(|_| unknown(operator.span(), "-".to_owned()))?;
    let negation = Instruction::Call {
        target: negate,
        argc: 1,
        retain: false,
        synthetic: true,
        admission: Admission::Lift,
    };
    // Stack: left, right, result. Two below the top is the left operand; after its negation is
    // pushed, two below the top is the right operand.
    let check = [
        Instruction::Copy(2),
        negation.clone(),
        Instruction::Copy(2),
        negation,
        Instruction::NearZeroCheck,
    ];
    out.push(Instruction::NearZeroGuard { skip: check.len() });
    out.extend(check);
    Ok(())
}

/// The token of a node that holds exactly one.
pub(crate) fn only_token(node: &SyntaxNode) -> Option<&Token> {
    match node.children() {
        [SyntaxChild::Token(token)] => Some(token),
        _ => None,
    }
}

/// Significant digits Excel keeps of a number it reads.
pub(super) const SIGNIFICANT_DIGITS: usize = 15;

/// A number literal's value, read as Excel reads number text ([`calc_func::number_literal`]).
fn number(node: &SyntaxNode) -> Result<Literal, CompileError> {
    let value = only_token(node)
        .and_then(|token| calc_func::number_literal(token.text()))
        .ok_or(CompileError::NotModelled {
            span: node.span(),
            gap: Gap::NumberLiteral,
        })?;
    Ok(Literal::Number(value.to_bits()))
}

/// A string literal's text: inside its quotes, each doubled quote one quote.
fn text(node: &SyntaxNode) -> Result<Literal, CompileError> {
    let span = node.span();
    let quoted = only_token(node).map(Token::text).ok_or(syntax(span))?;
    let inner = quoted
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or(syntax(span))?;
    let units = inner.replace("\"\"", "\"").encode_utf16().collect();
    Ok(Literal::Text(ExcelText::from_utf16_code_units(units)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_formula;
    use calc_func::value::{CellKey, IdAllocator, SheetId};

    struct Sheets(SheetId);

    impl ReferenceCatalog for Sheets {
        fn defined_name(
            &self,
            _: &str,
            _: crate::reference::NameScope,
        ) -> crate::reference::NameDefinition {
            crate::reference::NameDefinition::NotModelled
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

        fn sheet_named(&self, name: &str) -> Option<SheetId> {
            name.eq_ignore_ascii_case("Sheet2").then_some(self.0)
        }
    }

    fn compiled(formula: &str) -> Result<Arc<CompiledPlan>, CompileError> {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let one = ids.issue().unwrap();
        let two = ids.issue().unwrap();
        let anchor = FormulaAnchor::new(CellKey::new(one, 5, 3).unwrap());
        compile(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &Sheets(two),
            &mut PlanCache::new(),
        )
    }

    /// Which formulas single cells that hold numbers are enough for ([`CompiledPlan::over_numbers`]).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_over_numbers_are_known() {
        for formula in [
            "=A1", "=A1*2", "=A1-B1-C1", "=MAX(0,A1+B2-C3)", "=IF(A1>500,A1-500,0)", "=IF(A1,IF(B1<2,1,2),C1)", "=A1>B1",
            "=ROUND(A1*1.15,2)", "=-A1%", "=A1*NORM.S.DIST(D1,TRUE)-EXP(-B1*C1)", "=A1^2",
        ] {
            assert!(compiled(formula).unwrap().over_numbers(), "{formula}");
        }
        for formula in [
            "=5", "=A1&B1", "=SUM(A1:A3)", "=IF(A1>1,\"x\",2)", "=IF(A1>1,2)", "=IF(A1>1,B1>2,1)", "=(A1>B1)+1", "=TRUE",
            "=ROUND(A1,TRUE)", "=RAND()", "=A1+NOW()", "=LET(x,A1,x+1)", "=COUNT(A1)", "=IFERROR(A1/B1,0)",
        ] {
            assert!(!compiled(formula).unwrap().over_numbers(), "{formula}");
        }
    }

    /// Which formulas single cells that hold plain values are enough for ([`CompiledPlan::over_plain`]).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_over_plain_values_are_known() {
        for formula in [
            "=A1&B1", "=TRIM(LEFT(A1,FIND(\",\",A1)-1))", "=$H$1&\"/\"&UPPER(C1)&\" \"&PROPER(B1)", "=IF(A1>1,\"x\",B1)",
            "=IF(ISNUMBER(SEARCH(\"a\",D1)),VALUE(RIGHT(E1,3)),0)", "=TEXT(A1,\"0.00\")", "=IFERROR(A1/B1,\"\")", "=YEAR(A1)",
            "=(A1>B1)*1",
        ] {
            assert!(compiled(formula).unwrap().over_plain(), "{formula}");
        }
        for formula in [
            "=\"x\"", "=SUM(A1:A3)", "=SUM(A1)", "=ROW(A1)", "=IFERROR(A1,0)", "=RAND()", "=TODAY()", "=LET(x,A1,x)", "=INDIRECT(A1)",
            "=IMABS(A1)", "=OFFSET(A1,1,1)", "=WEEKNUM(A1)",
        ] {
            assert!(!compiled(formula).unwrap().over_plain(), "{formula}");
        }
    }

    /// Excel 16.0.20625 (sweep280 dist r15, ARRCONST and ARRCONST2, 70 formulas through the
    /// shared service) refuses at entry an array constant with no element after its `{` or after a
    /// separator, a trailing `,` or `;` included, and takes spaces around an element.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_array_constant_holds_an_element_after_every_separator() {
        let refused = [
            "=COLUMNS({1,})",
            "=COLUMNS({,1})",
            "=COLUMNS({1,,2})",
            "=ROWS({1;})",
            "=ROWS({;1})",
            "=ROWS({1;;2})",
            "=COLUMNS({})",
            "=COLUMNS({,})",
            "=ROWS({;})",
            "=ROWS({1,2;})",
            "=ROWS({1,2;3,})",
            "=ROWS({1,2;,3})",
            "=COLUMNS({1,2,})",
            "=COLUMNS({1, })",
            "=COLUMNS({ ,1})",
            "=COLUMNS({ })",
            "=ROWS({1;2,3})",
            "=COLUMNS({TRUE,})",
            "=COLUMNS({\"a\",})",
            "=COLUMNS({#N/A,})",
            "=MEDIAN({\"ignored\",})",
            "=MEDIAN({,\"x\"})",
            "=SUM({1,})",
            "=SUM({2;})",
            "=COUNTA({1,,})",
            "=COLUMNS({1%})",
            "=COLUMNS({--1})",
            "=COLUMNS({(1)})",
            "=ROWS({1,2;3,4;})",
            "=COLUMNS({1,2;3,4,})",
            "=ROWS({\"x\";})",
            "=ROWS({1;2;})",
            "=ROWS({TRUE;FALSE,})",
            "=COLUMNS({-1,})",
            "=COLUMNS({#DIV/0!,})",
            "=SUM({1}+{2,})",
            "=SUM(IF(TRUE,{1,}))",
            "=INDEX({1,2,},1)",
            "=COUNT({1,2,3,})",
            "=ROWS({1;2;3;})",
            "=SUM({1,2},{3,})",
            "=COLUMNS({ 1 , 2 , })",
            "=COLUMNS({\"\",})",
            "=MAX({3,9;})",
            "=MIN({;3,9})",
            "=SUM({4,,5})",
            "=LEN({\"\",})",
            "=ROWS({5;6; })",
            "=COLUMNS({ ,})",
        ];
        for formula in refused {
            assert!(
                matches!(
                    compiled(formula),
                    Err(CompileError::Rejected { rule: Rejection::Grammar(GrammarRule::Syntax), .. })
                ),
                "Excel refuses {formula} at entry"
            );
        }
        let taken = [
            "=COLUMNS({1 , 2})",
            "=COLUMNS({ 1,2 })",
            "=COLUMNS({1})",
            "=COLUMNS({-1,+2})",
            "=COLUMNS({1.})",
            "=COLUMNS({.5,1E3})",
            "=COLUMNS({\"a\"\"b\",1})",
            "=COUNTA({\"\"})",
            "=COUNTA({\"\",\"\"})",
            "=SUM({1,2},)",
            "=SUM(,{1,2})",
            "=SUM({1,2;3,4})",
            "=ROWS({ 1 ; 2 })",
            "=AVERAGE({4,5})",
            "=COLUMNS({1;2})",
            "=SUM({7, 8})",
            "=COUNTA({\"a\",\"\"})",
            "=COLUMNS({1,2,3})",
            "=ROWS({1;2;3})",
            "=COLUMNS({1,\"\",TRUE})",
            "=SUM({ 5 })",
        ];
        for formula in taken {
            assert!(compiled(formula).is_ok(), "Excel takes {formula}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plan_cache_does_not_own_unused_plans_even_when_cloned() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let anchor = FormulaAnchor::new(CellKey::new(sheet, 1, 1).unwrap());
        let mut cache = PlanCache::new();
        let plan = compile(
            &parse_formula("=1+2"),
            ReferenceNotation::A1,
            anchor,
            &Sheets(sheet),
            &mut cache,
        )
        .unwrap();
        let same = compile(
            &parse_formula("=1+2"),
            ReferenceNotation::A1,
            anchor,
            &Sheets(sheet),
            &mut cache,
        )
        .unwrap();
        assert!(Arc::ptr_eq(&plan, &same));
        let weak = Arc::downgrade(&plan);
        let copied_cache = cache.clone();
        drop(plan);
        assert!(weak.upgrade().is_some(), "a live caller retains its plan");
        drop(same);
        assert!(
            weak.upgrade().is_none(),
            "neither interner owns the bytecode"
        );
        drop(copied_cache);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plan_cache_collects_expired_metadata_while_preserving_live_identity() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let anchor = FormulaAnchor::new(CellKey::new(sheet, 1, 1).unwrap());
        let mut cache = PlanCache::new();
        let held = compile(
            &parse_formula("=1+2"),
            ReferenceNotation::A1,
            anchor,
            &Sheets(sheet),
            &mut cache,
        )
        .unwrap();
        for n in 0..1024 {
            let _ = compile(
                &parse_formula(&format!("={n}+3")),
                ReferenceNotation::A1,
                anchor,
                &Sheets(sheet),
                &mut cache,
            )
            .unwrap();
        }
        assert_eq!(cache.stats().live, 1);
        assert!(cache.stats().entries <= 5, "{:?}", cache.stats());
        cache.evict_expired();
        assert_eq!(cache.stats().entries, 1);
        let same = compile(
            &parse_formula("=1+2"),
            ReferenceNotation::A1,
            anchor,
            &Sheets(sheet),
            &mut cache,
        )
        .unwrap();
        assert!(Arc::ptr_eq(&held, &same));
        drop(same);
        drop(held);
        assert_eq!(cache.evict_expired(), 1);
        assert_eq!(cache.stats().entries, 0);
    }

    fn refusal(formula: &str) -> CompileError {
        match compiled(formula) {
            Ok(plan) => panic!("{formula} compiled: {plan:?}"),
            Err(error) => error,
        }
    }

    fn owner(formula: &str) -> &'static str {
        match refusal(formula) {
            CompileError::NotModelled {
                gap: Gap::Construct { owner, .. },
                ..
            } => owner,
            other => panic!("{formula}: {other:?}"),
        }
    }

    /// A defined name the catalogue cannot supply is refused with the work package that owns
    /// such names; the constructs L1 lowers compile.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unsupported_constructs_name_their_owner() {
        assert_eq!(owner("=TaxRate*2"), "dc-b1l");
        assert_eq!(owner("=Sheet2!TaxRate"), "dc-b1l");
        for compiles in [
            "=(A1):B2",
            "=SUM(A1 B2)",
            "=SUM((A1,B2))",
            "=@A1:A3",
            "=A1#",
            "=SUM({1,2})",
            "=(A1)(2)",
            "=LET(x,1,x)",
            "=LAMBDA(x,x)(1)",
        ] {
            assert!(compiled(compiles).is_ok(), "{compiles}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn refusals_are_typed() {
        assert_eq!(
            refusal("=1+").rejection(),
            Some(Rejection::Grammar(GrammarRule::Syntax))
        );
        // A sheet the workbook does not hold is #REF!, as Excel reads it (dc-s2nf4); a span with
        // one is still refused.
        assert!(compiled("=Nope!A1").is_ok());
        assert!(matches!(
            refusal("='S 1:S 2'!A1"),
            CompileError::Reference {
                error: BindError::UnknownSheet { .. },
                ..
            }
        ));
        assert!(matches!(
            refusal("=$XFE$1"),
            CompileError::Reference {
                error: BindError::OutsideGrid,
                ..
            }
        ));
        assert_eq!(
            refusal("=NOSUCH(1)"),
            unknown(TextSpan::new(1, 6), "NOSUCH".to_owned())
        );
        let function = |spelling: &str, rule| {
            Some(Rejection::Function {
                function: catalogue()
                    .resolve_surface(Notation::Call, spelling)
                    .unwrap()
                    .id(),
                rule,
            })
        };
        assert_eq!(
            refusal("=IF(1)").rejection(),
            function("IF", calc_func::EntryRule::TooFewArguments)
        );
        assert_eq!(
            refusal("=SUM()").rejection(),
            function("SUM", calc_func::EntryRule::TooFewArguments)
        );
        assert_eq!(
            refusal("=COUNTBLANK(2)").rejection(),
            function(
                "COUNTBLANK",
                calc_func::EntryRule::ReferenceRequired { index: 0 }
            )
        );
        for literal in [
            "=1E400",
            "=1E-310",
            "=1E-400",
            "=1E308",
            "=0E-309",
            "=0.0E-308",
        ] {
            assert_eq!(
                refusal(literal).rejection(),
                Some(Rejection::Grammar(GrammarRule::NumberLiteral)),
                "{literal}"
            );
        }
    }

    /// A literal below the normal range that Excel accepts is 0 (read through COM on Excel
    /// 16.0.20527: `=1E-308`, `=1E-309`, `=0.1E-307` and `=2.2250738585072014E-308` are stored as
    /// `=0`; the jnt rows `=1E-308+1E-308`, `=+1E-309` and `=2E-308-1E-308` read 0), while the
    /// normal range's lower end (`=2.3E-308`) is kept and a literal Excel does not accept
    /// (`=1E-310`) stays refused.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_literal_below_the_normal_range_is_zero() {
        for literal in [
            "=1E-308",
            "=1E-309",
            "=0.1E-307",
            "=2.2250738585072014E-308",
            "=1E-308+1E-308",
            "=-1E-309",
            "=2E-308-1E-308",
        ] {
            assert!(compiled(literal).is_ok(), "{literal}");
        }
        assert!(compiled("=2.3E-308").is_ok());
        assert!(compiled("=1E-310").is_err());
        assert_eq!(compiled("=1E-308").unwrap(), compiled("=0").unwrap());
    }

    /// A leading `_xlfn.`, and a `_xlws.` right after it, come off a spelling in any ASCII case;
    /// no other text does, and a spelling cut inside a character is left whole.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn file_prefixes() {
        for (spelling, name) in [
            ("_xlfn.MAXIFS", "MAXIFS"),
            ("_XlFn.MAXIFS", "MAXIFS"),
            ("_xlfn._xlws.FILTER", "FILTER"),
            ("_xLfN._xLwS.FILTER", "FILTER"),
            ("_xlfn.STDEV.P", "STDEV.P"),
            ("_xlfn.", ""),
            ("_xlfn._xlws.", ""),
            ("_xlfn._xlfn.MAXIFS", "_xlfn.MAXIFS"),
            ("_xlfn._xlws._xlws.FILTER", "_xlws.FILTER"),
            ("_xlws.FILTER", "_xlws.FILTER"),
            ("_xlws._xlfn.MAXIFS", "_xlws._xlfn.MAXIFS"),
            ("MAXIFS", "MAXIFS"),
            ("_xlfnMAXIFS", "_xlfnMAXIFS"),
            ("_xlf", "_xlf"),
            ("_xlf\u{20AC}.SUM", "_xlf\u{20AC}.SUM"),
            ("_xlfn._xl\u{20AC}.SUM", "_xl\u{20AC}.SUM"),
        ] {
            assert_eq!(file_unprefixed(spelling), name, "{spelling}");
        }
        assert_eq!(
            refusal("=_xlfn.NOSUCH(1)"),
            unknown(TextSpan::new(1, 12), "_xlfn.NOSUCH".to_owned())
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn field_access_file_alias_uses_the_shared_id() {
        assert_eq!(file_function("_fV"), "FIELDVALUE");
        let target = catalogue()
            .resolve_surface(Notation::Call, file_function("_FV"))
            .unwrap();
        assert_eq!(target.id(), calc_catalogue::FIELD_ACCESS_ID);
    }

    /// Read as a file stores it, a call that writes without `_xlfn.` a function a file stores with
    /// it becomes the `#NAME?` literal, whatever its arguments and in any case of its name; with
    /// `_xlfn.`, and for a function a file writes bare, the plan is the one [`compile`] gives.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn loaded_unprefixed_calls() {
        let loaded = |formula: &str| {
            let mut ids: IdAllocator<SheetId> = IdAllocator::new();
            let one = ids.issue().unwrap();
            let two = ids.issue().unwrap();
            compile_loaded(
                &parse_formula(formula),
                ReferenceNotation::A1,
                FormulaAnchor::new(CellKey::new(one, 5, 3).unwrap()),
                &Sheets(two),
                &mut PlanCache::new(),
            )
        };
        let name = [Instruction::Literal(Literal::Error(
            WorksheetErrorCode::Name,
        ))];
        for formula in [
            "=MAXIFS(A1:A3,B1:B3,\"x\")",
            "=maxifs(A1:A3,B1:B3,\"x\")",
            "=IFNA(1,2)",
            "=XMATCH(1,A1:A3)",
            "=MAXIFS(A1)",
            "=MAXIFS({1,2},A1:A2,1)",
        ] {
            let plan = loaded(formula).unwrap_or_else(|e| panic!("{formula}: {e:?}"));
            assert_eq!(&plan.blocks[0][..], &name, "{formula}");
            assert!(plan.references.is_empty(), "{formula}");
            assert_eq!(plan.blocks.len(), 1, "{formula}");
        }
        for (file, entered) in [
            (
                "=_xlfn.MAXIFS(A1:A3,B1:B3,\"x\")",
                "=MAXIFS(A1:A3,B1:B3,\"x\")",
            ),
            ("=_xlfn._xlws.IFNA(1,2)", "=IFNA(1,2)"),
            ("=SUM(A1:A3)+1", "=SUM(A1:A3)+1"),
            ("=_xlfn.SUM(A1:A3)", "=SUM(A1:A3)"),
        ] {
            assert_eq!(loaded(file).unwrap(), compiled(entered).unwrap(), "{file}");
        }
        assert_eq!(
            compiled("=MAXIFS(A1:A3,B1:B3,\"x\")").unwrap().blocks[0].len(),
            // Two references, the criterion with the intersection a legacy formula takes of a
            // range there (dc-b1l, ww13 criteria rows), and the call.
            5
        );
        assert_eq!(
            loaded("=_xlfn.MAXIFS(A1)"),
            Err(CompileError::Rejected {
                span: TextSpan::new(1, 16),
                rule: Rejection::Function {
                    function: catalogue()
                        .resolve_surface(Notation::Call, "MAXIFS")
                        .unwrap()
                        .id(),
                    rule: calc_func::EntryRule::TooFewArguments,
                },
            })
        );
        assert_eq!(
            loaded("=NOSUCH(1)"),
            Err(unknown(TextSpan::new(1, 6), "NOSUCH".to_owned()))
        );
    }

    /// Number literals of at most 15 significant digits read as their nearest binary64; leading
    /// and trailing zeros are not significant.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn number_literals() {
        let pushed = |formula: &str| match compiled(formula).unwrap().blocks[0][..] {
            [Instruction::Literal(Literal::Number(bits))] => f64::from_bits(bits),
            ref other => panic!("{formula}: {other:?}"),
        };
        assert_eq!(pushed("=0.1"), 0.1);
        assert_eq!(pushed("=.5"), 0.5);
        assert_eq!(pushed("=5."), 5.0);
        assert_eq!(pushed("=1E3"), 1000.0);
        assert_eq!(pushed("=123456789012345"), 123_456_789_012_345.0);
        assert_eq!(pushed("=1234567890123450000"), 1.23456789012345e18);
        assert_eq!(pushed("=0.000000000000000000001"), 1e-21);
        assert_eq!(pushed("=0e5").to_bits(), 0.0f64.to_bits());
        // 9.99999999999999E+307 is the largest readable formula literal; =1E308 is refused at
        // entry by Excel 16.0.20625.20142 (0x800A03EC, dc-g6j42).
        assert_eq!(pushed("=9.99999999999999E307").to_bits(), 0x7fe1_ccf3_85eb_c89b);
        assert_eq!(pushed("=9.999999999999999E307").to_bits(), 0x7fe1_ccf3_85eb_c89b);
        assert_eq!(
            refusal("=1E308").rejection(),
            Some(Rejection::Grammar(GrammarRule::NumberLiteral))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn string_and_logical_literals() {
        let plan = compiled("=\"a\"\"b\"&TRUE&false").unwrap();
        let literals: Vec<&Instruction> = plan.blocks[0]
            .iter()
            .filter(|instruction| matches!(instruction, Instruction::Literal(_)))
            .collect();
        assert_eq!(
            literals,
            [
                &Instruction::Literal(Literal::Text(ExcelText::from_interop_assignment("a\"b"))),
                &Instruction::Literal(Literal::Logical(true)),
                &Instruction::Literal(Literal::Logical(false)),
            ]
        );
    }

    /// The formula's root operation is checked, and nothing below it: not through parentheses, a
    /// prefix sign, IF's branches, LET's result or IFERROR's and IFNA's arguments.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn final_sums_are_marked() {
        let marked = |formula: &str| -> usize {
            compiled(formula)
                .unwrap()
                .blocks
                .iter()
                .flat_map(|block| block.iter())
                .filter(|instruction| matches!(instruction, Instruction::NearZeroCheck))
                .count()
        };
        assert_eq!(marked("=0.5-0.4-0.1"), 1);
        assert_eq!(marked("=(0.5-0.4-0.1)"), 0);
        assert_eq!(marked("=+(1+2)"), 0);
        assert_eq!(marked("=+(1+2)-1"), 1);
        assert_eq!(marked("=IF(1+1,2-1,3+4)"), 0);
        assert_eq!(marked("=LET(a,1,2-a)"), 0);
        assert_eq!(marked("=IFERROR(0.5-0.4-0.1,1)"), 0);
        assert_eq!(marked("=IFNA(#N/A,2-1)"), 0);
        assert_eq!(marked("=IFERROR(IF(TRUE,2-1),1)"), 0);
        assert_eq!(marked("=IF(TRUE,IFERROR(1,2-1))"), 0);
        assert_eq!(marked("=1*(0.5-0.4-0.1)"), 0);
        assert_eq!(marked("=-(1+2)"), 0);
        assert_eq!(marked("=2*-(1+2)"), 0);
        assert_eq!(marked("=SUM(1+2)"), 0);
        assert_eq!(marked("=(1+2)%"), 0);
        assert_eq!(marked("=1+2=3"), 0);
    }

    /// The check's negations are calls of the catalogue's prefix `-` in the plan, after the final
    /// operation's retaining call, and are the only synthetic calls; no other call retains its
    /// arguments, and a negation the formula writes is not synthetic.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn final_sum_check_instructions() {
        let resolved = |notation, spelling| {
            Target(
                catalogue()
                    .resolve_surface(notation, spelling)
                    .expect("a catalogue entry"),
            )
        };
        let call = |target, argc, retain| Instruction::Call {
            target,
            argc,
            retain,
            synthetic: false,
            admission: Admission::IntersectAll,
        };
        let synthetic = |target| Instruction::Call {
            target,
            argc: 1,
            retain: false,
            synthetic: true,
            admission: Admission::Lift,
        };
        let minus = resolved(Notation::Infix, "-");
        let negate = resolved(Notation::Prefix, "-");
        let number = |n: f64| Instruction::Literal(Literal::Number(n.to_bits()));
        assert_eq!(
            compiled("=0.5-0.4-0.1").unwrap().blocks[..],
            [vec![
                number(0.5),
                number(0.4),
                call(minus, 2, false),
                number(0.1),
                call(minus, 2, true),
                Instruction::NearZeroGuard { skip: 5 },
                Instruction::Copy(2),
                synthetic(negate),
                Instruction::Copy(2),
                synthetic(negate),
                Instruction::NearZeroCheck,
            ]
            .into_boxed_slice()]
        );
        assert_eq!(
            compiled("=-0.5+1").unwrap().blocks[..],
            [vec![
                number(0.5),
                call(negate, 1, false),
                number(1.0),
                call(resolved(Notation::Infix, "+"), 2, true),
                Instruction::NearZeroGuard { skip: 5 },
                Instruction::Copy(2),
                synthetic(negate),
                Instruction::Copy(2),
                synthetic(negate),
                Instruction::NearZeroCheck,
            ]
            .into_boxed_slice()]
        );
        assert_eq!(
            compiled("=1*(0.5-0.4)").unwrap().blocks[..],
            [vec![
                number(1.0),
                number(0.5),
                number(0.4),
                call(minus, 2, false),
                call(resolved(Notation::Infix, "*"), 2, false),
            ]
            .into_boxed_slice()]
        );
    }
}
