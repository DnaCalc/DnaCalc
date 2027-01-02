//! What is left of a workbook once it is closed: nothing.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, automation::HostRuntime};
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// The runtime's record of a workbook holds the whole document. It stayed after the file was closed, about 130 KB for
/// each opening of a 12 KB file (dc-9v55h).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_closed_file_leaves_nothing_in_memory() {
    let bytes = include_bytes!("../../../apps/dna-onecalc/tests/fixtures/excel-look/excel-saved.xlsx");
    let runtime = HostRuntime::new();
    for project_goes_first in [true, false] {
        let source = Arc::new(MemorySource::new(bytes.to_vec()));
        let file = Arc::downgrade(&source);
        let session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = Rc::new(RefCell::new(session));
        let id = runtime.adopt(session.clone());
        assert_eq!(runtime.adopt(session.clone()), id, "the same workbook once more");
        let placement = calc_host_vba::Placement::in_runtime(&runtime, id);
        let project =
            calc_host_vba::prepare_plain_workbook(&placement, session.borrow().host(), "a.xlsx", 1000, None).unwrap();
        session.borrow_mut().set_user_functions(project.functions());
        project.adopt_shared(session.clone(), true);
        session.borrow_mut().notify_workbook_open();
        assert_eq!(runtime.book_record_count(), 1);
        if project_goes_first {
            drop(project);
            runtime.detach_workbook(id);
        } else {
            runtime.detach_workbook(id);
            drop(project);
        }
        drop((placement, session));
        assert_eq!(runtime.book_record_count(), 0);
        assert_eq!(file.strong_count(), 0, "the file's own bytes");
    }
}
