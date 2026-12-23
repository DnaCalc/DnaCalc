//! What an application supplies to the load of a VBA project (dc-87f1t, HOST_LAYERS 5.8): the files it mounts and the
//! capability policy. The loaded project keeps both, so no thread state decides what it may reach.

use crate::{
    files::FileSession,
    policy::{AuditHandle, PolicyMode},
};
use calcvba_host::JitDecline;
use std::{cell::RefCell, rc::Rc};

/// What keeps each project loaded in a context off CalcVBA's JIT (dc-jod42), found by compiling for it without
/// running anything. The project itself runs on the engine the load names, so the answer changes nothing.
#[derive(Clone, Default)]
pub struct JitReport(Rc<RefCell<Option<Vec<JitDecline>>>>);

impl JitReport {
    /// One entry for each refused procedure of the project loaded last, with the VBA editor's lines; empty when the
    /// JIT takes it. `None` when no project compiled or this build has no JIT.
    pub fn declines(&self) -> Option<Vec<JitDecline>> {
        self.0.borrow().clone()
    }

    pub(crate) fn set(&self, declines: Option<Vec<JitDecline>>) {
        *self.0.borrow_mut() = declines;
    }
}

/// The file session and the policy a load runs under. The default has neither: a project then loads with no mounted
/// files and no policy wrapper.
#[derive(Clone, Default)]
pub struct LoadContext {
    files: Option<FileSession>,
    policy: Option<(PolicyMode, AuditHandle)>,
    jit_report: Option<JitReport>,
    calcforms: bool,
}

impl LoadContext {
    /// Mount `files` for the projects loaded in this context.
    pub fn with_files(mut self, files: FileSession) -> Self {
        self.files = Some(files);
        self
    }

    /// Load under `mode`. A Guarded context stays Guarded, and the audit log the context already has is kept.
    pub fn with_policy(mut self, mode: PolicyMode) -> Self {
        // CalcVBA keeps `PolicyMode::Safe` for DNA Calc's Guarded until the post-vx1 rename (dc-8ovd).
        self.policy = Some(match self.policy.take() {
            Some((PolicyMode::Safe, audit)) => (PolicyMode::Safe, audit),
            Some((_, audit)) => (mode, audit),
            None => (mode, AuditHandle::default()),
        });
        self
    }

    /// Fill `report` for each project loaded in this context.
    pub fn with_jit_report(mut self, report: JitReport) -> Self {
        self.jit_report = Some(report);
        self
    }

    /// Run the project's UserForms on CalcForms ([`crate::calcforms`]) instead of DNA Calc's own
    /// forms.
    pub fn with_calcforms(mut self) -> Self {
        self.calcforms = true;
        self
    }

    /// Whether UserForms run on CalcForms.
    pub fn calcforms(&self) -> bool {
        self.calcforms || crate::calcforms::for_all_projects()
    }

    pub(crate) fn jit_report(&self) -> Option<&JitReport> {
        self.jit_report.as_ref()
    }

    /// The mounted files.
    pub fn files(&self) -> Option<&FileSession> {
        self.files.as_ref()
    }

    /// The policy in force; `None` wraps nothing.
    pub fn policy(&self) -> Option<PolicyMode> {
        self.policy.as_ref().map(|(mode, _)| *mode)
    }

    /// The audit log of every project loaded under this context's policy.
    pub fn audit(&self) -> Option<&AuditHandle> {
        self.policy.as_ref().map(|(_, audit)| audit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_guarded_context_stays_guarded_and_keeps_its_audit() {
        let none = LoadContext::default();
        assert!(none.policy().is_none() && none.audit().is_none() && none.files().is_none());
        let guarded = none.clone().with_policy(PolicyMode::Safe);
        let nested = guarded.clone().with_policy(PolicyMode::Full);
        assert_eq!(nested.policy(), Some(PolicyMode::Safe));
        assert_eq!(none.with_policy(PolicyMode::Full).with_policy(PolicyMode::Safe).policy(), Some(PolicyMode::Safe));
    }
}
