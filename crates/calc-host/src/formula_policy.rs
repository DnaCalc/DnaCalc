//! Execution-policy enforcement and auditing for formula outside-reach routes (`dc-hk7im`).
//!
//! Formulas are code (`docs/design/GUARDED_EXECUTION.md` section 4.1): `RTD` (`com.activate`),
//! `WEBSERVICE` / `IMAGE` (`network`), `IMPORTCSV` / `IMPORTTEXT` (`fs.read`), and live external
//! workbook links (`fs.read` / `network`) take the same capability decision and audit vocabulary
//! as VBA and the object model, including for workbooks with no macro at all.

use calc_doc_model::value::{CalcValue, WorksheetErrorCode};
use calc_func::{FetchKind, FetchRequest, FetchRoute, ImportKind, ImportRoute};
use calc_object_model::{descriptor::Capability, policy::MacroSecurity};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashSet},
    hash::{BuildHasher, RandomState},
    rc::Rc,
};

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
    /// worker, the skin host and the command line alike: Off denies every outside-reach route
    /// until the person enables the workbook's content ([`Self::content_enabled`]), Guarded
    /// mediates each one, Unguarded leaves them direct.
    pub fn for_workbook_level(level: MacroSecurity) -> Self {
        Self::from_level(level)
    }

    /// The policy for a workbook whose content the person enabled from the bar (dc-psyfa): at Off
    /// its formulas reach outside it as at Unguarded, as Excel's "Enable Content" lifts its block
    /// on external content for that file. Guarded keeps mediating and Unguarded is unchanged.
    pub fn content_enabled(level: MacroSecurity) -> Self {
        match level {
            MacroSecurity::Off => Self::unguarded(),
            level => Self::from_level(level),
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

/// The audit keeps the newest decisions only: a host that never drains it (a long-running page)
/// does not grow without bound.
const AUDIT_LIMIT: usize = 4096;

/// How many distinct denied targets [`FormulaPolicyState::denied`] names for the bar.
const DENIED_LIMIT: usize = 8;

#[derive(Debug, Default)]
pub(crate) struct FormulaPolicyState {
    pub(crate) policy: FormulaPolicy,
    pub(crate) audit: Vec<FormulaAuditRecord>,
    /// Distinct `ROUTE target` texts denied under the current policy, in first-seen order.
    pub(crate) denied: Vec<String>,
    /// A Guarded macro or add-in changed what this workbook calculates ([`Self::limit`]).
    limited: bool,
    /// What the formulas reached at Unguarded before that, each as [`Self::key`].
    reached: HashSet<u64>,
    keys: RandomState,
}

impl FormulaPolicyState {
    pub(crate) fn new(policy: FormulaPolicy) -> Self {
        Self { policy, ..Self::default() }
    }

    /// The state of a copy of the workbook that calculates by itself: the same rights, with an audit of its own.
    pub(crate) fn of_copy(&self) -> Self {
        Self {
            limited: self.limited,
            reached: self.reached.clone(),
            keys: self.keys.clone(),
            ..Self::new(self.policy.clone())
        }
    }

    /// A Guarded macro or add-in changed what this workbook calculates. It may reach nothing outside itself, and a
    /// formula or value that it writes into a workbook with more rights would do that for it. So these formulas go on
    /// reaching what they reached before, and nothing new, until the person decides ([`Self::lift_limit`]).
    pub(crate) fn limit(&mut self) {
        self.limited = true;
    }

    pub(crate) fn limited(&self) -> bool {
        self.limited
    }

    /// The person decided about the workbook as it is now. Whether formulas were held back.
    pub(crate) fn lift_limit(&mut self) -> bool {
        let held = self.limited && self.policy.level() == MacroSecurity::Unguarded && !self.denied.is_empty();
        if std::mem::take(&mut self.limited) {
            self.denied.clear();
        }
        held
    }

    fn key(&self, route: &str, asked: &str) -> u64 {
        self.keys.hash_one((route, asked))
    }

    /// Installs `policy`; returns whether it changed. A change forgets the denials taken under
    /// the previous one.
    pub(crate) fn set_policy(&mut self, policy: FormulaPolicy) -> bool {
        if self.policy == policy {
            return false;
        }
        self.policy = policy;
        self.denied.clear();
        true
    }

    /// An outside-reach call an add-in makes itself (its `xlfRtd`), not one the workbook's
    /// formula names: the person decided about the add-in by itself, so no level of the workbook
    /// denies it (dc-15dk). Audited.
    pub(crate) fn decide_and_audit_addin(
        &mut self,
        capability: Capability,
        route: &'static str,
        subject: String,
    ) -> bool {
        self.record(capability, route, subject, true);
        true
    }

    fn record(&mut self, capability: Capability, route: &'static str, subject: String, allowed: bool) {
        if !allowed && self.denied.len() < DENIED_LIMIT {
            let text = format!("{route} {subject}");
            if !self.denied.contains(&text) {
                self.denied.push(text);
            }
        }
        if self.audit.len() >= AUDIT_LIMIT {
            self.audit.drain(..AUDIT_LIMIT / 2);
        }
        self.audit.push(FormulaAuditRecord {
            capability: capability.key(),
            route,
            subject,
            level: self.policy.level(),
            allowed,
        });
    }

    pub(crate) fn decide_and_audit(
        &mut self,
        capability: Capability,
        route: &'static str,
        subject: String,
    ) -> bool {
        self.decide_about(capability, route, subject, "")
    }

    /// [`Self::decide_and_audit`] where `subject` does not name all that the request carries outside: `rest` does.
    pub(crate) fn decide_about(&mut self, capability: Capability, route: &'static str, subject: String, rest: &str) -> bool {
        let mut allowed = self.policy.decide(capability);
        if allowed && self.policy.level() == MacroSecurity::Unguarded {
            let key = self.key(route, &format!("{subject}\0{rest}"));
            if self.limited {
                allowed = self.reached.contains(&key);
            } else {
                self.reached.insert(key);
            }
        }
        self.record(capability, route, subject, allowed);
        allowed
    }

    /// Whether the formulas may take values from a workbook that is open. Macros of every level read those themselves, so
    /// [`Self::limit`] changes nothing here.
    pub(crate) fn decide_open_workbook(&mut self, subject: String) -> bool {
        let capability = external_link_capability(&subject);
        let allowed = self.policy.decide(capability);
        self.record(capability, "ExternalLink", subject, allowed);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Off denies every outside-reach capability, as the command line always did, and names each
    /// distinct target once for the bar; enabling the content allows them; a person-loaded
    /// add-in's own RTD call is not the workbook's reach and Off does not deny it (dc-psyfa).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn off_denies_until_content_is_enabled_and_names_what_it_denied() {
        assert_eq!(FormulaPolicy::for_workbook_level(MacroSecurity::Off), FormulaPolicy::off());
        assert_eq!(FormulaPolicy::for_workbook_level(MacroSecurity::Guarded), FormulaPolicy::guarded());
        assert_eq!(FormulaPolicy::content_enabled(MacroSecurity::Off), FormulaPolicy::unguarded());
        assert_eq!(FormulaPolicy::content_enabled(MacroSecurity::Guarded), FormulaPolicy::guarded());

        let mut state = FormulaPolicyState::new(FormulaPolicy::for_workbook_level(MacroSecurity::Off));
        for _ in 0..2 {
            assert!(!state.decide_and_audit(Capability::Network, "WEBSERVICE", "https://a.test/".into()));
            assert!(!state.decide_and_audit(Capability::FsRead, "IMPORTTEXT", "/etc/hosts".into()));
        }
        assert_eq!(state.denied, ["WEBSERVICE https://a.test/", "IMPORTTEXT /etc/hosts"]);
        assert!(state.decide_and_audit_addin(Capability::ComActivate, "RTD", "ExcelDna.Rtd".into()));
        assert_eq!(state.denied.len(), 2);
        assert_eq!(state.audit.len(), 5);
        assert!(state.audit[4].allowed);

        for n in 0..20 {
            state.decide_and_audit(Capability::Network, "IMAGE", format!("https://a.test/{n}"));
        }
        assert_eq!(state.denied.len(), DENIED_LIMIT);

        assert!(state.set_policy(FormulaPolicy::content_enabled(MacroSecurity::Off)));
        assert!(state.denied.is_empty());
        assert!(state.decide_and_audit(Capability::Network, "WEBSERVICE", "https://a.test/".into()));
        assert!(state.denied.is_empty());

        // An add-in's own RTD call is the add-in's, in a Guarded workbook too.
        state.set_policy(FormulaPolicy::guarded());
        assert!(state.decide_and_audit_addin(Capability::ComActivate, "RTD", "ExcelDna.Rtd".into()));
    }

    /// The audit keeps the newest decisions: a page that never drains it stays bounded.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_audit_stays_bounded() {
        let mut state = FormulaPolicyState::new(FormulaPolicy::unguarded());
        for n in 0..(AUDIT_LIMIT * 2 + 7) {
            state.decide_and_audit(Capability::Network, "WEBSERVICE", n.to_string());
        }
        assert!(state.audit.len() <= AUDIT_LIMIT);
        assert_eq!(state.audit.last().map(|r| r.subject.as_str()), Some((AUDIT_LIMIT * 2 + 6).to_string().as_str()));
    }
}
