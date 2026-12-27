//! `Application.RecentFiles` (dc-3zb90): the files that macros and add-ins put on the list, the newest first, as long as
//! the program runs. The files that the person opened are not on it, so no macro reads their names here.
use super::*;
use InvokeKind::{Get, Method, Put};

/// As many as Excel lists at most.
const MOST: i64 = 50;

/// The list, and how long it may grow.
#[derive(Debug)]
pub struct RecentFiles {
    paths: Vec<String>,
    most: usize,
}

impl Default for RecentFiles {
    fn default() -> Self {
        Self { paths: Vec::new(), most: MOST as usize }
    }
}

impl RecentFiles {
    /// Puts a file first.
    pub(super) fn add(&mut self, path: &str) {
        self.paths.retain(|held| !calc_value::workbook_names_equal(held, path));
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(self.most);
    }

    fn place(&self, path: &str) -> Result<usize, AutoError> {
        self.paths.iter().position(|held| calc_value::workbook_names_equal(held, path))
            .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))
    }
}

fn path_of(target: &ObjectRef) -> Result<&str, AutoError> {
    let ObjectKey::RecentFile(path) = &target.key else { return Err(geometry::type_mismatch()) };
    Ok(path)
}

fn file(path: &str) -> Reply {
    Ok(AutoValue::Object(object("RecentFile", ObjectKey::RecentFile(path.to_owned()))))
}

impl WorkbookAutomation {
    pub(super) fn register_recent_files(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "RecentFiles", Get, |m, t, c| {
            let list = object("RecentFiles", ObjectKey::Application);
            m.with_app_target(t, |_| if c.args.is_empty() { Ok(AutoValue::Object(list.clone())) } else { m.recent_item(&list, c) })
        });
        handlers.on("RecentFiles", "Count", Get, |m, _, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.runtime().app.recent_files.borrow().paths.len() as i32))
        });
        handlers.on("RecentFiles", "Maximum", Get, |m, _, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.runtime().app.recent_files.borrow().most as i32))
        });
        handlers.on("RecentFiles", "Maximum", Put, |m, _, c| {
            let [most] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let most = geometry::integer(most)?;
            if !(0..=MOST).contains(&most) {
                return Err(AutoError::excel(1004, "Unable to set the Maximum property of the RecentFiles class"));
            }
            let runtime = m.runtime();
            let mut list = runtime.app.recent_files.borrow_mut();
            list.most = most as usize;
            list.paths.truncate(most as usize);
            Ok(AutoValue::Empty)
        });
        handlers.on("RecentFiles", "Item", Get, Self::recent_item);
        handlers.on("RecentFiles", "_Default", Get, Self::recent_item);
        handlers.on("RecentFiles", "Add", Method, |m, _, c| {
            let [name] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let path = m.full_path(&name.as_text().ok_or_else(geometry::type_mismatch)?);
            m.runtime().app.recent_files.borrow_mut().add(&path);
            file(&path)
        });
        for member in ["Name", "Path", "Index"] {
            handlers.on("RecentFile", member, Get, |m, t, c| {
                no_args(c)?;
                let path = path_of(t)?;
                let place = m.runtime().app.recent_files.borrow().place(path)?;
                Ok(match c.member.name.as_str() {
                    "Index" => AutoValue::I4(place as i32 + 1),
                    // Excel shows a file of the drive in use without the drive (16.0.20729).
                    "Name" => AutoValue::text(path.split_once(":\\").map_or(path, |(_, rest)| &path[path.len() - rest.len() - 1..])),
                    _ => AutoValue::text(path),
                })
            });
        }
        handlers.on("RecentFile", "Parent", Get, |_, _, c| no_args(c).map(|()| AutoValue::Object(object("RecentFiles", ObjectKey::Application))));
        handlers.on("RecentFile", "Open", Method, |m, t, c| {
            no_args(c)?;
            let path = path_of(t)?;
            m.runtime().app.recent_files.borrow().place(path)?;
            let opened = m.invoke_named(&object("Workbooks", ObjectKey::Workbooks), "Open", Method, &[AutoValue::text(path)])?;
            m.runtime().app.recent_files.borrow_mut().add(path);
            Ok(opened)
        });
        handlers.on("RecentFile", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let runtime = m.runtime();
            let mut list = runtime.app.recent_files.borrow_mut();
            let place = list.place(path_of(t)?)?;
            list.paths.remove(place);
            Ok(AutoValue::Empty)
        });
    }

    fn recent_item(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [index] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let runtime = self.runtime();
        let list = runtime.app.recent_files.borrow();
        let path = usize::try_from(geometry::integer(index)?).ok().and_then(|number| list.paths.get(number.checked_sub(1)?));
        file(path.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?)
    }
}
