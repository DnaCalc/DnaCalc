//! Members of everyday objects that macros read or set now and then (dc-3zb90), with the answers of Excel 16.0.20729: the
//! subject of a mail link, what a name can be to a workbook in a browser, a link's own kind.
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_object_model::ReportItem;

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// An address without its subject, and that. `None` for an address that writes to nobody.
fn mail_parts(address: &str) -> Option<(&str, &str)> {
    let mail = address.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:"));
    mail.then(|| {
        let lower = address.to_ascii_lowercase();
        ["?subject=", "&subject="].iter().find_map(|mark| lower.find(mark).map(|at| (&address[..at], &address[at + mark.len()..]))).unwrap_or((address, ""))
    })
}

impl WorkbookAutomation {
    pub(super) fn register_mail_links(handlers: &mut Handlers<Self>) {
        for kind in [Get, Put] {
            handlers.on("Hyperlink", "EmailSubject", kind, Self::email_subject);
        }
        handlers.on("Hyperlink", "Shape", Get, |m, t, c| {
            no_args(c)?;
            m.of_living(t, || Err(refused()))
        });
        // A browser can fill in the value of a name that stands for one cell.
        handlers.on("Name", "ValidWorkbookParameter", Get, |m, t, c| {
            no_args(c)?;
            let cell = m.invoke_named(t, "RefersToRange", Get, &[]).ok();
            let one = matches!(cell, Some(AutoValue::Object(ref cell)) if matches!(m.invoke_named(cell, "CountLarge", Get, &[])?, AutoValue::I4(1)));
            Ok(AutoValue::Bool(one))
        });
        // The kind of link to a file that is not linked: Excel answers #VALUE!.
        handlers.on("Workbook", "LinkInfo", Method, |m, t, c| {
            let ([name, _] | [name, _, _] | [name, _, _, _]) = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let name = name.as_text().ok_or_else(geometry::type_mismatch)?;
            let AutoValue::Array(links) = m.invoke_named(t, "LinkSources", Method, &[AutoValue::I4(1)])? else { return Ok(AutoValue::Error(2015)) };
            if links.values.iter().any(|link| link.as_text().is_some_and(|link| calc_value::workbook_names_equal(&link, &name))) {
                return Err(AutoError::not_modelled("Workbook.LinkInfo of a workbook that is linked", "dc-3zb90"));
            }
            Ok(AutoValue::Error(2015))
        });
        handlers.on("Shape", "HasSmartArt", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| {
                let ReportItem::Shape(id) = item else { return Ok(AutoValue::I4(0)) };
                let smart = Self::shape_of(session, sheet, *id)?.kept.as_deref() == Some("SmartArt");
                Ok(AutoValue::I4(if smart { -1 } else { 0 }))
            })
        });
    }

    /// `Hyperlink.EmailSubject`, which is part of the link's address.
    pub(super) fn email_subject(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let address = self.invoke_named(target, "Address", Get, &[])?.as_text().unwrap_or_default();
        let (person, subject) = mail_parts(&address).ok_or_else(|| AutoError::excel(440, "Automation error"))?;
        match call.args.as_slice() {
            [] if call.member.invoke == Get => Ok(AutoValue::text(subject)),
            [text] if call.member.invoke == Put => {
                let text = text.as_text().ok_or_else(geometry::type_mismatch)?;
                let address = if text.is_empty() { person.to_owned() } else { format!("{person}?subject={text}") };
                self.invoke_named(target, "Address", Put, &[AutoValue::text(&address)])
            }
            _ => Err(geometry::bad_count()),
        }
    }
}
