//! The capability policy a VBA project runs under (CalcVBA `PolicyHost`).
//!
//! The policy belongs to the load: a [`LoadContext`] names it, and every host built for that load is
//! wrapped. Guarded (CalcVBA's `PolicyMode::Safe` until the post-vx1 rename, dc-8ovd) denies
//! seven capabilities (files, processes, environment, `Declare`, COM activation,
//! `SendKeys`/`AppActivate`) with the VBA errors 70, 53 and 429, and gives a project settings that
//! only it sees and that end with it. `Full` lets all eight reach the host,
//! and both write the context's audit log ([`LoadContext::audit`]). With no policy (the default),
//! nothing is wrapped and behaviour is what it was before the policy existed.

use crate::LoadContext;
use std::sync::Arc;

pub use calcvba_lib::{Prediction, PredictionSource};
use calcvba_hal::{HostServices, PolicyHost};
pub use calcvba_hal::outside::route::Decider;
// CalcVBA keeps `PolicyMode::Safe` for DNA Calc's Guarded until the post-vx1 rename (dc-8ovd).
pub use calcvba_hal::{
    AuditHandle, AuditSnapshot, OutsideCall, Capability, CapabilitySet, Decision, POLICY_DENIED_CODE, PolicyMode,
};

/// The registered libraries every Excel workbook with a VBA project lists: VBA, Excel, OLE
/// Automation (stdole), Microsoft Office and Microsoft Scripting Runtime. Reading their metadata
/// at compile time is a reference lookup of a fixed, well-known library, not a request by the
/// project's code.
const STANDARD_LIBRARIES: [&str; 5] = [
    "000204ef-0000-0000-c000-000000000046",
    "00020813-0000-0000-c000-000000000046",
    "00020430-0000-0000-c000-000000000046",
    "2df8d04c-5bfa-101b-bde5-00aa0044de52",
    "420b2830-e718-11cf-893d-00a0c9054228",
];

/// Whether a library identity (with or without braces, any case) is a standard library.
pub fn is_standard_library_guid(guid: &str) -> bool {
    let guid = guid
        .trim_matches(|c| c == '{' || c == '}')
        .to_ascii_lowercase();
    STANDARD_LIBRARIES.contains(&guid.as_str())
}

fn is_standard_library(reference: &calcvba_symbol::manifest::ProjectReference) -> bool {
    use calcvba_symbol::manifest::ProjectReference as R;
    matches!(reference, R::TypeLibrary { guid: Some(guid), .. } if is_standard_library_guid(guid))
}

/// Apply the same policy while compiler resolution could load a native type library, except when
/// every reference is a standard library ([`STANDARD_LIBRARIES`]): a Windows file lists them all
/// the time, and denying their metadata made Guarded refuse every case of every such workbook.
/// A reference to any other library, by name or by identity, is still denied and audited.
pub(crate) fn compilation_scope(
    context: &LoadContext,
    references: &[calcvba_symbol::manifest::ProjectReference],
) -> calcvba_com::ComPolicyScope {
    if references.iter().all(is_standard_library) {
        return calcvba_com::ComPolicyScope::unrestricted();
    }
    wrap(context, calcvba_hal::adapters::builder::HostBuilder::new().build()).enter_com_policy()
}

/// Wrap a host with the context's policy, sharing its audit log.
pub(crate) fn wrap(context: &LoadContext, host: Arc<dyn HostServices>) -> Arc<dyn HostServices> {
    let (Some(mode), Some(audit)) = (context.policy(), context.audit()) else {
        return host;
    };
    let denied = mode.denied_capabilities();
    // The facet of folders or files a person named for macros applies authority per path and operation. Folders are named off
    // Windows alone (`MacroFiles::plan`); files are granted on a page of any host.
    let denied = if context.files().is_some_and(|files| !files.needs_unguarded()) {
        denied.difference(CapabilitySet::of(&[Capability::FsRead, Capability::FsWrite]))
    } else {
        denied
    };
    // `SaveSetting` and the like reach a store of the project's own there (`SpreadsheetHost::settings`).
    let denied = denied.difference(CapabilitySet::of(&[Capability::Settings]));
    PolicyHost::with_denied(host, denied).with_audit(audit.clone()).into_host()
}

/// The capabilities a set of project sources can request, from a lexical scan: names of the
/// gated built-ins and `Declare` statements. A static over-approximation, used where no bound
/// program is at hand.
pub fn predict_lexical(sources: &[&str]) -> Prediction {
    calcvba_lib::predicted_capabilities_lexical(sources)
}
