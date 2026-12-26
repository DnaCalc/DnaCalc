//! The hyperlinks of drawing objects (dc-3zb90): `Shape.Hyperlink`, and what `Hyperlinks` holds beside the links of cells.
use super::chart_parts::one;
use super::report::{report, text_arg};
use super::*;
use crate::ShapeChange;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Shape, ShapeLink};
use calc_object_model::ReportItem;

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

impl WorkbookAutomation {
    pub(super) fn register_shape_links(handlers: &mut Handlers<Self>) {
        handlers.on("Shape", "Hyperlink", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let ReportItem::Shape(id) = item else { return Err(refused()) };
            m.shape_link(t, id)?.ok_or_else(refused)?;
            Ok(report(workbook, sheet, "Hyperlink", ReportItem::ShapeLink(id)))
        });
    }

    fn shape_link(&self, target: &ObjectRef, id: u32) -> Result<Option<ShapeLink>, AutoError> {
        self.read_host(target, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.link))
    }

    /// The links of the shapes of a sheet, for a `Hyperlinks` that is of a sheet.
    pub(super) fn linked_shapes(&self, target: &ObjectRef) -> Result<Vec<AutoValue>, AutoError> {
        if !matches!(target.key, ObjectKey::Report { item: ReportItem::Hyperlinks, .. }) {
            return Ok(Vec::new());
        }
        fn within(shapes: &[Shape], found: &mut Vec<u32>) {
            for shape in shapes {
                found.extend(shape.link.is_some().then_some(shape.id));
                within(&shape.children, found);
            }
        }
        let (workbook, sheet, _) = Self::report_key(target)?;
        let ids = self.read_host(target, |session, sheet, _| {
            let mut found = Vec::new();
            within(session.host().shapes(sheet), &mut found);
            Ok(found)
        })?;
        Ok(ids.into_iter().map(|id| report(workbook, sheet, "Hyperlink", ReportItem::ShapeLink(id))).collect())
    }

    /// `Hyperlinks.Add` with a shape as its anchor.
    pub(super) fn add_shape_link(&self, shape: &ObjectRef, call: &Call<'_>) -> Reply {
        let (workbook, sheet, item) = Self::report_key(shape)?;
        let ReportItem::Shape(id) = item else { return Err(geometry::type_mismatch()) };
        let (address, location, tip) = (Self::link_text(call.arg(1))?, Self::link_text(call.arg(2))?, Self::link_text(call.arg(3))?);
        let mut link = ShapeLink { address, location, tip };
        if let Some(inside) = link.address.as_deref().and_then(|address| address.strip_prefix('#')).map(str::to_owned) {
            (link.address, link.location) = (None, link.location.or(Some(inside)));
        }
        if link.address.is_none() && link.location.is_none() {
            return Err(refused());
        }
        self.shape_command(shape, call, ShapeChange::Link { id, link: Some(link) })?;
        Ok(report(workbook, sheet, "Hyperlink", ReportItem::ShapeLink(id)))
    }

    /// The members of the hyperlink of a shape. Who it belongs to is answered with that of other objects.
    pub(super) fn shape_link_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item: ReportItem::ShapeLink(id), .. } = target.key else { return None };
        if matches!(call.member.name.as_str(), "Application" | "Creator") {
            return None;
        }
        if call.member.name == "Parent" {
            let (workbook, sheet, _) = Self::report_key(target).ok()?;
            return Some(no_args(call).map(|()| report(workbook, sheet, "Shape", ReportItem::Shape(id))));
        }
        Some(self.shape_link_reply(target, call, id))
    }

    fn shape_link_reply(&self, target: &ObjectRef, call: &Call<'_>, id: u32) -> Reply {
        let held = self.shape_link(target, id)?.ok_or_else(|| AutoError::excel(424, "Object required"))?;
        let text = |text: &Option<String>| no_args(call).map(|()| AutoValue::text(text.as_deref().unwrap_or_default()));
        match (call.member.name.as_str(), call.member.invoke) {
            ("Address", Get) => text(&held.address),
            ("SubAddress", Get) => text(&held.location),
            ("ScreenTip", Get) => text(&held.tip),
            // msoHyperlinkShape
            ("Type", Get) => no_args(call).map(|()| AutoValue::I4(1)),
            // Where it leads, as for the link of a cell without a text (Excel 16.0.20729).
            ("Name", Get) => text(&held.location.clone().or_else(|| held.address.clone())),
            ("Shape", Get) => {
                no_args(call)?;
                let (workbook, sheet, _) = Self::report_key(target)?;
                Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id)))
            }
            ("EmailSubject", _) => self.email_subject(target, call),
            ("TextToDisplay", _) => Err(AutoError::excel(-2147467259, format!("Method '{}' of object 'Hyperlink' failed", call.member.name))),
            ("Range", _) => Err(refused()),
            ("Address" | "SubAddress" | "ScreenTip", Put) => {
                let text = Some(text_arg(one(call)?)?).filter(|text| !text.is_empty());
                let mut link = held;
                *(match call.member.name.as_str() {
                    "Address" => &mut link.address,
                    "SubAddress" => &mut link.location,
                    _ => &mut link.tip,
                }) = text;
                // A link that leads nowhere stays one.
                if link.address.is_none() && link.location.is_none() {
                    link.address = Some(String::new());
                }
                self.shape_command(target, call, ShapeChange::Link { id, link: Some(link) })
            }
            ("Delete", Method) => {
                no_args(call)?;
                self.shape_command(target, call, ShapeChange::Link { id, link: None })
            }
            ("Follow", Method) => {
                let AutoValue::Object(sheet) = self.sheet_parent(target, Self::report_key(target)?.1)? else { return Err(geometry::type_mismatch()) };
                let AutoValue::Object(book) = self.invoke_named(&sheet, "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
                self.follow(&book, held.address.as_deref().unwrap_or_default(), held.location.as_deref().unwrap_or_default())
            }
            _ => Err(AutoError::not_modelled(format!("{} of a shape", call.label()), "dc-3zb90")),
        }
    }
}
