//! What an application supplies to the load of a VBA project (dc-87f1t, HOST_LAYERS 5.8): the files it mounts and the
//! capability policy. The loaded project keeps both, so no thread state decides what it may reach.

use crate::{
    files::FileSession,
    policy::{AuditHandle, PolicyMode},
};

/// The file session and the policy a load runs under. The default has neither: a project then loads with no mounted
/// files and no policy wrapper.
#[derive(Clone, Default)]
pub struct LoadContext {
    files: Option<FileSession>,
    policy: Option<(PolicyMode, AuditHandle)>,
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
