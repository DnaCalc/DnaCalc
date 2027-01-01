//! `Application.AddIns` and `AddIns2` (dc-m990x): the add-ins that the program lists, those that a macro added, and in
//! `AddIns2` also every add-in workbook that is open. Excel 16.0.20729 answered on 25 Dec 2026 (EventQuestions, `ai_*`).
use super::*;
use InvokeKind::{Get, Method, Put};

const OWNER: &str = "dc-m990x";

/// An add-in as the program that runs this host lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownAddin {
    /// Its file in full.
    pub path: String,
    /// The name people see. `None` for the file's name without its extension.
    pub title: Option<String>,
    /// Whether it is loaded.
    pub loaded: bool,
}

/// The program's own list, asked for each time.
pub type AddinSource = Rc<dyn Fn() -> Vec<KnownAddin>>;

impl HostRuntime {
    /// Says where the add-ins come from that this program lists.
    pub fn set_addin_source(&self, source: AddinSource) {
        *self.app.addin_source.borrow_mut() = Some(source);
    }
}

struct Entry {
    path: String,
    title: Option<String>,
    installed: bool,
    /// The open workbook it is.
    book: Option<u64>,
    open: bool,
}

impl Entry {
    fn name(&self) -> &str {
        book_name(&self.path)
    }

    fn title(&self) -> &str {
        let name = self.name();
        self.title.as_deref().unwrap_or_else(|| name.rsplit_once('.').map_or(name, |(stem, _)| stem))
    }
}

fn title_of(properties: Result<calc_doc::DocumentProperties, calc_doc::PropertiesError>) -> Option<String> {
    properties.ok()?.title.filter(|title| !title.trim().is_empty())
}

/// The title that a workbook file states.
fn title_in(bytes: Vec<u8>) -> Option<String> {
    let document = calc_doc::open(std::sync::Arc::new(calc_doc::MemorySource::new(bytes)), &calc_doc::OpenPolicy::default()).ok()?;
    title_of(calc_doc::load(&document, &mut crate::value::IdAllocator::new()).ok()?.document_properties())
}

/// The kinds of add-in that are workbooks.
fn is_book(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, kind)| kind.eq_ignore_ascii_case("xlam") || kind.eq_ignore_ascii_case("xla"))
}

fn out_of_range() -> AutoError {
    AutoError::excel(9, "Subscript out of range")
}

impl WorkbookAutomation {
    pub(super) fn register_addin_list(handlers: &mut Handlers<Self>) {
        for list in ["AddIns", "AddIns2"] {
            handlers.on("Application", list, Get, move |m, t, c| {
                // `AddIns("Solver")` gives the add-in at once.
                let list = object(if c.member.name == "AddIns" { "AddIns" } else { "AddIns2" }, ObjectKey::Application);
                m.with_app_target(t, |_| if c.args.is_empty() { Ok(AutoValue::Object(list.clone())) } else { m.addin_item(&list, c) })
            });
            handlers.on(list, "Count", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(m.addins_of(t)?.len() as i32))
            });
            handlers.on(list, "Item", Get, Self::addin_item);
            handlers.on(list, "_Default", Get, Self::addin_item);
            handlers.on(list, "Add", Method, Self::addin_add);
        }
        // A program that hosts COM add-ins answers for them itself. Everywhere else there are none.
        handlers.on("Application", "COMAddIns", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::Object(object("COMAddIns", ObjectKey::Application))))
        });
        handlers.on("COMAddIns", "Count", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(0)));
        handlers.on("COMAddIns", "Update", Method, |_, _, c| no_args(c).map(|()| AutoValue::Empty));
        for kind in [Get, Method] {
            if Descriptor::get().id("COMAddIns").is_some_and(|id| Descriptor::get().member(id, "Item", kind).is_some()) {
                handlers.on("COMAddIns", "Item", kind, |_, _, _| Err(out_of_range()));
            }
        }
        for member in ["Name", "FullName", "Path", "Title", "Installed", "IsOpen", "progID", "CLSID"] {
            handlers.on("AddIn", member, Get, |m, t, c| {
                no_args(c)?;
                let entry = m.addin_of(t)?;
                Ok(match c.member.name.as_str() {
                    "Installed" => AutoValue::Bool(entry.installed),
                    "IsOpen" => AutoValue::Bool(entry.open),
                    text => AutoValue::text(match text {
                        "Name" => entry.name(),
                        "FullName" => &entry.path,
                        "Path" => entry.path.strip_suffix(entry.name()).unwrap_or_default().trim_end_matches(['\\', '/']),
                        "Title" => entry.title(),
                        // Those of an add-in that is an automation server.
                        _ => "",
                    }),
                })
            });
        }
        for member in ["Author", "Comments", "Keywords", "Subject"] {
            handlers.on("AddIn", member, Get, |_, _, c| {
                Err(AutoError::excel(1004, format!("Unable to get the {} property of the AddIn class", c.member.name)))
            });
        }
        handlers.on("AddIn", "Installed", Put, Self::addin_install);
        handlers.on("Application", "RegisterXLL", Method, Self::register_xll);
    }

    /// `Application.RegisterXLL(Filename)`: whether the XLL is loaded now. The program decides whether it may load, by the
    /// macro security of the add-in and not by that of the caller. A caller at Guarded does not come this far.
    fn register_xll(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [path] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        // Guarded code loads no native code, whatever the add-in's own level and whoever calls for it. The policy of the object
        // model does not know the level of a workbook's macros.
        if self.runtime().guarded_code_runs() {
            return Err(AutoError::PolicyDenied {
                capability: calc_object_model::descriptor::Capability::Ffi.key(), subject: call.label(), number: 70,
            });
        }
        let path = self.full_path(&path.as_text().ok_or_else(geometry::type_mismatch)?);
        let load = self.runtime().addin_loader()
            .ok_or_else(|| AutoError::not_modelled("Application.RegisterXLL in a program without the Add-ins window", "dc-3z08o"))?;
        load(&path).map(AutoValue::Bool).map_err(|why| AutoError::excel(1004, why))
    }

    /// The add-ins, those of the program first. `open` adds the add-in workbooks that are open without being listed.
    fn addins(&self, open: bool) -> Result<Vec<Entry>, AutoError> {
        let runtime = self.runtime();
        let source = runtime.app.addin_source.borrow().clone();
        let mut known: Vec<KnownAddin> = source.map(|source| source()).unwrap_or_default();
        for added in runtime.app.added_addins.borrow().iter() {
            if !known.iter().any(|addin| calc_value::workbook_names_equal(&addin.path, &added.path)) {
                known.push(added.clone());
            }
        }
        let books = self.open_books()?;
        let mut entries: Vec<Entry> = known.into_iter().map(|addin| {
            let book = books.iter().find(|book| calc_value::workbook_names_equal(&book.full_name, &addin.path)).map(|book| book.id);
            Entry { open: addin.loaded || book.is_some(), installed: addin.loaded, path: addin.path, title: addin.title, book }
        }).collect();
        if open {
            let listed: Vec<u64> = entries.iter().filter_map(|entry| entry.book).collect();
            entries.extend(books.into_iter().filter(|book| runtime.is_addin_file(book.id) && !listed.contains(&book.id)).map(|book| {
                let session = runtime.session_of(book.id);
                let title = session.and_then(|session| title_of(session.try_borrow().ok()?.host().document_properties()));
                Entry { path: book.full_name, title, installed: false, book: Some(book.id), open: true }
            }));
        }
        Ok(entries)
    }

    fn addins_of(&self, list: &ObjectRef) -> Result<Vec<Entry>, AutoError> {
        self.addins(ownership::class_name(list) == "AddIns2")
    }

    fn addin_of(&self, target: &ObjectRef) -> Result<Entry, AutoError> {
        let ObjectKey::AddIn(path) = &target.key else { return Err(geometry::type_mismatch()) };
        self.addins(true)?.into_iter().find(|entry| calc_value::workbook_names_equal(&entry.path, path))
            .ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    /// An add-in by its number or its title; its file's name finds nothing.
    fn addin_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [index] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let mut entries = self.addins_of(target)?;
        let at = match index.as_text() {
            Some(title) => entries.iter().position(|entry| calc_value::workbook_names_equal(entry.title(), &title)),
            None => usize::try_from(geometry::integer(index)?).ok().and_then(|number| number.checked_sub(1)),
        };
        let at = at.filter(|at| *at < entries.len()).ok_or_else(out_of_range)?;
        Ok(AutoValue::Object(object("AddIn", ObjectKey::AddIn(entries.swap_remove(at).path))))
    }

    /// `AddIns.Add(Filename, CopyFile)`: lists the add-in, and doesn't load it.
    fn addin_add(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(1..=2).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let failed = || AutoError::excel(1004, "Unable to get the Add property of the AddIns class");
        let path = self.full_path(&call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?);
        if !self.host.workbook_files().is_some_and(|files| files.exists(&path)) {
            return Err(failed());
        }
        if !self.addins(false)?.iter().any(|entry| calc_value::workbook_names_equal(&entry.path, &path)) {
            let title = is_book(&path).then(|| self.read_file(&path)?.ok()).flatten()
                .and_then(title_in);
            self.runtime().app.added_addins.borrow_mut().push(KnownAddin { path: path.clone(), title, loaded: false });
        }
        Ok(AutoValue::Object(object("AddIn", ObjectKey::AddIn(path))))
    }

    /// `AddIn.Installed = True` opens an add-in workbook and runs its `Auto_Open`; `False` runs `Auto_Close` and closes it.
    fn addin_install(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [on] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let on = geometry::boolean(on)?;
        let entry = self.addin_of(target)?;
        if entry.installed == on {
            return Ok(AutoValue::Empty);
        }
        let runtime = self.runtime();
        let added = |entry: &Entry| runtime.app.added_addins.borrow().iter()
            .position(|addin| calc_value::workbook_names_equal(&addin.path, &entry.path));
        if !is_book(&entry.path) || added(&entry).is_none() {
            return Err(AutoError::not_modelled("AddIn.Installed of an add-in that the Add-ins window loads", OWNER));
        }
        if on {
            if entry.book.is_none() {
                let books = object("Workbooks", ObjectKey::Workbooks);
                let AutoValue::Object(book) = self.invoke_named(&books, "Open", Method, &[AutoValue::text(&entry.path)])? else {
                    return Err(geometry::type_mismatch());
                };
                self.invoke_named(&book, "RunAutoMacros", Method, &[AutoValue::I4(1)])?;
            }
        } else if let Some(book) = entry.book {
            let book = object("Workbook", ObjectKey::Workbook(book));
            self.invoke_named(&book, "RunAutoMacros", Method, &[AutoValue::I4(2)])?;
            self.invoke_named(&book, "Close", Method, &[AutoValue::Bool(false)])?;
        }
        if let Some(at) = added(&entry) {
            runtime.app.added_addins.borrow_mut()[at].loaded = on;
        }
        Ok(AutoValue::Empty)
    }
}
