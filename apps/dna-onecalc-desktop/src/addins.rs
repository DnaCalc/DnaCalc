//! The add-ins this process loaded, behind the host's [`Libraries`] seam, and what the Formula
//! Explorer's Add-in Cabinet and Stage show of them (dc-svxa0): each registration's provenance and
//! each native call's crossing, as the page's plain types. Windows and Linux share this file; the
//! RTD client and the object-model events are Windows-only.
#[cfg(windows)]
use crate::host::{RtdLinks, RtdUpdate};
use crate::host::Libraries;
use calc_addin_host::AddinHost;
#[cfg(windows)]
use calc_addin_host::RtdClient;
use calc_fml::CallableTable;
use calc_value::{CalcValue, CoreRef};
use calc_xll_host::stage::{c_type, type_code};
use calc_xll_host::{CallOutcome, CallTrace, RegistrationInfo, ResultRelease};
use dna_onecalc::MacroSecurity;
use dna_onecalc::skin::{
    BoundaryArgument, BoundaryCall, BoundaryCallback, BoundaryOutcome, BoundaryParameter,
    BoundaryType, FunctionProvenance,
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// How long after a load the host keeps running the add-ins' events and message loop to let a
/// slow add-in finish registering (a Python runtime does so after its open routine returns), and
/// how long the registrations must stay unchanged to call that done.
const SETTLE_QUIET: Duration = Duration::from_millis(800);
const SETTLE_LIMIT: Duration = Duration::from_secs(60);

/// The .xll add-ins this process loaded, over `calc-addin-host`'s add-in set.
pub(crate) struct Addins {
    set: Rc<RefCell<AddinHost>>,
    /// What the registrations looked like when the table was last published.
    published: Cell<u64>,
}

impl Addins {
    pub(crate) fn new(set: Rc<RefCell<AddinHost>>) -> Self {
        Addins {
            set,
            published: Cell::new(0),
        }
    }

    /// A number that changes when a registration is added or removed.
    fn signature(&self) -> u64 {
        let set = self.set.borrow();
        set.registrations().iter().fold(0u64, |sum, r| {
            sum.wrapping_mul(1_000_003)
                .wrapping_add(r.id)
                .wrapping_add(u64::from(r.use_count) << 40)
        })
    }
}

impl Libraries for Addins {
    fn load_xll(&mut self, path: &Path) -> Result<(), String> {
        self.set.borrow_mut().load(path)?;
        self.set.borrow().settle(SETTLE_QUIET, SETTLE_LIMIT);
        Ok(())
    }

    fn unload_xll(&mut self, path: &Path) -> Result<(), String> {
        self.set.borrow_mut().unload(path)
    }

    fn loaded(&self) -> Vec<(PathBuf, Vec<String>)> {
        self.set.borrow().xll_functions()
    }

    fn load_xlam(
        &mut self,
        path: &Path,
        project: &[u8],
        install: bool,
        level: MacroSecurity,
    ) -> Result<Vec<String>, String> {
        let load = self
            .set
            .borrow_mut()
            .load_vba_addin_part(path, project, install, level)?;
        Ok(load.notes)
    }

    fn unload_xlam(&mut self, path: &Path) -> Result<(), String> {
        if self.set.borrow_mut().unload_vba_addin(path) {
            Ok(())
        } else {
            Err(format!("{} is not loaded", path.display()))
        }
    }

    fn loaded_xlam(&self) -> Vec<(PathBuf, Vec<String>)> {
        self.set.borrow().vba_addins()
    }

    fn load_vba(&mut self, name: &str, source: &str, level: MacroSecurity) -> Result<(), String> {
        self.set
            .borrow_mut()
            .load_vba_module(name, source, calc_vba::DEFAULT_STEP_BUDGET, level)
    }

    fn unload_vba(&mut self) {
        let mut set = self.set.borrow_mut();
        let modules: Vec<String> = set.vba_modules().map(str::to_owned).collect();
        for module in modules {
            set.unload_vba_module(&module);
        }
    }

    fn callables(&self) -> Result<CallableTable, String> {
        let table = self.set.borrow().callables()?;
        self.published.set(self.signature());
        Ok(table)
    }

    fn changed(&mut self) -> bool {
        self.signature() != self.published.get() // ubs:ignore - Public registration-count signatures detect changes; no authentication data.
    }

    fn cell_changed(&mut self, _row: u32, _column: u32) {
        // OneCalc has scratch inputs, not workbook Worksheet/Range objects (dc-svqh).
    }

    fn calculated(&mut self) {
        #[cfg(windows)]
        if let Err(why) = self.set.borrow().after_calculate() {
            eprintln!("dna-onecalc-desktop: add-in events: {why}");
        }
    }

    fn provenance(&self) -> Vec<(String, FunctionProvenance)> {
        self.set
            .borrow()
            .registrations()
            .iter()
            .filter(|r| r.macro_type == 1 && r.use_count > 0 && !r.name.is_empty())
            .map(|r| (r.name.clone(), provenance(r)))
            .collect()
    }

    fn trace_calls(&mut self, capacity: usize) {
        self.set.borrow().native().trace_calls(capacity);
    }

    fn take_calls(&mut self) -> Vec<BoundaryCall> {
        self.set.borrow().native().take_call_traces().iter().map(boundary_call).collect()
    }

    #[cfg(windows)]
    fn rtd(&self) -> Option<Rc<dyn RtdLinks>> {
        let client: Rc<RtdClient> = self.set.borrow().rtd().cloned()?;
        Some(client)
    }

    fn registration_names(&self) -> Vec<String> {
        self.set
            .borrow()
            .registrations()
            .iter()
            .map(|r| r.name.clone())
            .collect()
    }

    #[cfg(windows)]
    fn poll_rtd(&mut self, evaluating: bool) -> Vec<RtdUpdate> {
        match self.set.borrow().poll_rtd(evaluating) {
            Ok(inputs) => inputs
                .into_iter()
                .map(|input| RtdUpdate {
                    topic: input.topic,
                    lease: input.lease,
                    sequence: input.sequence,
                    value: input.value,
                })
                .collect(),
            Err(why) => {
                eprintln!("dna-onecalc-desktop: RTD: {why}");
                Vec::new()
            }
        }
    }
}

/// A value as the stage writes it: a number with the digits that round-trip, text in quotes, an
/// error by its spelling, an array by its size and first elements, a reference by its areas.
pub(crate) fn show(value: &CalcValue) -> String {
    match value.core_ref() {
        CoreRef::Number(n) => format!("{n}"),
        CoreRef::Logical(b) => if b { "TRUE" } else { "FALSE" }.to_owned(),
        CoreRef::Text(t) => format!("\"{}\"", String::from_utf16_lossy(t.utf16_code_units())),
        CoreRef::Error(e) => e.excel_spelling().to_owned(),
        CoreRef::Empty => "an empty cell".to_owned(),
        CoreRef::Missing => "nothing (omitted)".to_owned(),
        CoreRef::Array(array) => {
            let shape = array.shape();
            let first: Vec<String> = array.iter_row_major().take(4).map(show).collect();
            let more = if array.cell_count() > first.len() { ", ..." } else { "" };
            format!("array of {} rows and {} columns: {}{more}", shape.rows, shape.cols, first.join(", "))
        }
        CoreRef::Reference(reference) => {
            let areas: Vec<String> = reference
                .areas()
                .iter()
                .map(|area| {
                    let (first, last) = (area.first(), area.last());
                    format!("R{}C{}:R{}C{}", first.row(), first.column(), last.row(), last.column())
                })
                .collect();
            format!("a reference to {}", areas.join(", "))
        }
    }
}

/// A registration as the cabinet shows it.
pub(crate) fn provenance(info: &RegistrationInfo) -> FunctionProvenance {
    let kind = |kind| BoundaryType { code: type_code(kind), crosses_as: c_type(kind).to_owned() };
    let signature = &info.signature;
    let descriptor = info.descriptor();
    let mut names = descriptor.parameters.into_iter();
    FunctionProvenance {
        library: info.origin.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        procedure: info.procedure.clone(),
        type_text: info.type_text.clone(),
        registration: info.id,
        category: info.docs.category.clone(),
        result: kind(signature.result),
        parameters: signature
            .arguments
            .iter()
            .filter(|kind| calc_xll_host::stage::is_parameter(**kind))
            .map(|code| {
                let named = names.next();
                BoundaryParameter {
                    name: named.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
                    kind: kind(*code),
                    description: named.map(|p| p.description).unwrap_or_default(),
                }
            })
            .collect(),
        traits: [
            (signature.volatile, "volatile"),
            (signature.thread_safe, "thread-safe"),
            (signature.asynchronous, "asynchronous"),
            (signature.macro_equivalent, "macro sheet equivalent"),
            (signature.cluster_safe, "cluster-safe"),
        ]
        .into_iter()
        .filter(|(set, _)| *set)
        .map(|(_, name)| name.to_owned())
        .collect(),
    }
}

/// One recorded native call as the stage shows it.
pub(crate) fn boundary_call(trace: &CallTrace) -> BoundaryCall {
    BoundaryCall {
        function: trace.name.clone(),
        procedure: trace.procedure.clone(),
        type_text: trace.type_text.clone(),
        result_code: trace.result_code.clone(),
        worker: trace.worker,
        arguments: trace
            .arguments
            .iter()
            .map(|argument| BoundaryArgument {
                code: argument.code.clone(),
                given: show(&argument.given),
                passed: argument.passed.as_ref().map(show),
                wire: argument.wire.clone(),
                steps: argument.steps.iter().map(|step| (*step).to_owned()).collect(),
            })
            .collect(),
        callbacks: trace
            .callbacks
            .iter()
            .map(|call| BoundaryCallback { name: call.name.clone(), count: call.count, status: call.status })
            .collect(),
        callbacks_dropped: trace.callbacks_dropped,
        outcome: match &trace.outcome {
            CallOutcome::Returned { wire, returned, value, release } => BoundaryOutcome::Returned {
                wire: wire.clone(),
                returned: show(returned),
                value: show(value),
                release: match release {
                    ResultRelease::None => "",
                    ResultRelease::AutoFree12 => "the add-in's xlAutoFree12",
                    ResultRelease::XlFree => "the host (xlbitXLFree)",
                }
                .to_owned(),
            },
            CallOutcome::NotEntered { argument, value } => {
                BoundaryOutcome::NotEntered { argument: *argument, value: show(value) }
            }
            CallOutcome::Unavailable { value } => BoundaryOutcome::Unavailable { value: show(value) },
            CallOutcome::Refused { entered, why } => BoundaryOutcome::Refused { entered: *entered, why: why.clone() },
            CallOutcome::Discarded => BoundaryOutcome::Discarded,
            CallOutcome::Pending => BoundaryOutcome::Pending,
        },
    }
}

/// An add-in set with no window chain, for the Linux command line and the tests: native add-ins
/// through the portable loader and VBA modules; COM add-ins and RTD need the Windows shell.
#[cfg(unix)]
pub(crate) fn session_and_addins(sheet: &str) -> Result<(dna_onecalc::Session, Rc<RefCell<AddinHost>>), String> {
    let session = dna_onecalc::Session::new(sheet).map_err(|e| format!("{e:?}"))?;
    let sheets: Vec<(calc_value::SheetId, String)> =
        session.sheets().map(|(name, id)| (id, name.to_owned())).collect();
    let sheet_refs: Vec<(calc_value::SheetId, &str)> =
        sheets.iter().map(|(id, name)| (*id, name.as_str())).collect();
    let set = AddinHost::with_profile(
        &calc_addin_host::Document { workbook: "Book1", active_sheet: Some(sheet), sheets: &sheet_refs },
        calc_vba::Profile::ValuesOnly,
    )?;
    Ok((session, Rc::new(RefCell::new(set))))
}
