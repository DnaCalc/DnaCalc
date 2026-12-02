//! The browser carrier for level-one workbook serving: the runtime is built first and the page attaches
//! to it as a face (HOST_LAYERS 4.9, 8.2). The wasm entry point is in `bin/`; this part is portable.
use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{
    FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, WorkBudget, blank_package,
};
use calc_skin_host::SkinHost;
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// The runtime of one worker and the skin host attached to its workbook.
pub struct Hosted {
    pub runtime: Rc<HostRuntime>,
    pub host: Rc<SkinHost>,
    pub workbook: u64,
}

/// Build the runtime, adopt a blank workbook with the interactive budget, then attach the page's skin host.
pub fn build(locale: Option<FormatProfile>) -> Result<Hosted, String> {
    let runtime = HostRuntime::new();
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions { locale, ..HostOptions::default() },
    )
    .map_err(|error| format!("{error:?}"))?;
    session.set_calculation_budget(WorkBudget::evaluations(64));
    let workbook = 1;
    runtime.adopt_session(workbook, Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), workbook, false, HostProfile::new(HostKind::local()))
        .ok_or("the runtime did not hold the new workbook")?;
    Ok(Hosted { runtime, host: Rc::new(host), workbook })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_page_host_attaches_to_the_runtime_session() {
        let hosted = build(None).unwrap();
        let held = hosted.runtime.session_of(hosted.workbook).expect("the runtime holds the workbook");
        let seen = hosted.host.with_session(calc_skin::SelectionCause::Open, |session| {
            std::ptr::eq(held.as_ptr(), session)
        });
        assert!(seen, "the skin host reads the runtime's own session, not a copy");
    }
}
