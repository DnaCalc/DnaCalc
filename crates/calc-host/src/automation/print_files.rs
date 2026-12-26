//! `ExportAsFixedFormat`, and `PrintOut` and `PrintPreview` of more than a worksheet (dc-3zb90).
//!
//! A workbook gives its visible sheets, and the active sheet all sheets that are selected with it, as Excel does. The PDF
//! is written where the macro's other files are. A program that brings no fonts refuses it, and XPS is not written.
//! `OpenAfterPublish` opens nothing.
use super::*;
use crate::page_export::{PageExport, PagePart, page_exporter};
use crate::print_plan;
use InvokeKind::Method;
use calc_doc_model::SheetVisibility;

const OWNER: &str = "dc-3zb90";

fn given<'a>(call: &'a Call<'_>, at: usize) -> Option<&'a AutoValue> {
    call.args.get(at).filter(|value| !matches!(value, AutoValue::Missing | AutoValue::Empty))
}

/// The file's name with the extension of a PDF, which Excel adds where it is missing.
fn pdf_name(name: &str) -> String {
    match name.len().checked_sub(4).and_then(|at| name.get(at..)) {
        Some(end) if end.eq_ignore_ascii_case(".pdf") => name.to_owned(),
        _ => format!("{name}.pdf"),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_print_files(handlers: &mut Handlers<Self>) {
        for interface in ["Workbook", "Worksheet", "Range", "Chart"] {
            handlers.on(interface, "ExportAsFixedFormat", Method, Self::export_fixed);
        }
        for member in ["PrintOut", "PrintPreview"] {
            handlers.on("Workbook", member, Method, |m, t, c| {
                let sheets = m.visible_sheets(t)?;
                m.print_one_of(t, c, &sheets)
            });
            handlers.on("Sheets", member, Method, |m, t, c| {
                let mut sheets = Vec::new();
                m.with_target(t, |_, meta| {
                    sheets = m.listed(t, meta).iter().map(|sheet| sheet.id()).collect();
                    Ok(AutoValue::Empty)
                })?;
                m.print_one_of(t, c, &sheets)
            });
            handlers.on("Window", member, Method, |m, t, c| {
                let AutoValue::Object(selected) = m.invoke_named(t, "SelectedSheets", InvokeKind::Get, &[])? else { return Err(geometry::type_mismatch()) };
                m.invoke_named(&selected, &c.member.name, Method, &c.args)
            });
        }
    }

    fn visible_sheets(&self, target: &ObjectRef) -> Result<Vec<SheetId>, AutoError> {
        let mut sheets = Vec::new();
        self.with_target(target, |_, meta| {
            sheets = meta.model.sheets().iter()
                .filter(|sheet| sheet.visibility() == SheetVisibility::Visible && !meta.dialog_sheets.contains(&sheet.id()))
                .map(|sheet| sheet.id())
                .collect();
            Ok(AutoValue::Empty)
        })?;
        Ok(sheets)
    }

    /// Prints the one sheet that has something on it.
    fn print_one_of(&self, target: &ObjectRef, call: &Call<'_>, sheets: &[SheetId]) -> Reply {
        let mut wanted = Vec::new();
        let mut workbook = 0;
        self.with_target(target, |access, meta| {
            let session = Self::session_of(access, call)?;
            workbook = meta.workbook;
            // A sheet whose pages cannot be counted tells why when it prints.
            wanted = sheets.iter().copied().filter(|sheet| print_plan::page_count(session.host(), *sheet).is_ok_and(|pages| pages > 0)).collect();
            Ok(AutoValue::Empty)
        })?;
        match (wanted.as_slice(), sheets) {
            ([sheet], _) | ([], [sheet, ..]) => {
                self.invoke_named(&object("Worksheet", ObjectKey::Worksheet { workbook, sheet: *sheet }), &call.member.name, Method, &call.args)
            }
            _ => Err(AutoError::not_modelled(format!("{} of more than one sheet", call.label()), "dc-eqdas")),
        }
    }

    fn export_fixed(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 10 {
            return Err(geometry::bad_count());
        }
        match geometry::integer(call.arg(0))? {
            0 => {}
            1 => return Err(AutoError::not_modelled("ExportAsFixedFormat Type:=xlTypeXPS", OWNER)),
            _ => return Err(AutoError::excel(5, "Invalid procedure call or argument")),
        }
        let whole = |at: usize| given(call, at).map(geometry::integer).transpose()?.map(|page| {
            u32::try_from(page).ok().filter(|page| *page > 0).ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))
        }).transpose();
        let (first, last) = (whole(5)?, whole(6)?);
        let ignore = given(call, 4).map(geometry::boolean).transpose()?.unwrap_or(false);
        let file = match given(call, 1) {
            Some(AutoValue::Text(name)) => Some(name.to_string_lossy()),
            None => None,
            Some(_) => return Err(geometry::type_mismatch()),
        };
        let part = if ignore { PagePart::IgnoreArea } else { PagePart::Sheet };
        let mut book = String::new();
        self.with_target(target, |_, meta| {
            book = book_name(&self.book_full_name(&meta)).to_owned();
            Ok(AutoValue::Empty)
        })?;
        let sheets: Vec<(SheetId, PagePart)> = match &target.key {
            ObjectKey::Workbook(_) => self.visible_sheets(target)?.into_iter().map(|sheet| (sheet, part.clone())).collect(),
            ObjectKey::Worksheet { workbook, sheet } => {
                self.with_selected(*workbook, *sheet)?.into_iter().map(|sheet| (sheet, part.clone())).collect()
            }
            ObjectKey::Report { .. } => {
                let part = Self::chart_token(target)?;
                self.read_host(target, |session, sheet, _| {
                    let charts = session.host().model().definitions().charts(sheet);
                    let chart = charts.iter().find(|chart| chart.part == part).ok_or_else(|| AutoError::excel(424, "Object required"))?;
                    if crate::chart::is_chart_sheet(session.host(), sheet) {
                        return Ok(vec![(sheet, PagePart::Sheet)]);
                    }
                    Ok(vec![(sheet, PagePart::Object(crate::page_export::PagedObject::Chart(chart.name.clone())))])
                })?
            }
            _ => {
                let mut areas = Vec::new();
                self.with_range(target, |_, _, range, _| {
                    areas = range.areas().to_vec();
                    Ok(AutoValue::Empty)
                })?;
                let sheet = areas.first().ok_or_else(geometry::type_mismatch)?.sheet();
                vec![(sheet, PagePart::Areas(areas))]
            }
        };
        let exporter = page_exporter().ok_or_else(|| AutoError::NotAvailableHere {
            capability: calc_object_model::descriptor::Need::Print,
            route: Some("dnacalc and the DNA Calc desktop app"),
            subject: call.label(),
        })?;
        // Without a name Excel takes the workbook's, in its current folder.
        let stem = book.rsplit_once('.').map_or(book.as_str(), |(stem, _)| stem);
        let name = file.filter(|name| !name.is_empty()).map_or_else(|| format!("{stem}.pdf"), |name| pdf_name(&name));
        let path = self.host.workbook_files().map_or_else(|| name.clone(), |files| files.full_path(&name));
        let wanted = PageExport { title: book.clone(), sheets, first, last };
        let mut bytes = None;
        self.with_write(|session| {
            if session.automation_print_active() {
                return Err(AutoError::not_modelled("Printing from a BeforePrint handler", "dc-oxh8w.55"));
            }
            let cancelled = session.notify_before_automation_print();
            self.context_changed(session);
            if cancelled == Some(false) {
                bytes = Some(exporter(session, &wanted).map_err(|why| AutoError::excel(1004, format!("{}: {why}", call.label())))?);
            }
            Ok(AutoValue::Empty)
        })?;
        // A `BeforePrint` handler that cancels leaves no file, which Excel (16.0.20729) calls an error.
        let bytes = bytes.ok_or_else(|| {
            AutoError::excel(1004, "Document not saved. The document may be open, or an error may have been encountered when saving.")
        })?;
        self.host.write_file(&path, &bytes)?;
        Ok(AutoValue::Empty)
    }

    /// The sheet, with the others that are selected when it is the active one.
    fn with_selected(&self, workbook: u64, sheet: SheetId) -> Result<Vec<SheetId>, AutoError> {
        let book = object("Workbook", ObjectKey::Workbook(workbook));
        let active = self.invoke_named(&book, "ActiveSheet", InvokeKind::Get, &[])?;
        if !matches!(active, AutoValue::Object(ObjectRef { key: ObjectKey::Worksheet { sheet: active, .. }, .. }) if active == sheet) {
            return Ok(vec![sheet]);
        }
        let window = crate::runtime::window_table::WindowId { workbook, number: 1 };
        let model = &self.metadata()?.model;
        Ok(self.runtime().windows.selection_cell(window).borrow().selected_tabs(sheet, model))
    }
}
