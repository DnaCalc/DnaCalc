//! The host callable table: names bind once to checked slots; execution retains leases.
use calc_func::value::{CalcValue, WorksheetErrorCode};
use calc_func::{UserFunction, UserFunctionContext};
use calc_macro_security::MacroSecurity;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// Per-host registrations, matched by the shared workbook-name comparison. Built-ins and local formula names keep their
/// existing precedence. Hosts replace this registry atomically when loading a new module.
pub use calc_func::UserCallableIdentity as CallableHandle;

/// The provider of the macro language's functions, which only the formulas of defined names may call.
pub(crate) const MACRO_FUNCTIONS: &str = "dna:macro-functions";

/// Binding-only projection; no session or thread-bound executable owners.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallableBindings {
    entries: BTreeMap<(Option<String>, String), CallableHandle>,
    non_functions: BTreeSet<String>,
    provisional: Vec<CallableHandle>,
    cached_readers: Vec<CallableHandle>,
    early: Vec<CallableHandle>,
    parallel: BTreeMap<CallableHandle, usize>,
    concurrent_async: Vec<CallableHandle>,
    unread_references: BTreeMap<CallableHandle, Vec<bool>>,
    register_ids: BTreeMap<CallableHandle, u64>,
    workbook_project: bool,
    open_workbooks: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
/// Evidence for a binding or a miss in the callable namespace.
pub struct CallableBindingProof {
    /// Provider qualifier used for the lookup, if present.
    pub provider: Option<String>,
    /// Function name used for the lookup.
    pub name: String,
    /// Callable identity that the lookup resolved at binding time.
    pub bound: Option<CallableHandle>,
    /// A procedure with this name exists but cannot be called as a worksheet function.
    pub non_function: bool,
}
impl CallableBindings {
    /// Whether nothing is registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The number that the bare name of the binding gives ([`calc_func::UserFunction::register_id`]).
    pub(crate) fn register_id(&self, handle: CallableHandle) -> Option<u64> {
        self.register_ids.get(&handle).copied()
    }

    /// Reports whether the binding can execute before independent work has completed.
    pub fn permits_early_execution(&self, handle: CallableHandle) -> bool {
        self.early.contains(&handle)
    }
    /// Returns the maximum admitted parallel calls for the binding.
    pub fn max_parallel_calls(&self, handle: CallableHandle) -> usize {
        self.parallel.get(&handle).copied().unwrap_or(1)
    }
    /// Reports whether other cells may calculate while a call of the binding waits
    /// ([`calc_func::UserFunction::allows_concurrent_async`]).
    pub fn allows_concurrent_async(&self, handle: CallableHandle) -> bool {
        self.concurrent_async.contains(&handle)
    }
    /// Reports whether the callable uses cached worksheet observations.
    pub fn uses_cached_reads(&self, handle: CallableHandle) -> bool {
        self.cached_readers.contains(&handle)
    }
    /// Reports whether the binding can participate in a provisional evaluation.
    pub fn permits_provisional(&self, handle: CallableHandle) -> bool {
        self.provisional.contains(&handle)
    }
    /// Whether a reference written alone as argument `position` reaches the callable unread
    /// ([`calc_func::UserFunction::unread_reference_parameters`]).
    pub fn receives_unread_reference(&self, handle: CallableHandle, position: usize) -> bool {
        self.unread_references
            .get(&handle)
            .and_then(|parameters| parameters.get(position))
            .copied()
            .unwrap_or(false)
    }
    /// Whether any binding receives a reference argument unread.
    pub fn any_unread_references(&self) -> bool {
        !self.unread_references.is_empty()
    }
    /// Whether the bindings hold the workbook's own VBA project ([`CallableTable::with_workbook_project`]).
    pub fn holds_workbook_project(&self) -> bool {
        self.workbook_project
    }
    /// Whether the bindings hold every open workbook's project ([`CallableTable::with_open_workbooks`]).
    pub fn holds_open_workbooks(&self) -> bool {
        self.open_workbooks
    }
    /// Checks that the same lookup still resolves to the recorded identity or miss.
    pub fn validates(&self, proof: &CallableBindingProof) -> bool {
        self.bind(proof.provider.as_deref(), &proof.name) == proof.bound
            && (proof.bound.is_some()
                || proof.non_function
                    == (proof.provider.is_none() && self.is_non_function(&proof.name)))
    }

    /// Resolves a function name in the selected provider’s namespace.
    pub fn bind(&self, provider: Option<&str>, name: &str) -> Option<CallableHandle> {
        self.entries
            .get(&CallableTable::key(provider, name))
            .copied()
    }
    /// Tests for a name under the selected provider.
    pub fn contains_for(&self, provider: Option<&str>, name: &str) -> bool {
        self.bind(provider, name).is_some()
    }
    /// Tests for an unqualified workbook callable.
    pub fn contains(&self, name: &str) -> bool {
        self.contains_for(None, name)
    }

    /// Reports whether an unqualified name belongs to a known non-function.
    pub(crate) fn is_non_function(&self, name: &str) -> bool {
        self.non_functions.contains(&calc_func::value::fold_workbook_name(name))
    }
}

/// One parameter of a registered function, as its provider documented it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallableParameter {
    /// Parameter name as supplied by the provider.
    pub name: String,
    /// What the argument is for; empty when the provider gave no text.
    pub description: String,
    /// A call may leave it out.
    #[serde(default)]
    pub optional: bool,
    /// It is the last one and stands for any number of arguments.
    #[serde(default)]
    pub repeats: bool,
}

impl CallableParameter {
    /// A parameter by the name a provider wrote. Add-ins write `[name]` for one that may be left out.
    pub fn named(text: &str, description: impl Into<String>) -> Self {
        let text = text.trim();
        let bare = text.strip_prefix('[').and_then(|text| text.strip_suffix(']')).map(str::trim).filter(|text| !text.is_empty());
        Self { name: bare.unwrap_or(text).to_owned(), description: description.into(), optional: bare.is_some(), repeats: false }
    }

    /// As a signature shows it: `[name]` when a call may leave it out.
    pub fn label(&self) -> String {
        if self.optional { format!("[{}]", self.name) } else { self.name.clone() }
    }

    /// The parameters of a list that writes a repeating one as `x1, ...`, as Excel-DNA registers a `params` array: the one
    /// before the dots repeats, and nothing follows them.
    pub fn with_dots(mut parameters: Vec<Self>) -> Vec<Self> {
        if let Some(dots) = parameters.iter().position(|parameter| matches!(parameter.name.as_str(), "..." | "\u{2026}")) {
            parameters.truncate(dots);
            if let Some(last) = parameters.last_mut() {
                last.repeats = true;
            }
        }
        parameters
    }
}

/// What a person sees of a registered function: the descriptor a provider (an .xll add-in's
/// `xlfRegister` call, a VBA module) gives its callable, so completion, signature help and function
/// help can show it beside the catalogue's own functions. Nothing here affects a call.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallableDescriptor {
    /// The name as the provider spelled it.
    pub name: String,
    /// Where it comes from, for people: `xll Name.xll`, `VBA module Module1`.
    pub origin: String,
    /// Provider-supplied category for function help.
    pub category: String,
    /// Description supplied for function help.
    pub description: String,
    /// Where more help is, as the provider gave it: a web address, or `file.chm!topic`. Empty when it gave none.
    #[serde(default)]
    pub help_topic: String,
    /// Parameters in signature order.
    pub parameters: Vec<CallableParameter>,
    /// Whether the provider advertises the callable as volatile.
    pub volatile: bool,
    /// Whether the provider advertises the callable as thread-safe.
    pub thread_safe: bool,
    /// Whether the provider advertises asynchronous completion.
    pub asynchronous: bool,
    /// Whether the provider hides it: formulas can call it, but no list of functions shows it.
    #[serde(default)]
    pub hidden: bool,
}

impl CallableDescriptor {
    /// `Name(first, [second], ...)`: the signature line signature help and the popup show.
    pub fn signature(&self) -> String {
        let (before, current, after) = self.signature_pieces(usize::MAX);
        before + &current + &after
    }

    /// The parameter an argument belongs to. The arguments after one that repeats are all its own.
    pub fn parameter_at(&self, argument: usize) -> Option<&CallableParameter> {
        self.parameters.get(argument).or_else(|| self.parameters.last().filter(|parameter| parameter.repeats))
    }

    /// The signature split around the parameter at `active`: the text before it, the parameter and
    /// the rest. An `active` past the last parameter marks none, unless the last parameter repeats.
    pub fn signature_pieces(&self, active: usize) -> (String, String, String) {
        let count = self.parameters.len();
        let repeats = self.parameters.last().is_some_and(|parameter| parameter.repeats);
        let active = if repeats && active != usize::MAX { active.min(count - 1) } else { active };
        let mut before = format!("{}(", self.name);
        let (mut current, mut after) = (String::new(), String::new());
        for (index, parameter) in self.parameters.iter().enumerate() {
            let piece = if index <= active { &mut before } else { &mut after };
            if index > 0 {
                piece.push_str(", ");
            }
            if index == active {
                current = parameter.label();
            } else {
                piece.push_str(&parameter.label());
            }
        }
        if repeats {
            (if active < count { &mut after } else { &mut before }).push_str(", ...");
        }
        after.push(')');
        (before, current, after)
    }

    /// Takes what `docs` says over what the provider said. An empty text in `docs` leaves the provider's.
    pub fn document(&mut self, docs: &CallableDocs) {
        for (held, given) in [(&mut self.description, &docs.description), (&mut self.help_topic, &docs.help_topic)] {
            if !given.trim().is_empty() {
                *held = given.clone();
            }
        }
        for (index, given) in docs.parameters.iter().enumerate() {
            let Some(held) = self.parameters.get_mut(index) else {
                // Text for an argument that the function doesn't have, and that has no name, says nothing.
                if !given.name.is_empty() {
                    self.parameters.push(given.clone());
                }
                continue;
            };
            if !given.name.is_empty() {
                held.name.clone_from(&given.name);
            }
            if !given.description.trim().is_empty() {
                held.description.clone_from(&given.description);
            }
            held.optional |= given.optional;
            held.repeats |= given.repeats;
        }
    }
}

/// What a file or a worksheet beside the code says of a function: the descriptions that ExcelDna.IntelliSense reads
/// from an `.intellisense.xml` file or an `_IntelliSense_` sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallableDocs {
    /// The function it describes, matched in any case.
    pub name: String,
    pub description: String,
    pub help_topic: String,
    pub parameters: Vec<CallableParameter>,
}

#[derive(Clone, Debug)]
/// Per-host registry of executable worksheet callables and their descriptors.
pub struct CallableTable {
    identity: u64,
    entries: BTreeMap<(Option<String>, String), Registration>,
    slots: Vec<Option<Rc<dyn UserFunction>>>,
    generations: Vec<u64>,
    lineage: Rc<std::cell::RefCell<Vec<u64>>>,
    descriptors: BTreeMap<(Option<String>, String), CallableDescriptor>,
    non_functions: BTreeSet<String>,
    workbook_project: bool,
    open_workbooks: bool,
}
impl Default for CallableTable {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let identity = NEXT
            .fetch_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |n| n.checked_add(1),
            )
            .expect("callable identity exhausted");
        Self {
            identity,
            entries: BTreeMap::new(),
            slots: Vec::new(),
            generations: Vec::new(),
            lineage: Rc::default(),
            descriptors: BTreeMap::new(),
            non_functions: BTreeSet::new(),
            workbook_project: false,
            open_workbooks: false,
        }
    }
}

/// Whether a reevaluation policy leaves pool parallelism and early execution as registered.
/// Status 64 (`XllUncalcedUnwind`) only ends the attempt that met a pending producer, and a
/// function that never gets 64 runs as before: Excel ran `$` reads concurrently (F.3, F.5) and
/// gave 64 on worker threads (P03). Provisional arguments observe values that a later entry
/// replaces, so those callables stay serial and late.
fn keeps_measured_concurrency(policy: Option<calc_func::UserReevaluationReason>) -> bool {
    !matches!(
        policy,
        Some(calc_func::UserReevaluationReason::ProvisionalArguments)
    )
}

/// What Excel writes before the name of an XLL's function in a workbook file: a sheet's
/// `=MyFunc(A1)` is stored as `_xll.MyFunc(A1)` (docs/architecture/XLL_COM_HOSTING.md).
pub(crate) const XLL_CALL_PREFIX: &str = "_xll.";

/// Runtime supplying a user-defined worksheet function, independent of its lookup name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CallableProvider {
    /// A native XLL registration.
    Xll,
    /// A VBA module or add-in running under its host's VBA policy.
    Vba,
    /// A custom function running in a bounded JavaScript host.
    JavaScript,
    /// A native COM Automation add-in.
    Automation,
}

#[derive(Clone, Debug)]
struct Registration {
    /// Retain the inventory spelling separately from its shared comparison key.
    name: String,
    /// The name as its provider wrote it, which formulas show.
    spelling: String,
    /// The provider as it was registered ([`CallableTable::key`] compares it as a path).
    provider: Option<String>,
    handle: CallableHandle,
    parallel: usize,
    kind: Option<CallableProvider>,
}

impl CallableTable {
    /// Creates an empty registry with its own callable identity.
    pub fn new() -> Self {
        Self::default()
    }

    /// Captures thread-independent binding and scheduling facts for compilation.
    pub fn bindings(&self) -> CallableBindings {
        CallableBindings {
            early: self
                .entries
                .values()
                .filter_map(|entry| {
                    let function = self.resolve(entry.handle)?;
                    (function.permits_early_execution()
                        && !function.cached_reads()
                        && function.state_lane().is_none()
                        && keeps_measured_concurrency(function.reevaluation_policy())
                        && !function.permits_reentry())
                    .then_some(entry.handle)
                })
                .collect(),
            parallel: self
                .entries
                .values()
                .filter(|entry| entry.parallel > 1)
                .map(|entry| (entry.handle, entry.parallel))
                .collect(),
            concurrent_async: self
                .entries
                .values()
                .filter_map(|entry| {
                    let function = self.resolve(entry.handle)?;
                    (function.allows_concurrent_async()
                        && !function.cached_reads()
                        && !function.permits_reentry())
                    .then_some(entry.handle)
                })
                .collect(),
            cached_readers: self
                .entries
                .values()
                .filter_map(|entry| {
                    self.resolve(entry.handle)?
                        .cached_reads()
                        .then_some(entry.handle)
                })
                .collect(),
            entries: self
                .entries
                .values()
                .filter(|r| r.kind == Some(CallableProvider::Xll))
                .map(|r| {
                    let stored = format!("{XLL_CALL_PREFIX}{}", r.name);
                    (Self::key(r.provider.as_deref(), &stored), r.handle)
                })
                .chain(self.entries.iter().map(|(key, r)| (key.clone(), r.handle)))
                .collect(),
            non_functions: self.non_functions.clone(),
            workbook_project: self.workbook_project,
            open_workbooks: self.open_workbooks,
            register_ids: self
                .entries
                .values()
                .filter_map(|entry| Some((entry.handle, self.resolve(entry.handle)?.register_id()?)))
                .collect(),
            unread_references: self
                .entries
                .values()
                .filter_map(|entry| {
                    let parameters = self.resolve(entry.handle)?.unread_reference_parameters();
                    parameters
                        .contains(&true)
                        .then(|| (entry.handle, parameters.to_vec()))
                })
                .collect(),
            // A cached reader (an XLL `#` registration) may also be entered before a producer it
            // names directly: Excel's `Range.Calculate` entered `QU#` once, first, and it read the
            // producer's previous value without status 64 (P03 `BU#`, x17 MyUcReadMacro).
            provisional: self
                .entries
                .values()
                .filter_map(|entry| {
                    let function = self.resolve(entry.handle)?;
                    (function.reevaluation_policy().is_some() || function.cached_reads())
                        .then_some(entry.handle)
                })
                .collect(),
        }
    }
    /// Resolves a registration name to its generation-checked callable identity.
    /// An XLL's function also answers to the name a workbook file stores its calls under,
    /// `_xll.NAME` ([`XLL_CALL_PREFIX`]).
    pub fn bind(&self, provider: Option<&str>, name: &str) -> Option<CallableHandle> {
        let stored = || {
            let name = calc_catalogue::strip_ascii_prefix(name, XLL_CALL_PREFIX)?;
            self.entries
                .get(&Self::key(provider, name))
                .filter(|r| r.kind == Some(CallableProvider::Xll))
        };
        self.entries
            .get(&Self::key(provider, name))
            .or_else(stored)
            .map(|r| r.handle)
    }
    /// The name an XLL registered its function `name` under; `None` when no loaded XLL has it, and for the
    /// `_xll.NAME` that the host registers beside it.
    pub fn xll_function(&self, name: &str) -> Option<&str> {
        if calc_catalogue::strip_ascii_prefix(name, XLL_CALL_PREFIX).is_some() {
            return None;
        }
        let registration = self.entries.get(&Self::key(None, name))?;
        (registration.kind == Some(CallableProvider::Xll)).then_some(registration.spelling.as_str())
    }
    /// The names of all functions of the loaded XLLs, as [`xll_function`](Self::xll_function) gives them.
    pub fn xll_functions(&self) -> impl Iterator<Item = &str> {
        self.entries.values().map(|own| own.spelling.as_str()).filter(|name| self.xll_function(name).is_some())
    }
    /// The runtime that provides a registered function and where its provider said it comes from
    /// (`xll Name.xll`), for people. `None` when no provider registered the name.
    pub fn provided_by(
        &self,
        provider: Option<&str>,
        name: &str,
    ) -> Option<(Option<CallableProvider>, Option<&str>)> {
        self.bind(provider, name)?;
        let name = calc_catalogue::strip_ascii_prefix(name, XLL_CALL_PREFIX).unwrap_or(name);
        let key = Self::key(provider, name);
        let registration = self.entries.get(&key)?;
        let origin = self.descriptors.get(&key).map(|told| told.origin.as_str());
        Some((registration.kind, origin.or(registration.provider.as_deref())))
    }
    /// Borrows the executable adapter if the handle identifies a live slot in this table.
    pub fn resolve(&self, handle: CallableHandle) -> Option<&Rc<dyn UserFunction>> {
        (handle.table == self.identity
            && self.generations.get(handle.slot as usize) == Some(&handle.generation))
        .then(|| self.slots.get(handle.slot as usize)?.as_ref())
        .flatten()
    }
    /// Publish replacement adapters at a boundary. Retained activations own their previous leases;
    /// a retained binding cannot call either old code or an incompatible new signature.
    pub fn replace(&mut self, replacement: Self) {
        let mut entries = BTreeMap::new();
        for (key, registration) in replacement.entries {
            let function = replacement.slots[registration.handle.slot as usize]
                .clone()
                .expect("live replacement");
            let slot = self
                .entries
                .get(&key)
                .map(|r| r.handle.slot as usize)
                .unwrap_or_else(|| {
                    self.slots.push(None);
                    self.generations.push(0);
                    self.slots.len() - 1
                });
            self.generations[slot] = self.next_generation(slot);
            self.slots[slot] = Some(function);
            entries.insert(
                key,
                Registration {
                    name: registration.name,
                    spelling: registration.spelling,
                    provider: registration.provider,
                    parallel: registration.parallel,
                    kind: registration.kind,
                    handle: CallableHandle {
                        table: self.identity,
                        slot: slot as u32,
                        generation: self.generations[slot],
                    },
                },
            );
        }
        for (key, old) in &self.entries {
            if !entries.contains_key(key) {
                self.slots[old.handle.slot as usize] = None;
            }
        }
        self.entries = entries;
        self.descriptors = replacement.descriptors;
        self.non_functions = replacement.non_functions;
        self.workbook_project = replacement.workbook_project;
        self.open_workbooks = replacement.open_workbooks;
    }

    /// The table marked as holding the workbook's own VBA project, every procedure of it
    /// registered (a refused one as a refusal, a Sub as a non-function): a name it does not hold
    /// is no function of the workbook, and Excel gives its call #NAME? (local.xlsm reopened with
    /// its VBA: `=NotThere(2)`, `=_xludf.NotThere(2)`, `=_Leading(2)`, `=Foo.Bar(2)` #NAME?).
    pub fn with_workbook_project(mut self) -> Self {
        self.workbook_project = true;
        self
    }

    /// The table marked as that of a workbook whose VBA project provides no function, because it holds none or
    /// its macros are disabled: a call of a name the table does not hold is #NAME?. Excel recalculating
    /// local.xlsm opened with `AutomationSecurity=3` gives its UDF calls #NAME?, and shows the saved values
    /// until then (VBA_UDF_NAMES_IN_FILES.md section 3).
    pub fn with_macros_disabled(self) -> Self {
        // The same answer as beside a project that runs and holds no such name.
        self.with_workbook_project()
    }

    /// Whether the table holds the workbook's own VBA project ([`Self::with_workbook_project`]), or knows that
    /// the project provides nothing ([`Self::with_macros_disabled`]).
    pub fn holds_workbook_project(&self) -> bool {
        self.workbook_project
    }

    /// The table marked as holding the project of every workbook open beside this one, each
    /// under the path it was opened from ([`Self::add_provided_by`]): a workbook-qualified call
    /// whose link names a file it holds no function of names no open provider, and Excel gives
    /// it #NAME? (VBA_UDF_NAMES_IN_FILES.md section 2: with neither provider open every
    /// qualified call of consumer.xlsx is #NAME? after `CalculateFullRebuild`; with only
    /// provider.xlsm open, the add-in's calls are).
    pub fn with_open_workbooks(mut self) -> Self {
        self.open_workbooks = true;
        self
    }

    /// Whether the table holds every open workbook's project ([`Self::with_open_workbooks`]).
    pub fn holds_open_workbooks(&self) -> bool {
        self.open_workbooks
    }

    /// Records an unqualified procedure name without registering an executable worksheet function.
    pub fn declare_non_function(&mut self, name: &str) {
        self.non_functions.insert(calc_func::value::fold_workbook_name(name));
    }

    pub(crate) fn is_non_function(&self, name: &str) -> bool {
        self.non_functions.contains(&calc_func::value::fold_workbook_name(name))
    }

    fn next_generation(&self, slot: usize) -> u64 {
        let mut lineage = self.lineage.borrow_mut();
        if lineage.len() <= slot {
            lineage.resize(slot + 1, 0);
        }
        lineage[slot] = lineage[slot]
            .checked_add(1)
            .expect("callable generation exhausted");
        lineage[slot]
    }

    /// Reject duplicates; callers can build a replacement registry before publishing it.
    pub fn register(&mut self, name: &str, function: Rc<dyn UserFunction>) -> Result<(), String> {
        self.register_for(None, name, function)
    }

    /// Register a procedure at its exact provider target, as retained by the source link.
    /// `None` is this workbook. Module qualification stays in `name`; provider paths are
    /// never reduced to a file name or searched for on disk.
    pub fn register_for(
        &mut self,
        provider: Option<&str>,
        name: &str,
        function: Rc<dyn UserFunction>,
    ) -> Result<(), String> {
        self.register_at(provider, name, function, None)
    }

    /// Register a worksheet function together with its runtime and optional formula help.
    pub fn register_provider(
        &mut self,
        kind: CallableProvider,
        provider: Option<&str>,
        name: &str,
        function: Rc<dyn UserFunction>,
        descriptor: Option<CallableDescriptor>,
    ) -> Result<(), String> {
        self.register_at(provider, name, function, Some(kind))?;
        if let Some(descriptor) = descriptor {
            self.descriptors
                .insert(Self::key(provider, name), descriptor);
        }
        Ok(())
    }

    fn register_at(
        &mut self,
        provider: Option<&str>,
        name: &str,
        function: Rc<dyn UserFunction>,
        kind: Option<CallableProvider>,
    ) -> Result<(), String> {
        let key = Self::key(provider, name);
        if key.1.is_empty() || provider == Some("") || self.entries.contains_key(&key) {
            return Err(format!("duplicate or empty user function: {name}"));
        }
        let handle = CallableHandle {
            table: self.identity,
            slot: u32::try_from(self.slots.len()).map_err(|_| "callable slots exhausted")?,
            generation: self.next_generation(self.slots.len()),
        };
        let parallel = if function.state_lane().is_none()
            && !function.cached_reads()
            && keeps_measured_concurrency(function.reevaluation_policy())
            && !function.permits_reentry()
        {
            function.max_parallel_calls().max(1)
        } else {
            1
        };
        self.slots.push(Some(function));
        self.generations.push(handle.generation);
        self.entries.insert(
            key,
            Registration {
                name: name.to_ascii_uppercase(),
                spelling: name.to_owned(),
                provider: provider.map(str::to_owned),
                handle,
                parallel,
                kind,
            },
        );
        Ok(())
    }

    /// Adds what [`Self::add_from`] adds, but keeps this table's own function where both register a name.
    pub fn add_unclaimed_from(&mut self, other: &CallableTable) {
        for (key, registration) in &other.entries {
            if self.entries.contains_key(key) {
                continue;
            }
            let function = other.resolve(registration.handle).expect("live registration").clone();
            let added = self.register_at(registration.provider.as_deref(), &registration.name, function, registration.kind);
            if let (Ok(()), Some(descriptor)) = (added, other.descriptors.get(key)) {
                self.descriptors.insert(key.clone(), descriptor.clone());
            }
        }
        self.non_functions.extend(other.non_functions.iter().cloned());
        self.workbook_project |= other.workbook_project;
        self.open_workbooks |= other.open_workbooks;
    }

    /// Withdraws what is registered under exactly `provider`: a plan compiled before no longer finds it.
    fn withdraw_kind(&mut self, provider: &str) {
        let slots = &mut self.slots;
        let descriptors = &mut self.descriptors;
        self.entries.retain(|key, held| {
            let keep = held.provider.as_deref() != Some(provider);
            if !keep {
                slots[held.handle.slot as usize] = None;
                descriptors.remove(key);
            }
            keep
        });
    }

    /// Adds the callable registrations and procedure names of `other`.
    /// A name both tables register is refused ([`Self::register_for`]), and the table remains as it was.
    pub fn add_from(&mut self, other: &CallableTable) -> Result<(), String> {
        for (key, registration) in &other.entries {
            if self.entries.contains_key(key) {
                let name = &registration.name;
                return Err(format!("duplicate or empty user function: {name}"));
            }
        }
        for registration in other.entries.values() {
            let function = other
                .resolve(registration.handle)
                .expect("live registration")
                .clone();
            self.register_at(
                registration.provider.as_deref(),
                &registration.spelling,
                function,
                registration.kind,
            )?;
        }
        self.descriptors.extend(other.descriptors.clone());
        self.non_functions.extend(other.non_functions.iter().cloned());
        self.workbook_project |= other.workbook_project;
        self.open_workbooks |= other.open_workbooks;
        Ok(())
    }

    /// [`Self::add_from`] for the functions of the workbook's own project: one of a name that is here already takes its
    /// place in this workbook. A cell that calls a name finds the workbook's function before an add-in's,
    /// as Excel 16.0.20729 does.
    pub fn put_over(&mut self, own: &CallableTable) -> Result<(), String> {
        for key in own.entries.keys() {
            if let Some(old) = self.entries.remove(key) {
                self.slots[old.handle.slot as usize] = None;
                self.descriptors.remove(key);
            }
        }
        self.add_from(own)
    }

    /// Adds the workbook's own registrations of `other` (no provider) under `provider`, the path
    /// a host opened the providing file from: a workbook-qualified call whose link names that file
    /// (`[2]!AddFunc(2)` with a link to `file:///C:\...\probe.xlam`) binds them. Excel ran such a
    /// call with probe.xlam open at the link's location and left it #NAME? with a file of the same
    /// name open elsewhere (VBA_UDF_NAMES_IN_FILES.md section 2). A name already registered under
    /// the provider is refused, and the table remains as it was.
    pub fn add_provided_by(&mut self, provider: &str, other: &CallableTable) -> Result<(), String> {
        let own = || {
            other
                .entries
                .values()
                .filter(|registration| registration.provider.is_none())
        };
        for registration in own() {
            if self
                .entries
                .contains_key(&Self::key(Some(provider), &registration.name))
            {
                let name = &registration.name;
                return Err(format!("duplicate or empty user function: {name}"));
            }
        }
        for registration in own() {
            let function = other
                .resolve(registration.handle)
                .expect("live registration")
                .clone();
            self.register_at(
                Some(provider),
                &registration.spelling,
                function,
                registration.kind,
            )?;
        }
        Ok(())
    }

    /// Withdraws every registration published under `provider` and publishes the own
    /// registrations of `other` there (`None` only withdraws). Registrations under any other
    /// provider, and the workbook's own, keep their handles: a binding that names none of
    /// `provider`'s functions stays valid, so an open workbook arriving or leaving reaches only
    /// the calls that name it.
    pub fn set_provided_by(
        &mut self,
        provider: &str,
        other: Option<&CallableTable>,
    ) -> Result<(), String> {
        let key = Self::provider_key(provider);
        let held: Vec<_> = self
            .entries
            .keys()
            .filter(|(p, _)| p.as_deref() == Some(key.as_str()))
            .cloned()
            .collect();
        for entry in held {
            if let Some(old) = self.entries.remove(&entry) {
                self.slots[old.handle.slot as usize] = None;
            }
            self.descriptors.remove(&entry);
        }
        match other {
            Some(other) => self.add_provided_by(provider, other),
            None => Ok(()),
        }
    }

    /// Whether a registered function can ask about the workbook that calls it. One that allows trials asks for nothing
    /// but its arguments.
    pub fn asks_workbook(&self) -> bool {
        self.slots.iter().flatten().any(|function| !function.uses_only_arguments())
    }

    /// Whether no function is registered at all.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether the macro language's functions are registered.
    pub fn holds_macro_functions(&self) -> bool {
        self.provides(MACRO_FUNCTIONS)
    }

    /// Whether any registration is published under `provider` (compared as a path).
    pub fn provides(&self, provider: &str) -> bool {
        let key = Self::provider_key(provider);
        self.entries
            .keys()
            .any(|(p, _)| p.as_deref() == Some(key.as_str()))
    }

    /// The table's callable identity, kept by its clones: two tables with one identity were
    /// built as one.
    pub fn identity(&self) -> u64 {
        self.identity
    }

    /// The refusal [`Self::add_from`] would give for `other`, found without copying anything.
    pub fn conflicts_with(&self, other: &CallableTable) -> Result<(), String> {
        match other.entries.keys().find(|key| self.entries.contains_key(*key)) {
            Some(key) => Err(format!("duplicate or empty user function: {}", other.entries[key].name)),
            None => Ok(()),
        }
    }

    /// The runtime tag of a live, classified callable.
    pub fn provider_kind(&self, handle: CallableHandle) -> Option<CallableProvider> {
        self.entries
            .values()
            .find(|registration| registration.handle == handle)
            .and_then(|registration| registration.kind)
    }

    /// Restrict a provider table before publication. Add host services such as RTD separately.
    /// Guarded admits only providers whose hosts enforce the restricted execution policy.
    pub fn admitted(mut self, level: MacroSecurity) -> Self {
        if level == MacroSecurity::Unguarded {
            return self;
        }
        if level == MacroSecurity::Off {
            self.non_functions.clear();
        }
        self.entries.retain(|key, registration| {
            let allowed = level == MacroSecurity::Guarded
                && matches!(
                    registration.kind,
                    Some(CallableProvider::Vba | CallableProvider::JavaScript)
                );
            if !allowed {
                self.slots[registration.handle.slot as usize] = None;
                self.descriptors.remove(key);
            }
            allowed
        });
        self
    }

    /// [`Self::register_for`] with the descriptor people see (completion, signature help, help).
    pub fn register_described(
        &mut self,
        provider: Option<&str>,
        name: &str,
        function: Rc<dyn UserFunction>,
        descriptor: CallableDescriptor,
    ) -> Result<(), String> {
        self.register_for(provider, name, function)?;
        self.descriptors
            .insert(Self::key(provider, name), descriptor);
        Ok(())
    }

    /// Gives a registered callable its descriptor (replacing one it had). `false` when nothing is
    /// registered there.
    pub fn describe(
        &mut self,
        provider: Option<&str>,
        name: &str,
        descriptor: CallableDescriptor,
    ) -> bool {
        let key = Self::key(provider, name);
        if !self.entries.contains_key(&key) {
            return false;
        }
        self.descriptors.insert(key, descriptor);
        true
    }

    /// Adds descriptions that stand beside the code to the workbook's own registrations of those names. Descriptions of
    /// other names are left alone.
    pub fn document(&mut self, docs: &[CallableDocs]) {
        for docs in docs {
            let key = Self::key(None, &docs.name);
            let Some(registration) = self.entries.get(&key) else { continue };
            let descriptor = self.descriptors.entry(key).or_insert_with(|| CallableDescriptor {
                name: registration.name.clone(),
                ..CallableDescriptor::default()
            });
            descriptor.document(docs);
        }
    }

    /// Rewrites where each described function says it comes from, such as with the add-in's file.
    pub fn map_origins(&mut self, origin: impl Fn(&str) -> String) {
        for descriptor in self.descriptors.values_mut() {
            descriptor.origin = origin(&descriptor.origin);
        }
    }

    /// The descriptor of a registered callable, when its provider gave one.
    pub fn descriptor(&self, provider: Option<&str>, name: &str) -> Option<&CallableDescriptor> {
        self.descriptors.get(&Self::key(provider, name))
    }

    /// Every descriptor of the workbook's own registrations (no external provider), in name order.
    pub fn descriptors(&self) -> impl Iterator<Item = &CallableDescriptor> {
        self.descriptors
            .iter()
            .filter(|((provider, _), _)| provider.is_none())
            .map(|(_, descriptor)| descriptor)
    }

    /// Tests for an unqualified workbook registration.
    pub fn contains(&self, name: &str) -> bool {
        self.contains_for(None, name)
    }

    /// Tests for a registration under the selected provider.
    pub fn contains_for(&self, provider: Option<&str>, name: &str) -> bool {
        self.entries.contains_key(&Self::key(provider, name))
    }

    /// Register the built-in `RTD`, which reads through the evaluation's RTD connector.
    pub fn register_rtd(&mut self) {
        let provider = crate::rtd::RTD_PROVIDER;
        self.withdraw_kind(provider);
        let spelling = calc_catalogue::declaration(calc_catalogue::unheld::RTD_ID)
            .expect("RTD declaration")
            .spelling();
        self.register_for(Some(provider), spelling, Rc::new(crate::rtd::RtdFunction))
            .expect("a provider cleared above");
    }

    /// Register a function of the macro language (`GET.CELL`), which only the formulas of defined names find.
    pub fn register_macro_function(&mut self, name: &str, function: Rc<dyn UserFunction>) -> Result<(), String> {
        self.register_for(Some(MACRO_FUNCTIONS), name, function)
    }

    /// Bind the fetching functions to `route`, replacing any earlier route's.
    pub fn register_fetch_route(&mut self, route: &Rc<dyn calc_func::FetchRoute>) {
        let provider = calc_func::FETCH_PROVIDER;
        self.withdraw_kind(provider);
        for name in calc_func::FETCH_FUNCTIONS {
            let function = calc_func::FetchFunction::new(name, route.clone())
                .expect("a fetching function's spelling");
            self.register_for(Some(provider), name, Rc::new(function))
                .expect("a provider cleared above");
        }
    }

    /// Bind IMPORTCSV and IMPORTTEXT to `route`, replacing any earlier route's.
    pub fn register_import_route(&mut self, route: &Rc<dyn calc_func::ImportRoute>) {
        let provider = calc_func::IMPORT_PROVIDER;
        self.withdraw_kind(provider);
        for name in calc_func::IMPORT_FUNCTIONS {
            let function = calc_func::ImportFunction::new(name, route.clone())
                .expect("an import function's spelling");
            self.register_for(Some(provider), name, Rc::new(function))
                .expect("a provider cleared above");
        }
    }

    fn key(provider: Option<&str>, name: &str) -> (Option<String>, String) {
        (
            provider.map(Self::provider_key),
            calc_func::value::fold_workbook_name(name),
        )
    }

    /// A provider compared as the file it names, with either slash, in Excel's workbook-name case
    /// folding: `file:///C:/x` names `C:/x`, `file:///home/x` names `/home/x` and
    /// `file://host/share/x` names `//host/share/x`.
    fn provider_key(provider: &str) -> String {
        let path = match calc_catalogue::strip_ascii_prefix(provider, "file://") {
            Some(rest) => {
                let rest = rest.replace('\\', "/");
                match rest.strip_prefix('/') {
                    Some(local) if local.as_bytes().get(1) == Some(&b':') => local.to_owned(),
                    Some(_) => rest,
                    None => format!("//{rest}"),
                }
            }
            None => provider.replace('\\', "/"),
        };
        calc_func::value::fold_workbook_name(&path)
    }

    /// Names registered in this workbook, including explicit module qualifications.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter_map(|((provider, _), entry)| provider.is_none().then_some(entry.name.as_str()))
    }

    /// All registrations, retaining external provider identity for host inventories.
    pub fn registrations(&self) -> impl Iterator<Item = (Option<&str>, &str)> {
        self.entries
            .values()
            .map(|entry| (entry.provider.as_deref(), entry.name.as_str()))
    }

    /// Invoke with live reference/caller services. A missing function remains #NAME?.
    pub fn call_with_context(
        &self,
        name: &str,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        self.call_for_with_context(None, name, arguments, context)
    }

    /// Invoke through the same adapter route, retaining the provider selected at binding.
    pub fn call_for_with_context(
        &self,
        provider: Option<&str>,
        name: &str,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let value = match self.entries.get(&Self::key(provider, name)) {
            Some(entry) => self
                .resolve(entry.handle)
                .expect("live registration")
                .call_with_context(arguments, context)?,
            None => CalcValue::error(WorksheetErrorCode::Name),
        };
        if value.is_missing() {
            Err("a user function returned a missing argument".into())
        } else {
            Ok(value)
        }
    }

    /// Missing registrations yield #NAME?, including a plan retained after module removal.
    pub fn call(&self, name: &str, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        match self.entries.get(&Self::key(None, name)) {
            Some(entry) => {
                let value = self
                    .resolve(entry.handle)
                    .expect("live registration")
                    .call(arguments)?;
                if value.is_missing() {
                    Err("a user function returned a missing argument".to_owned())
                } else {
                    Ok(value)
                }
            }
            None => Ok(CalcValue::error(WorksheetErrorCode::Name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Permission {
        early: bool,
        cached: bool,
        lane: bool,
    }
    impl UserFunction for Permission {
        fn permits_early_execution(&self) -> bool {
            self.early
        }
        fn max_parallel_calls(&self) -> usize {
            8
        }
        fn cached_reads(&self) -> bool {
            self.cached
        }
        fn state_lane(&self) -> Option<u64> {
            self.lane.then_some(1)
        }
        fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
            Ok(CalcValue::number(42.0))
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn provider_kinds_survive_composition_and_follow_execution_policy() {
        use CallableProvider::{Automation, JavaScript, Vba, Xll};
        use MacroSecurity::{Guarded, Off, Unguarded};

        let mut table = CallableTable::new();
        for (kind, name) in [
            (Xll, "NativeFn"),
            (Vba, "Module1.VbaFn"),
            (JavaScript, "ADDIN.ScriptFn"),
            (Automation, "Addin.Component.ComFn"),
        ] {
            let mut provider = CallableTable::new();
            provider
                .register_provider(
                    kind,
                    None,
                    name,
                    Rc::new(Permission {
                        early: false,
                        cached: false,
                        lane: false,
                    }),
                    Some(CallableDescriptor {
                        name: name.to_owned(),
                        origin: format!("{kind:?} test provider"),
                        parameters: vec![CallableParameter {
                            name: "argument".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                )
                .unwrap();
            table.add_from(&provider).unwrap();
            let handle = table.bind(None, &name.to_ascii_lowercase()).unwrap();
            assert_eq!(table.provider_kind(handle), Some(kind));
            let descriptor = table.descriptor(None, name).unwrap();
            assert_eq!(descriptor.signature(), format!("{name}(argument)"));
            assert_eq!(descriptor.origin, format!("{kind:?} test provider"));
        }

        let native = table.bind(None, "NativeFn").unwrap();
        // A file stores a call of an XLL's function, and of no other, with `_xll.`; the inventory
        // keeps the one name.
        for (stored, bound) in [
            ("_xll.NativeFn", Some(native)),
            ("_XLL.nativefn", Some(native)),
            ("_xll.Module1.VbaFn", None),
            ("_xll.Addin.ScriptFn", None),
            ("_xll.Missing", None),
        ] {
            assert_eq!(table.bind(None, stored), bound, "{stored}");
            assert_eq!(table.bindings().bind(None, stored), bound, "{stored}");
        }
        assert_eq!(table.names().count(), 4);
        assert_eq!(table.clone().admitted(Unguarded).descriptors().count(), 4);
        let guarded = table.clone().admitted(Guarded);
        assert_eq!(guarded.descriptors().count(), 2);
        assert!(guarded.bindings().contains("module1.vbafn"));
        assert!(guarded.bindings().contains("addin.scriptfn"));
        assert!(guarded.resolve(native).is_none());
        assert!(!guarded.contains("addin.component.comfn"));
        let script = table.bind(None, "addin.scriptfn").unwrap();
        table.replace(guarded);
        assert!(table.resolve(script).is_none());
        let script = table.bind(None, "addin.scriptfn").unwrap();
        assert_eq!(table.provider_kind(script), Some(JavaScript));
        let off = table.admitted(Off);
        assert_eq!(off.descriptors().count(), 0);
        assert!(!off.contains("addin.scriptfn"));
        assert!(off.resolve(script).is_none());
    }

    /// A workbook-qualified call names its provider by the link's saved target
    /// (`file:///C:\...\probe.xlam`), a host by the path it opened the file from: the two are one
    /// provider when they name the same file, whatever the slashes, the `file:///` scheme or the
    /// letter case. A file of the same name elsewhere is another provider: Excel left `[2]!AddFunc`
    /// #NAME? with probe.xlam loaded from a moved folder (VBA_UDF_NAMES_IN_FILES.md section 2).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn provider_targets_compare_as_paths_and_keep_their_spelling() {
        let function = || {
            Rc::new(Permission {
                early: false,
                cached: false,
                lane: false,
            })
        };
        let loaded = r"C:\Work\Books\probe.xlam";
        let saved = r"file:///C:\Work\Books\probe.xlam";
        let mut addin = CallableTable::new();
        addin.register("AddFunc", function()).unwrap();
        let mut table = CallableTable::new();
        table.add_from(&addin).unwrap();
        table.add_provided_by(loaded, &addin).unwrap();
        for provider in [
            saved,
            loaded,
            "file:///c:/work/books/PROBE.XLAM",
            "C:/Work/Books/probe.xlam",
        ] {
            assert!(table.bind(Some(provider), "addfunc").is_some(), "{provider}");
            assert!(table.bindings().bind(Some(provider), "AddFunc").is_some());
        }
        assert!(table.bind(None, "AddFunc").is_some());
        for elsewhere in [
            r"file:///C:\Work\Books\moved\probe.xlam",
            "probe.xlam",
            r"C:\Work\probe.xlam",
        ] {
            assert!(table.bind(Some(elsewhere), "AddFunc").is_none(), "{elsewhere}");
        }
        for (loaded, saved) in [
            ("/home/books/probe.xlam", "file:///home/books/probe.xlam"),
            (r"\\server\share\probe.xlam", "file://server/share/probe.xlam"),
        ] {
            let mut table = CallableTable::new();
            table.add_provided_by(loaded, &addin).unwrap();
            assert!(table.bind(Some(saved), "AddFunc").is_some(), "{saved}");
            assert!(table.bind(Some("file:///books/probe.xlam"), "AddFunc").is_none());
        }
        let mut providers: Vec<_> = table.registrations().map(|(provider, _)| provider).collect();
        providers.sort();
        assert_eq!(providers, [None, Some(loaded)]);
        // The same file under another spelling is the same provider.
        assert!(table.add_provided_by(saved, &addin).is_err());
    }

    /// An open workbook arriving or leaving (dc-snz.9) replaces only what is published under its
    /// path: every other registration keeps its handle, so a formula that names none of its
    /// functions keeps its binding and is not calculated again for it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_provider_published_again_leaves_the_other_bindings_valid() {
        let function = || {
            Rc::new(Permission {
                early: false,
                cached: false,
                lane: false,
            })
        };
        let provider = r"C:\Work\Books\provider.xlsm";
        let linked = r"file:///C:\Work\Books\provider.xlsm";
        let mut project = CallableTable::new().with_workbook_project();
        project.register("OtherFunc", function()).unwrap();
        let mut table = CallableTable::new();
        table.register("Own", function()).unwrap();
        table
            .add_provided_by(r"C:\Work\Books\probe.xlam", &{
                let mut addin = CallableTable::new();
                addin.register("AddFunc", function()).unwrap();
                addin
            })
            .unwrap();
        let before = table.bindings();
        let own = before.bind(None, "Own").unwrap();
        let addin = before.bind(Some(r"C:\Work\Books\probe.xlam"), "AddFunc").unwrap();
        let missing = CallableBindingProof {
            provider: Some(linked.to_owned()),
            name: "OTHERFUNC".into(),
            bound: None,
            non_function: false,
        };
        assert!(before.validates(&missing));
        assert!(!table.provides(linked));

        table.set_provided_by(provider, Some(&project)).unwrap();
        assert!(table.provides(linked));
        let opened = table.bindings();
        assert_eq!(opened.bind(None, "Own"), Some(own));
        assert_eq!(opened.bind(Some(r"C:\Work\Books\probe.xlam"), "AddFunc"), Some(addin));
        // The call that named the provider while it was closed binds now.
        assert!(!opened.validates(&missing));
        let other = opened.bind(Some(linked), "OtherFunc").unwrap();
        assert!(table.resolve(other).is_some());
        // Only the workbook's own registrations are published: not the provider's own provider.
        assert!(opened.bind(None, "OtherFunc").is_none());

        table.set_provided_by(linked, None).unwrap();
        let closed = table.bindings();
        assert!(!table.provides(provider));
        assert!(closed.bind(Some(provider), "OtherFunc").is_none());
        assert!(table.resolve(other).is_none());
        assert_eq!(closed.bind(None, "Own"), Some(own));
        assert_eq!(closed.bind(Some(r"C:\Work\Books\probe.xlam"), "AddFunc"), Some(addin));
        assert!(closed.validates(&missing));
        assert!(!closed.holds_open_workbooks());
        assert!(table.clone().with_open_workbooks().bindings().holds_open_workbooks());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn early_execution_is_separate_from_parallelism_and_is_revoked_on_replacement() {
        for (early, cached, lane, allowed) in [
            (false, false, false, false),
            (true, false, false, true),
            (true, true, false, false),
            (true, false, true, false),
        ] {
            let mut table = CallableTable::new();
            table
                .register(
                    "F",
                    Rc::new(Permission {
                        early,
                        cached,
                        lane,
                    }),
                )
                .unwrap();
            let handle = table.bind(None, "F").unwrap();
            assert_eq!(table.bindings().permits_early_execution(handle), allowed);
            if !cached && !lane {
                assert_eq!(table.bindings().max_parallel_calls(handle), 8);
            }
            let lease = table.resolve(handle).unwrap().clone();
            let mut replacement = CallableTable::new();
            replacement
                .register(
                    "F",
                    Rc::new(Permission {
                        early: false,
                        cached: false,
                        lane: false,
                    }),
                )
                .unwrap();
            table.replace(replacement);
            assert!(table.resolve(handle).is_none());
            let current = table.bind(None, "F").unwrap();
            assert!(!table.bindings().permits_early_execution(current));
            assert_eq!(lease.permits_early_execution(), early);
        }
    }

    #[derive(Debug)]
    struct Unwinding(Option<calc_func::UserReevaluationReason>);
    impl UserFunction for Unwinding {
        fn permits_early_execution(&self) -> bool {
            true
        }
        fn max_parallel_calls(&self) -> usize {
            8
        }
        fn reevaluation_policy(&self) -> Option<calc_func::UserReevaluationReason> {
            self.0
        }
        fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
            Ok(CalcValue::number(1.0))
        }
    }
    /// Answer 13 harvest trap: the status 64 policy must not switch off pool parallelism or
    /// early execution (a `$` XLL that never meets a pending producer keeps both); provisional
    /// arguments still do.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_status_64_policy_keeps_parallelism_and_early_execution() {
        for (policy, parallel, early) in [
            (None, 8, true),
            (
                Some(calc_func::UserReevaluationReason::XllUncalcedUnwind),
                8,
                true,
            ),
            (
                Some(calc_func::UserReevaluationReason::ProvisionalArguments),
                1,
                false,
            ),
        ] {
            let mut table = CallableTable::new();
            table.register("F", Rc::new(Unwinding(policy))).unwrap();
            let handle = table.bind(None, "F").unwrap();
            let bindings = table.bindings();
            assert_eq!(bindings.max_parallel_calls(handle), parallel, "{policy:?}");
            assert_eq!(bindings.permits_early_execution(handle), early, "{policy:?}");
            assert_eq!(bindings.permits_provisional(handle), policy.is_some());
        }
    }

    #[derive(Debug)]
    struct Twice;
    impl UserFunction for Twice {
        fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
            match arguments {
                [a] => a
                    .as_number()
                    .map(|n| CalcValue::number(n * 2.0))
                    .ok_or("number required".into()),
                _ => Err("one argument required".into()),
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn merging_callables_preserves_descriptors_and_table_identity() {
        let mut destination = CallableTable::new();
        destination.register("Existing", Rc::new(Twice)).unwrap();
        let existing = destination.bind(None, "Existing").unwrap();
        let mut provider = CallableTable::new();
        let descriptor = CallableDescriptor {
            name: "Twice".into(),
            origin: "provider".into(),
            ..CallableDescriptor::default()
        };
        provider
            .register_described(Some("Provider.xll"), "Twice", Rc::new(Twice), descriptor.clone())
            .unwrap();
        let foreign = provider.bind(Some("Provider.xll"), "Twice").unwrap();

        destination.add_from(&provider).unwrap();

        assert_eq!(
            destination.descriptor(Some("Provider.xll"), "Twice"),
            Some(&descriptor)
        );
        assert_eq!(destination.bind(None, "Existing"), Some(existing));
        assert!(destination.resolve(foreign).is_none());
        assert!(destination.bind(Some("Provider.xll"), "Twice").is_some());
        assert!(destination.add_from(&provider).is_err());
        assert_eq!(
            destination.descriptor(Some("Provider.xll"), "Twice"),
            Some(&descriptor)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn conflict_check_matches_add_from_without_copying() {
        let mut destination = CallableTable::new();
        destination.register("Existing", Rc::new(Twice)).unwrap();
        let mut clash = CallableTable::new();
        clash.register("EXISTING", Rc::new(Twice)).unwrap();
        let mut apart = CallableTable::new();
        apart.register("Other", Rc::new(Twice)).unwrap();

        let mut probe = CallableTable::new();
        probe.register("Existing", Rc::new(Twice)).unwrap();
        assert_eq!(destination.conflicts_with(&clash), probe.add_from(&clash));
        assert!(destination.conflicts_with(&clash).is_err());
        assert_eq!(destination.conflicts_with(&apart), Ok(()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_workbooks_function_takes_the_place_of_an_add_ins() {
        let mut table = CallableTable::new();
        table.register("Twice", Rc::new(Twice)).unwrap();
        table.register("Other", Rc::new(Twice)).unwrap();
        let (addins, other) = (table.bind(None, "Twice").unwrap(), table.bind(None, "Other"));
        let mut own = CallableTable::new();
        own.register("TWICE", Rc::new(Twice)).unwrap();

        table.put_over(&own).unwrap();

        assert!(table.resolve(addins).is_none());
        assert!(table.resolve(table.bind(None, "Twice").unwrap()).is_some());
        assert_eq!(table.bind(None, "Other"), other);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reload_preserves_slots_and_revokes_old_handles_without_retargeting_leases() {
        let mut table = CallableTable::new();
        table.register("Twice", Rc::new(Twice)).unwrap();
        let first = table.bind(None, "Twice").unwrap();
        let lease = table.resolve(first).unwrap().clone();
        let mut next = CallableTable::new();
        next.register("Twice", Rc::new(ReturnsMissing)).unwrap();
        table.replace(next);
        let second = table.bind(None, "Twice").unwrap();
        assert_eq!(first.slot, second.slot);
        assert_eq!(second.generation, first.generation + 1);
        assert!(table.resolve(first).is_none());
        assert!(table.resolve(second).is_some());
        assert_eq!(
            lease.call(&[CalcValue::number(21.0)]).unwrap(),
            CalcValue::number(42.0)
        );
        let mut foreign = CallableTable::new();
        foreign.register("Twice", Rc::new(Twice)).unwrap();
        assert!(foreign.resolve(second).is_none());
        table.replace(CallableTable::new());
        assert!(table.resolve(second).is_none());
        let mut restored = CallableTable::new();
        restored.register("Twice", Rc::new(Twice)).unwrap();
        table.replace(restored);
        assert_ne!(table.bind(None, "Twice").unwrap(), second);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn divergent_table_clones_cannot_authorize_each_others_replacements_or_new_slots() {
        let mut first = CallableTable::new();
        first.register("Twice", Rc::new(Twice)).unwrap();
        let mut second = first.clone();
        first.register("New", Rc::new(Twice)).unwrap();
        second.register("Other", Rc::new(ReturnsMissing)).unwrap();
        assert!(second.resolve(first.bind(None, "New").unwrap()).is_none());
        let mut next = CallableTable::new();
        next.register("Twice", Rc::new(ReturnsMissing)).unwrap();
        first.replace(next);
        let mut next = CallableTable::new();
        next.register("Twice", Rc::new(Twice)).unwrap();
        second.replace(next);
        assert!(second.resolve(first.bind(None, "Twice").unwrap()).is_none());
    }

    /// Native-only: exercises distinct OS thread identity namespaces.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn callable_ids_cannot_cross_thread_owners() {
        let first = std::thread::spawn(|| {
            let mut table = CallableTable::new();
            table.register("Twice", Rc::new(Twice)).unwrap();
            table.bind(None, "Twice").unwrap()
        })
        .join()
        .unwrap();
        assert!(
            std::thread::spawn(move || {
                let mut table = CallableTable::new();
                table.register("Twice", Rc::new(ReturnsMissing)).unwrap();
                table.resolve(first).is_none()
            })
            .join()
            .unwrap()
        );
    }

    #[derive(Debug)]
    struct ReturnsMissing;
    impl UserFunction for ReturnsMissing {
        fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
            Ok(CalcValue::missing())
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_generic_adapter_cannot_publish_missing_as_a_value() {
        let mut functions = CallableTable::new();
        functions
            .register("MissingResult", Rc::new(ReturnsMissing))
            .unwrap();
        assert!(
            functions
                .call("MissingResult", &[])
                .unwrap_err()
                .contains("missing argument")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn registration_is_local_case_insensitive_and_rejects_duplicates() {
        let mut functions = CallableTable::new();
        functions.register("Twice", Rc::new(Twice)).unwrap();
        assert!(functions.register("tWICE", Rc::new(Twice)).is_err());
        assert!(functions.register("", Rc::new(Twice)).is_err());
        assert_eq!(
            functions.call("twice", &[CalcValue::number(21.0)]).unwrap(),
            CalcValue::number(42.0)
        );
        assert!(functions.call("TWICE", &[]).is_err());
        assert_eq!(
            CallableTable::new().call("Twice", &[]).unwrap(),
            CalcValue::error(WorksheetErrorCode::Name)
        );
    }
}
