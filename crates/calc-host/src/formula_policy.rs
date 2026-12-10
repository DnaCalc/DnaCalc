//! Execution-policy enforcement and auditing for formula outside-reach routes (`dc-hk7im`).
//!
//! Formulas are code (`docs/design/GUARDED_EXECUTION.md` section 4.1): `RTD` (`com.activate`),
//! `WEBSERVICE` / `IMAGE` (`network`), `IMPORTCSV` / `IMPORTTEXT` (`fs.read`), and live external
//! workbook links (`fs.read` / `network`) take the same capability decision and audit vocabulary
//! as VBA and the object model, including for workbooks with no macro at all.

use calc_doc_model::value::{CalcValue, WorksheetErrorCode};
use calc_func::{FetchKind, FetchRequest, FetchRoute, ImportKind, ImportRoute};
use calc_object_model::{descriptor::Capability, policy::MacroSecurity};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

/// The policy applied to formula routes that reach outside the workbook (`RTD`, `WEBSERVICE`,
/// `IMAGE`, `IMPORTCSV`, `IMPORTTEXT`, and live external workbook links).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaPolicy {
    level: MacroSecurity,
    grants: BTreeSet<&'static str>,
}

impl Default for FormulaPolicy {
    /// Existing trusted in-process callers retain direct route access until a host installs a
    /// restricted policy, matching [`calc_object_model::policy::PolicyChecker::default`].
    fn default() -> Self {
        Self::unguarded()
    }
}

impl FormulaPolicy {
    /// Allow every installed formula route (while still writing audit entries).
    pub fn unguarded() -> Self {
        Self {
            level: MacroSecurity::Unguarded,
            grants: BTreeSet::new(),
        }
    }

    /// Deny outside-reach formula routes unless the capability is explicitly granted.
    pub fn guarded() -> Self {
        Self {
            level: MacroSecurity::Guarded,
            grants: BTreeSet::new(),
        }
    }

    /// Deny all outside-reach formula routes.
    pub fn off() -> Self {
        Self {
            level: MacroSecurity::Off,
            grants: BTreeSet::new(),
        }
    }

    /// Construct the formula policy corresponding to a host's [`MacroSecurity`] level.
    pub fn from_level(level: MacroSecurity) -> Self {
        Self {
            level,
            grants: BTreeSet::new(),
        }
    }

    /// The policy the applications install for a workbook at the person's macro level, in the
    /// worker and in the skin host alike: Guarded mediates every outside-reach route; Off and
    /// Unguarded leave them direct, as Excel's macro setting does. [`Self::from_level`] is the
    /// stricter command-line mapping, where Off also denies.
    pub fn for_workbook_level(level: MacroSecurity) -> Self {
        match level {
            MacroSecurity::Guarded => Self::guarded(),
            MacroSecurity::Off | MacroSecurity::Unguarded => Self::unguarded(),
        }
    }

    /// Grant an outside capability under [`MacroSecurity::Guarded`].
    pub fn with_grant(mut self, capability: Capability) -> Self {
        self.grants.insert(capability.key());
        self
    }

    /// The execution level of this policy.
    pub const fn level(&self) -> MacroSecurity {
        self.level
    }

    /// Decide whether `capability` is permitted on a formula route.
    pub fn decide(&self, capability: Capability) -> bool {
        match self.level {
            MacroSecurity::Unguarded => true,
            MacroSecurity::Guarded => self.grants.contains(capability.key()),
            MacroSecurity::Off => false,
        }
    }
}

/// One outside-reach decision taken on a formula route (`dc-hk7im`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaAuditRecord {
    /// Shared dotted capability key (`com.activate`, `network`, `fs.read`, `ffi`).
    pub capability: &'static str,
    /// Formula route or function name (`RTD`, `WEBSERVICE`, `IMAGE`, `IMPORTCSV`, `IMPORTTEXT`,
    /// `ExternalLink`).
    pub route: &'static str,
    /// Target named by the formula (RTD ProgID, URL, file path, or external link target).
    pub subject: String,
    /// Execution level in force when decided.
    pub level: MacroSecurity,
    /// Whether the policy permitted the call.
    pub allowed: bool,
}

#[derive(Debug, Default)]
pub(crate) struct FormulaPolicyState {
    pub(crate) policy: FormulaPolicy,
    pub(crate) audit: Vec<FormulaAuditRecord>,
}

impl FormulaPolicyState {
    pub(crate) fn new(policy: FormulaPolicy) -> Self {
        Self {
            policy,
            audit: Vec::new(),
        }
    }

    pub(crate) fn decide_and_audit(
        &mut self,
        capability: Capability,
        route: &'static str,
        subject: String,
    ) -> bool {
        let allowed = self.policy.decide(capability);
        self.audit.push(FormulaAuditRecord {
            capability: capability.key(),
            route,
            subject,
            level: self.policy.level(),
            allowed,
        });
        allowed
    }
}

/// Mediates `WEBSERVICE` and `IMAGE` calls through the host's [`FormulaPolicy`].
#[derive(Debug)]
pub(crate) struct MediatedFetchRoute {
    inner: Rc<dyn FetchRoute>,
    state: Rc<RefCell<FormulaPolicyState>>,
}

impl MediatedFetchRoute {
    pub(crate) fn new(inner: Rc<dyn FetchRoute>, state: Rc<RefCell<FormulaPolicyState>>) -> Self {
        Self { inner, state }
    }
}

impl FetchRoute for MediatedFetchRoute {
    fn decide(&self, request: &FetchRequest) -> Option<CalcValue> {
        let route = match request.kind {
            FetchKind::Text => "WEBSERVICE",
            FetchKind::Picture => "IMAGE",
        };
        let allowed = self.state.borrow_mut().decide_and_audit(
            Capability::Network,
            route,
            request.url.clone(),
        );
        if allowed {
            self.inner.decide(request)
        } else {
            let code = match request.kind {
                FetchKind::Text => WorksheetErrorCode::Value,
                FetchKind::Picture => WorksheetErrorCode::Blocked,
            };
            Some(CalcValue::error(code))
        }
    }

    fn begin(&self, request: FetchRequest) -> u64 {
        self.inner.begin(request)
    }
}

/// The pictures an opened file cached, by the wire URL they were fetched from. Excel does not fetch a good
/// IMAGE cell again on calculation and shows a saved picture on reopening with no fetch, so a request for
/// a cached URL is answered from the file: offline, or with a route bound, the picture stays.
#[derive(Debug)]
pub(crate) struct CachedPictureRoute {
    inner: Option<Rc<dyn FetchRoute>>,
    pictures: Rc<std::collections::BTreeMap<String, calc_doc_model::value::ImageValue>>,
}

impl CachedPictureRoute {
    pub(crate) fn new(
        inner: Option<Rc<dyn FetchRoute>>,
        pictures: Rc<std::collections::BTreeMap<String, calc_doc_model::value::ImageValue>>,
    ) -> Self {
        Self { inner, pictures }
    }
}

impl FetchRoute for CachedPictureRoute {
    fn decide(&self, request: &FetchRequest) -> Option<CalcValue> {
        if request.kind == FetchKind::Picture {
            if let Some(picture) = self.pictures.get(&request.url) {
                return Some(CalcValue::image(picture.clone()));
            }
        }
        match &self.inner {
            Some(inner) => inner.decide(request),
            // No route: the failed fetch (the catalogue's answer, as when nothing is bound).
            None => Some(CalcValue::error(WorksheetErrorCode::Value)),
        }
    }

    fn begin(&self, request: FetchRequest) -> u64 {
        self.inner.as_ref().map_or(0, |inner| inner.begin(request))
    }
}

/// Mediates `IMPORTCSV` and `IMPORTTEXT` calls through the host's [`FormulaPolicy`].
#[derive(Debug)]
pub(crate) struct MediatedImportRoute {
    inner: Rc<dyn ImportRoute>,
    state: Rc<RefCell<FormulaPolicyState>>,
}

impl MediatedImportRoute {
    pub(crate) fn new(inner: Rc<dyn ImportRoute>, state: Rc<RefCell<FormulaPolicyState>>) -> Self {
        Self { inner, state }
    }
}

impl ImportRoute for MediatedImportRoute {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let allowed =
            self.state
                .borrow_mut()
                .decide_and_audit(Capability::FsRead, "IMPORT", path.to_owned());
        allowed.then(|| self.inner.read(path)).flatten()
    }

    fn read_kind(&self, kind: ImportKind, path: &str) -> Option<Vec<u8>> {
        let route = match kind {
            ImportKind::Csv => "IMPORTCSV",
            ImportKind::Text => "IMPORTTEXT",
        };
        let allowed =
            self.state
                .borrow_mut()
                .decide_and_audit(Capability::FsRead, route, path.to_owned());
        allowed.then(|| self.inner.read_kind(kind, path)).flatten()
    }
}

/// Classify an external workbook link target as `network` (HTTP/HTTPS URL) or `fs.read`.
pub(crate) fn external_link_capability(target: &str) -> Capability {
    let lower = target.trim_start().to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Capability::Network
    } else {
        Capability::FsRead
    }
}
