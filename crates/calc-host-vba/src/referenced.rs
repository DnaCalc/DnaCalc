//! The other workbooks' projects that a project refers to ([`calc_vba::shared_projects`]).

use crate::{Placement, ProjectGrant, WorkbookEvents};
use calc_vba::shared_projects::{SharedProject, may_be_referenced};
use calc_vba::{OfficeModuleKind, OfficeProject, OfficeReference};
use std::rc::Rc;

/// What other projects may know of `project`, in the workbook that macros name `path`.
pub(crate) fn shared(project: &OfficeProject, path: &str) -> Option<SharedProject> {
    if !may_be_referenced(project.name(), path) {
        return None;
    }
    let of = |standard: bool| {
        project.modules().iter().filter(|module| (module.kind == OfficeModuleKind::Standard) == standard)
            .map(|module| (module.name.clone(), module.source.clone())).collect()
    };
    Some(SharedProject { name: project.name().into(), path: path.into(), modules: of(true), classes: of(false) })
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The projects that `project` refers to and that are found: in an open workbook, or in the file. Excel says of a procedure
/// that needs another one "Can't find project or library".
pub(crate) fn find(placement: &Placement, grant: &ProjectGrant, project: &OfficeProject, own: &str) -> Vec<Rc<SharedProject>> {
    project.references().iter().filter_map(|reference| {
        let OfficeReference::Project { name, path } = reference else { return None };
        // `*\CC:\Add-ins\Tools.xlam`: the letter says of which kind the project is.
        let path = path.strip_prefix("*\\").and_then(|path| path.get(1..)).unwrap_or(path);
        let named = |found: &SharedProject| found.name.eq_ignore_ascii_case(name);
        opened(placement, path).filter(|found| named(found)).or_else(|| read(placement, grant, path, own).map(Rc::new).filter(|found| named(found)))
    }).collect()
}

fn opened(placement: &Placement, path: &str) -> Option<Rc<SharedProject>> {
    placement.runtime.open_workbook_ids().into_iter().find_map(|id| {
        let project = placement.runtime.running_project_of(id)?.downcast::<WorkbookEvents>().ok()?;
        let own = project.shared.get().filter(|own| file_name(&own.path).eq_ignore_ascii_case(file_name(path)))?;
        // By the time of a call it may be closed.
        Some(Rc::new(SharedProject { path: path.to_owned(), ..SharedProject::clone(own) }))
    })
}

/// The file at `path`, or one of its name beside `own`, the workbook that refers to it, or in the current folder.
fn read(placement: &Placement, grant: &ProjectGrant, path: &str, own: &str) -> Option<SharedProject> {
    let files = placement.context.files()?;
    if grant.policy() != calc_macro_security::VbaPolicy::Full {
        return None;
    }
    let beside = own.strip_suffix(file_name(own)).filter(|folder| !folder.is_empty()).map(|folder| format!("{folder}{}", file_name(path)));
    let current = files.default_directory().map(|folder| format!("{}\\{}", folder.trim_end_matches('\\'), file_name(path)));
    [Some(path.to_owned()), beside, current].into_iter().flatten().find_map(|path| {
        let project = calc_host::automation::macros_of_file(files.read(&path).ok()?)?;
        shared(&calc_vba::read_office_project_for_execution(&project).ok()?, &path)
    })
}
