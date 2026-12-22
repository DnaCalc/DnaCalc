//! The workbook's document properties, as its file states them.

use calc_host::{DocumentProperties, HostState, PropertyKind};
use calc_skin::{CustomWorkbookProperty, Refusal, WorkbookProperties, WorkbookPropertyKind};

pub(crate) fn facts(host: &HostState) -> Result<WorkbookProperties, Refusal> {
    let DocumentProperties {
        title, subject, author, manager, company, category, keywords, description, status, last_modified_by, created,
        modified, last_printed, application, custom,
    } = host.loaded().document_properties()
        .map_err(|error| crate::invalid(format!("The file's properties cannot be read: {error}")))?;
    let custom = custom.into_iter().map(|property| CustomWorkbookProperty {
        name: property.name,
        kind: match property.kind {
            PropertyKind::Text => WorkbookPropertyKind::Text,
            PropertyKind::Number => WorkbookPropertyKind::Number,
            PropertyKind::Date => WorkbookPropertyKind::Date,
            PropertyKind::YesNo => WorkbookPropertyKind::YesNo,
        },
        value: property.value,
    }).collect();
    Ok(WorkbookProperties {
        title, subject, author, manager, company, category, tags: keywords, comments: description, status,
        last_modified_by, created, modified, last_printed, program: application, custom,
    })
}
