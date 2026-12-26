//! Portable Formula Explorer tools.

use crate::{Refusal, Trial};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionalRule {
    GreaterThan(String),
    LessThan(String),
    EqualTo(String),
    Expression(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestSuite {
    pub schema: String,
    pub cases: Vec<TestCase>,
    #[serde(default)]
    pub providers: Vec<ProviderRequirement>,
}

impl TestSuite {
    pub const SCHEMA: &str = "dna.formula-tests/1";
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestCase {
    pub trial: Trial,
    pub expected: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formatted: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestOutcome {
    pub verdict: TestVerdict,
    pub actual: Option<String>,
    pub formatted: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestVerdict {
    Match,
    Mismatch,
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderRequirement {
    pub name: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FormulaOperation {
    Provider(ProviderOperation),
    NativeWorkbook(NativeWorkbookOperation),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NativeWorkbookOperation {
    Recent,
    New,
    EnableMacros,
    Choose,
    OpenRecent { path: String },
    SaveAs(Box<Trial>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NativeWorkbookAnswer {
    /// The native picker's current recent list. None selects browser workbook controls.
    Recent(Option<Vec<String>>),
    Opened {
        name: String,
        trial: Box<Trial>,
        recent: Vec<String>,
        notes: Vec<String>,
        can_enable_macros: bool,
    },
    Saved { path: String, recent: Vec<String> },
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderOperation {
    LoadVba { name: String, source: String },
    UnloadVba,
    ChooseNative,
    /// Present a saved VBA add-in for confirmation without opening it.
    ReviewListedXlam(NativeProvider),
    LoadNative,
    CancelNative,
    UnloadNative { path: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeProvider {
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCatalog {
    pub native: bool,
    pub vba_loaded: bool,
    pub functions: Vec<ProviderFunction>,
    pub libraries: Vec<ProviderLibrary>,
    /// VBA add-ins referenced by the session and not running in this process.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listed_xlams: Vec<NativeProvider>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderFunction {
    pub name: String,
    pub origin: String,
    pub signature: String,
    pub description: String,
    /// Where more help is, as in [`crate::FunctionFacts::help_topic`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help_topic: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arguments: Vec<crate::FunctionArgument>,
    /// The registration behind a native add-in's function; `None` for a function that has no
    /// native registration (a VBA function, whose arguments and result cross as values).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<FunctionProvenance>,
}

/// A native add-in function's registration, as `xlfRegister` received it (dc-svxa0).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionProvenance {
    /// The add-in file's name.
    pub library: String,
    /// The exported procedure the registration names.
    pub procedure: String,
    /// The registration's type text.
    pub type_text: String,
    /// The registration id the host returned.
    pub registration: u64,
    pub category: String,
    /// The return, then one entry per parameter.
    pub result: BoundaryType,
    pub parameters: Vec<BoundaryParameter>,
    /// `volatile`, `thread-safe`, `asynchronous`, `macro sheet equivalent`: what the type text's flags say.
    pub traits: Vec<String>,
}

/// One type code of a registration's type text and the C type it crosses as.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryType {
    pub code: String,
    pub crosses_as: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryParameter {
    pub name: String,
    pub kind: BoundaryType,
    pub description: String,
}

/// What the stage shows of one evaluation: every native add-in call it made, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    /// Whether this host can load native add-ins at all. Where it is false there are no calls.
    pub native: bool,
    /// What the formula evaluated to, or why it did not, in one line.
    pub result: String,
    pub calls: Vec<BoundaryCall>,
}

/// One call of a native add-in function crossing the boundary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryCall {
    pub function: String,
    pub procedure: String,
    pub type_text: String,
    /// The return's type code.
    pub result_code: String,
    /// The call ran on a calculation worker thread (a thread-safe registration).
    pub worker: bool,
    pub arguments: Vec<BoundaryArgument>,
    /// The C API calls the add-in made from inside the call.
    pub callbacks: Vec<BoundaryCallback>,
    /// C API calls made after the listed ones.
    pub callbacks_dropped: u64,
    pub outcome: BoundaryOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryArgument {
    pub code: String,
    /// What the formula gave.
    pub given: String,
    /// What native code was handed; `None` when preparation stopped before this argument crossed.
    pub passed: Option<String>,
    /// The operand type (`xltypeNum`...) or C type it crossed as.
    pub wire: String,
    /// What the host did to the given value first, in order.
    pub steps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryCallback {
    pub name: String,
    /// How many operands the add-in passed.
    pub count: i32,
    /// The status the host returned (0 is success).
    pub status: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoundaryOutcome {
    Returned {
        /// The returned operand's type with its ownership bits, or the C type.
        wire: String,
        /// The value as the add-in returned it.
        returned: String,
        /// The value the formula received.
        value: String,
        /// Who released the result's memory; empty when there was nothing to release.
        release: String,
    },
    /// An argument did not convert to its declared type: the function was not entered.
    NotEntered { argument: usize, value: String },
    /// The registration was closed or unloaded.
    Unavailable { value: String },
    /// The host refused the call or could not read the return.
    Refused { entered: bool, why: String },
    /// A callback answered `xlretUncalced`; the attempt was discarded and the formula runs again.
    Discarded,
    /// An asynchronous function took its handle; the value arrives through `xlAsyncReturn`.
    Pending,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderLibrary {
    pub path: String,
    pub sha256: String,
    pub functions: Vec<String>,
}

impl BoundaryArgument {
    /// The argument's crossing in one line; `position` counts from 1.
    pub fn sentence(&self, position: usize) -> String {
        let steps = if self.steps.is_empty() {
            String::new()
        } else {
            format!(" [{}]", self.steps.join(", "))
        };
        match &self.passed {
            Some(passed) => format!(
                "argument {position} ({}): given {}{steps} -> crossed as {}: {passed}",
                self.code, self.given, self.wire
            ),
            None => format!(
                "argument {position} ({}): given {}{steps} -> did not cross",
                self.code, self.given
            ),
        }
    }
}

impl BoundaryCallback {
    pub fn sentence(&self) -> String {
        format!(
            "callback {} with {} operands -> status {}",
            self.name, self.count, self.status
        )
    }
}

impl BoundaryCall {
    /// The call's heading: the function, its procedure and type text.
    pub fn heading(&self) -> String {
        format!(
            "call {} (procedure {}, type text {}){}",
            self.function,
            self.procedure,
            self.type_text,
            if self.worker { ", on a calculation worker" } else { "" }
        )
    }

    /// How the call ended, in one line. A refusal is part of the story, so it reads as one.
    pub fn ending(&self) -> String {
        match &self.outcome {
            BoundaryOutcome::Returned { wire, returned, value, release } => {
                let coerced = if returned == value {
                    String::new()
                } else {
                    format!(", which the formula receives as {value}")
                };
                let released = if release.is_empty() {
                    String::new()
                } else {
                    format!("; released by {release}")
                };
                format!("returned {} as {wire}: {returned}{coerced}{released}", self.result_code)
            }
            BoundaryOutcome::NotEntered { argument, value } => format!(
                "not entered: argument {} does not convert to its declared type; the formula receives {value}",
                argument + 1
            ),
            BoundaryOutcome::Unavailable { value } => {
                format!("not entered: the registration is closed; the formula receives {value}")
            }
            BoundaryOutcome::Refused { entered, why } => format!(
                "refused {}: {why}",
                if *entered { "after the function ran" } else { "before entry" }
            ),
            BoundaryOutcome::Discarded => {
                "discarded: a callback answered xlretUncalced, so the formula is evaluated again after its producer".into()
            }
            BoundaryOutcome::Pending => {
                "pending: the function took its asynchronous handle; the value arrives through xlAsyncReturn".into()
            }
        }
    }
}

impl FunctionProvenance {
    /// Where the function came from, in one line.
    pub fn sentence(&self) -> String {
        format!(
            "from {}, procedure {}, type text {}, registration {}{}",
            self.library,
            self.procedure,
            self.type_text,
            self.registration,
            if self.category.is_empty() {
                String::new()
            } else {
                format!(", category {}", self.category)
            },
        )
    }
}

impl BoundaryParameter {
    pub fn sentence(&self) -> String {
        format!(
            "{} {} as {}{}",
            self.kind.code,
            self.name,
            self.kind.crosses_as,
            if self.description.is_empty() {
                String::new()
            } else {
                format!(": {}", self.description)
            },
        )
    }
}
