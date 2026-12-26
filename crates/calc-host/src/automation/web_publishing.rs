//! Cells as web pages (dc-3zb90): `Workbook.PublishObjects`, which macros use to put a range in a mail, and the settings
//! of web pages. calc-page-export writes the page. Excel keeps published objects in the workbook's file; here they last
//! as long as the workbook is open.
use super::chart_parts::one;
use super::range_facts::RANGES;
use super::*;
use InvokeKind::{Get, Method, Put};
use crate::page_export::{WebPage, web_page_writer};
use calc_object_model::BookPart;

/// One `PublishObject`.
#[derive(Clone, Debug)]
pub(crate) struct Published {
    workbook: u64,
    /// `None` after its Delete.
    held: Option<Wanted>,
}

#[derive(Clone, Debug)]
struct Wanted {
    /// XlSourceType: a sheet 1, a print area 2, a filtered list 3, cells 4.
    source_type: i32,
    file: String,
    sheet: String,
    source: String,
    /// XlHtmlType, of which only 0, a page that stands still, is left in Excel.
    html_type: i32,
    id: String,
    number: u32,
    title: String,
}

fn failed(class: &str, member: &str) -> AutoError {
    AutoError::excel(1004, format!("{member} method of {class} class failed"))
}

fn text(value: &AutoValue) -> Result<String, AutoError> {
    value.as_text().ok_or_else(geometry::type_mismatch)
}

fn workbook_of(target: &ObjectRef) -> Result<u64, AutoError> {
    match target.key {
        ObjectKey::BookPart { workbook, .. } | ObjectKey::Workbook(workbook) => Ok(workbook),
        _ => Err(geometry::type_mismatch()),
    }
}

fn place(target: &ObjectRef) -> Result<usize, AutoError> {
    match target.key {
        ObjectKey::BookPart { part: BookPart::Published(at), .. } => Ok(at as usize),
        _ => Err(geometry::type_mismatch()),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_web_publishing(handlers: &mut Handlers<Self>) {
        for (member, part) in [("PublishObjects", BookPart::AllPublished), ("WebOptions", BookPart::WebOptions)] {
            // The two parts have no content of their own, so the closure can name them.
            let read: fn(&Self, &ObjectRef, &Call<'_>) -> Reply = match part {
                BookPart::AllPublished => |m, t, c| m.web_part(t, c, "PublishObjects", BookPart::AllPublished),
                _ => |m, t, c| m.web_part(t, c, "WebOptions", BookPart::WebOptions),
            };
            handlers.on("Workbook", member, Get, read);
        }
        handlers.on("Application", "DefaultWebOptions", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::Object(object("DefaultWebOptions", t.key.clone()))))
        });
        handlers.on("WebOptions", "FolderSuffix", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::text("_files")))
        });
        handlers.on("DefaultWebOptions", "FolderSuffix", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::text("_files")))
        });
        // The suffix is the one of this language anyway.
        handlers.on("WebOptions", "UseDefaultFolderSuffix", Method, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::Empty))
        });
        handlers.on("PublishObjects", "Add", Method, Self::add_published);
        handlers.on("PublishObjects", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.published_of(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            handlers.on("PublishObjects", member, Get, |m, t, c| {
                let all = m.published_of(t)?;
                let at = geometry::integer(one(c)?)?;
                let held = usize::try_from(at - 1).ok().and_then(|at| all.get(at)).ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
                Ok(published_object(workbook_of(t)?, *held))
            });
        }
        handlers.on("PublishObjects", "Delete", Method, |m, t, c| {
            no_args(c)?;
            for at in m.published_of(t)? {
                m.runtime().app.published.borrow_mut()[at].held = None;
            }
            Ok(AutoValue::Empty)
        });
        handlers.on("PublishObjects", "Publish", Method, |m, t, c| {
            no_args(c)?;
            m.published_of(t)?.into_iter().try_for_each(|at| m.publish(t, at, c))?;
            Ok(AutoValue::Empty)
        });
        handlers.on("PublishObject", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.wanted(t)?;
            m.runtime().app.published.borrow_mut()[place(t)?].held = None;
            Ok(AutoValue::Empty)
        });
        handlers.on("PublishObject", "Publish", Method, |m, t, c| {
            let create = match c.args.as_slice() {
                [] | [AutoValue::Missing] => false,
                [value] => geometry::boolean(value)?,
                _ => return Err(geometry::bad_count()),
            };
            let wanted = m.wanted(t)?;
            // Without Create the page of an existing file keeps its other parts, and this one takes its old place.
            if !create && m.host.workbook_files().is_some_and(|files| files.exists(&files.full_path(&wanted.file))) {
                return Err(AutoError::not_modelled("PublishObject.Publish into a page that exists, without Create:=True", RANGES));
            }
            m.publish(t, place(t)?, c)?;
            Ok(AutoValue::Empty)
        });
        for member in ["DivID", "Sheet", "SourceType", "Source", "HtmlType", "Title", "Filename", "AutoRepublish"] {
            handlers.on("PublishObject", member, Get, |m, t, c| {
                no_args(c)?;
                let wanted = m.wanted(t)?;
                Ok(match c.member.name.as_str() {
                    "DivID" => AutoValue::text(&wanted.id),
                    "Sheet" => AutoValue::text(&wanted.sheet),
                    "SourceType" => AutoValue::I4(wanted.source_type),
                    "Source" => AutoValue::text(&wanted.source),
                    "HtmlType" => AutoValue::I4(wanted.html_type),
                    "Title" => AutoValue::text(&wanted.title),
                    "Filename" => AutoValue::text(&wanted.file),
                    _ => AutoValue::Bool(false),
                })
            });
        }
        for member in ["HtmlType", "Title", "Filename", "AutoRepublish"] {
            handlers.on("PublishObject", member, Put, |m, t, c| {
                let value = one(c)?;
                let mut wanted = m.wanted(t)?;
                match c.member.name.as_str() {
                    "Title" => wanted.title = text(value)?,
                    "Filename" => wanted.file = text(value)?,
                    "HtmlType" if geometry::integer(value)? == 0 => {}
                    "AutoRepublish" if !geometry::boolean(value)? => {}
                    "HtmlType" => return Err(failed("PublishObject", "HtmlType")),
                    _ => return Err(AutoError::not_modelled("Publishing again each time the workbook is saved (PublishObject.AutoRepublish)", RANGES)),
                }
                m.runtime().app.published.borrow_mut()[place(t)?].held = Some(wanted);
                Ok(AutoValue::Empty)
            });
        }
    }

    fn web_part(&self, target: &ObjectRef, call: &Call<'_>, class: &'static str, part: BookPart) -> Reply {
        no_args(call)?;
        self.with_target(target, |_, meta| Ok(AutoValue::Object(object(class, ObjectKey::BookPart { workbook: meta.workbook, part: part.clone() }))))
    }

    fn sheet_named(&self, book: &ObjectRef, name: &str) -> Option<ObjectRef> {
        let AutoValue::Object(sheets) = self.invoke_named(book, "Worksheets", Get, &[]).ok()? else { return None };
        match self.invoke_named(&sheets, "Item", Get, &[AutoValue::text(name)]).ok()? {
            AutoValue::Object(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The places of the workbook's published objects: sheets before print areas, filters and cells, and those of a kind in
    /// the order in which they were added, as Excel counts them.
    fn published_of(&self, target: &ObjectRef) -> Result<Vec<usize>, AutoError> {
        let workbook = workbook_of(target)?;
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        let runtime = self.runtime();
        let all = runtime.app.published.borrow();
        let mut places: Vec<_> = all.iter().enumerate().filter(|(_, own)| own.workbook == workbook)
            .filter_map(|(at, own)| Some((own.held.as_ref()?.source_type, at))).collect();
        places.sort_unstable();
        Ok(places.into_iter().map(|(_, at)| at).collect())
    }

    fn wanted(&self, target: &ObjectRef) -> Result<Wanted, AutoError> {
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        let runtime = self.runtime();
        let all = runtime.app.published.borrow();
        all.get(place(target)?).and_then(|own| own.held.clone()).ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    /// `Add(SourceType, Filename, Sheet, Source, HtmlType, DivID, Title)`.
    fn add_published(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(2..=7).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let refused = || failed("PublishObjects", "Add");
        let given = |at: usize| call.args.get(at).filter(|value| !matches!(value, AutoValue::Missing | AutoValue::Empty));
        let words = |at: usize| given(at).map(text).transpose().map(Option::unwrap_or_default);
        let source_type = i32::try_from(geometry::integer(call.arg(0))?).ok().filter(|kind| (0..=7).contains(kind)).ok_or_else(refused)?;
        if let kind @ (0 | 5..=7) = source_type {
            let what = ["a whole workbook", "", "", "", "", "a chart", "a PivotTable", "a query's results"][kind as usize];
            return Err(AutoError::not_modelled(format!("PublishObjects.Add for {what}"), RANGES));
        }
        if given(4).map(geometry::integer).transpose()?.is_some_and(|kind| kind != 0) {
            return Err(refused());
        }
        let book = object("Workbook", ObjectKey::Workbook(workbook_of(target)?));
        let sheet = match words(2)? {
            name if name.is_empty() => {
                let AutoValue::Object(active) = self.invoke_named(&book, "ActiveSheet", Get, &[])? else { return Err(refused()) };
                text(&self.invoke_named(&active, "Name", Get, &[])?)?
            }
            name => name,
        };
        // Excel looks for the sheet, the cells and the folder at once.
        let missing = || AutoError::excel(1004, "Application-defined or object-defined error");
        let place = self.sheet_named(&book, &sheet).ok_or_else(missing)?;
        let source = words(3)?;
        if source_type == 4 {
            self.invoke_named(&place, "Range", Get, &[AutoValue::text(&source)]).map_err(|_| missing())?;
        }
        let file = words(1)?;
        if let Some(files) = self.host.workbook_files() {
            let path = files.full_path(&file);
            let folder = path.rfind(['/', '\\']).map_or("", |end| &path[..end]);
            if !folder.is_empty() && !files.exists(folder) {
                return Err(missing());
            }
        }
        let name = text(&self.invoke_named(&book, "Name", Get, &[])?)?;
        let runtime = self.runtime();
        let mut all = runtime.app.published.borrow_mut();
        // Excel puts a number of its own choice behind the name of the workbook.
        let number = 10_001 + (all.len() as u32 * 7_919) % 22_000;
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        let id = match words(5)? {
            id if id.is_empty() => format!("{}_{number}", stem.replace(|letter: char| !letter.is_alphanumeric(), "_")),
            id => id,
        };
        let wanted = Wanted { source_type, file, sheet, source, html_type: 0, id, number, title: words(6)? };
        let workbook = workbook_of(target)?;
        all.push(Published { workbook, held: Some(wanted) });
        Ok(published_object(workbook, all.len() - 1))
    }

    /// Writes the page of the published object at this place.
    fn publish(&self, target: &ObjectRef, at: usize, call: &Call<'_>) -> Result<(), AutoError> {
        let refused = || failed("PublishObject", "Publish");
        let wanted = self.runtime().app.published.borrow()[at].held.clone().ok_or_else(refused)?;
        let object_of = |value| match value {
            AutoValue::Object(object) => Ok(object),
            _ => Err(refused()),
        };
        let book = object("Workbook", ObjectKey::Workbook(workbook_of(target)?));
        let sheet = self.sheet_named(&book, &wanted.sheet).ok_or_else(refused)?;
        let range = match wanted.source_type {
            4 => self.invoke_named(&sheet, "Range", Get, &[AutoValue::text(&wanted.source)]).map_err(|_| refused())?,
            2 => {
                let AutoValue::Object(setup) = self.invoke_named(&sheet, "PageSetup", Get, &[])? else { return Err(refused()) };
                let area = text(&self.invoke_named(&setup, "PrintArea", Get, &[])?)?;
                self.invoke_named(&sheet, "Range", Get, &[AutoValue::text(&area)]).map_err(|_| refused())?
            }
            3 => {
                let filter = object_of(self.invoke_named(&sheet, "AutoFilter", Get, &[])?)?;
                self.invoke_named(&filter, "Range", Get, &[])?
            }
            _ => self.invoke_named(&sheet, "UsedRange", Get, &[])?,
        };
        let writer = web_page_writer().ok_or_else(|| AutoError::NotAvailableHere {
            capability: calc_object_model::descriptor::Need::Print,
            route: Some("dnacalc and the DNA Calc desktop app"),
            subject: call.label(),
        })?;
        let mut bytes = Vec::new();
        self.with_range(&object_of(range)?, |access, _, range, _| {
            let [cells] = range.areas() else { return Err(AutoError::not_modelled("Publishing several areas in one page", RANGES)) };
            let page = WebPage { cells: *cells, id: wanted.id.clone(), number: wanted.number, title: wanted.title.clone() };
            let session = Self::session_of(access, call)?;
            bytes = writer(session, &page).map_err(|why| AutoError::not_modelled(format!("PublishObject.Publish: {why}"), RANGES))?;
            Ok(AutoValue::Empty)
        })?;
        let path = self.host.workbook_files().map_or_else(|| wanted.file.clone(), |files| files.full_path(&wanted.file));
        self.host.write_file(&path, &bytes)
    }
}

fn published_object(workbook: u64, at: usize) -> AutoValue {
    AutoValue::Object(object("PublishObject", ObjectKey::BookPart { workbook, part: BookPart::Published(at as u32) }))
}
