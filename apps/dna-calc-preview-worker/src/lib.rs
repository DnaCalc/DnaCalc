//! The browser carrier for level-one workbook serving: the runtime is built first and the page attaches
//! to it as a face (HOST_LAYERS 4.9, 8.2). The wasm entry point is in `bin/`; this part is portable.
use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{
    FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, WorkBudget, blank_package,
};
use calc_skin::MacroPolicy;
use calc_skin_host::{FileOrigin, MacroCarrier, SkinHost};
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// The runtime of one worker and the skin host attached to its workbook.
pub struct Hosted {
    pub runtime: Rc<HostRuntime>,
    pub host: Rc<SkinHost>,
    pub workbook: u64,
}

/// Build the runtime, adopt a blank workbook with the interactive budget, then attach the page's skin host.
/// The workbook takes the regional settings of the browser's `language`, or en-US when it names no known
/// culture, as DNA Calc's worker does.
pub fn build(language: Option<&str>) -> Result<Hosted, String> {
    let locale = language
        .and_then(FormatProfile::for_culture)
        .or_else(|| FormatProfile::for_culture("en-US"));
    let runtime = HostRuntime::new();
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions { locale, ..HostOptions::default() },
    )
    .map_err(|error| format!("{error:?}"))?;
    session.set_calculation_budget(WorkBudget::evaluations(64));
    let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), workbook, false, HostProfile::new(HostKind::local()))
        .ok_or("the runtime did not hold the new workbook")?;
    // The browser hands over a file's name and bytes and nothing on where it came from.
    host.start_file_macros(MacroCarrier::Page, MacroPolicy::default(), FileOrigin::Unknown)
        .map_err(|why| format!("macro policy: {why:?}"))?;
    Ok(Hosted { runtime, host: Rc::new(host), workbook })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_unknown_browser_language_reads_as_en_us() {
        for (language, culture) in [(None, "en-US"), (Some("tlh"), "en-US"), (Some("de-DE"), "de-DE")] {
            let hosted = build(language).unwrap();
            let session = hosted.runtime.session_of(hosted.workbook).unwrap();
            assert_eq!(session.borrow().host().options().locale, FormatProfile::for_culture(culture), "{language:?}");
        }
    }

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

    /// dc-6n34w remainder (dc-x13zl item 3): not only the same session, but the runtime's other scopes reach
    /// the page. An `Application.StatusBar` command and a macro's Select through the runtime (what the object
    /// model and a VBA project do) arrive on the page's connection.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_runtime_scope_reaches_the_page_connection() {
        use calc_host::automation::{Actor, AppCommand, ViewCommand};
        use calc_host::value::{CellKey, Selection};
        use calc_skin::{Event, SelectionCause, ViewId, WorkbookPort, WritePolicy};
        let hosted = build(None).unwrap();
        let page = hosted.host.connect(calc_skin::Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        while page.next_frame().unwrap().is_some() {}
        let held = hosted.runtime.session_of(hosted.workbook).unwrap();
        let sheet = held.borrow().host().sheets()[0].id();
        let at = CellKey::new(sheet, 3, 2).unwrap();
        hosted.runtime.execute_app(Actor::Macro, AppCommand::SetStatusBar(Some("From a macro".into()))).unwrap();
        hosted
            .runtime
            .execute_view(Actor::Macro, ViewCommand::Select { window: 1, workbook: hosted.workbook, selection: Selection::cell(at) })
            .unwrap();
        let mut events = Vec::new();
        while let Some(frame) = page.next_frame().unwrap() {
            events.extend(frame.events);
        }
        assert!(events.contains(&Event::StatusBar { text: Some("From a macro".into()) }), "{events:?}");
        assert!(
            events.iter().any(|e| matches!(e, Event::Selection { cause: SelectionCause::Macro { .. }, selection }
                if selection.active == Some(calc_skin::grid::Key::of(at)))),
            "{events:?}"
        );
    }
}
