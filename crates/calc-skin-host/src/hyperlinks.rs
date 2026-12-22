//! Prepare a worksheet cell's hyperlink and optional literal display text as one edit.

use crate::{State, batch, invalid, query};
use calc_doc_model::{CellInput, CellText, ReviewLink};
use calc_host::CellEdit;
use calc_host::value::{CellKey, ExcelText, GridArea};
use calc_skin::{HyperlinkTarget, Notation, Refusal, SourceRef, grid::Key};

pub(crate) fn prepare(
    state: &State,
    at: CellKey,
    target: &HyperlinkTarget,
    display: Option<&str>,
    tooltip: Option<&str>,
) -> Result<Vec<CellEdit>, Refusal> {
    batch::rules(&state.session(), at)?;
    let held = state.session(); let host = held.host();
    let area = GridArea::cell(at);
    batch::allowed(host, area, calc_host::ProtectedEdit::Links)?;
    let mut links = host.model().definitions().review_links(at.sheet()).to_vec();
    let mut matching = links
        .iter()
        .enumerate()
        .filter(|(_, link)| link.area.contains(at));
    let existing = matching.next();
    if existing.is_some_and(|(_, link)| link.area != area) || matching.next().is_some() {
        return Err(Refusal::NotModelled {
            owner: "dc-s2xup".into(),
            what: "Editing a hyperlink shared by multiple cells or overlapping links".into(),
        });
    }

    let (target, location) = match target {
        HyperlinkTarget::Internal(address) => {
            let mut book = query::address_book(state);
            book.active = Some(Key::of(at));
            let source = SourceRef::parse(address.trim_start_matches('#'), Notation::A1, &book)
                .map_err(|_| {
                    invalid("Choose a cell reference or defined name in this workbook.")
                })?;
            if !matches!(&source, SourceRef::Cells { .. } | SourceRef::Name { .. }) {
                return Err(invalid(
                    "Choose a cell reference or defined name in this workbook.",
                ));
            }
            let location = source
                .display(&book)
                .ok_or_else(|| invalid("The hyperlink location is unavailable."))?;
            (None, Some(location))
        }
        HyperlinkTarget::External { address, location } => {
            let address = address.trim();
            if address.is_empty() || address.chars().any(char::is_control) {
                return Err(invalid("Enter a valid hyperlink address."));
            }
            (Some(address.to_owned()), location.clone())
        }
    };
    let tooltip = tooltip.filter(|value| !value.is_empty()).map(str::to_owned);
    let entry = host.model().cell(at);
    let text = match (entry, display) {
        (None | Some(CellInput::Text(_)), Some(text)) if !text.is_empty() => Some(text),
        (None, _) => target.as_deref().or(location.as_deref()),
        (Some(CellInput::Text(_)), _) | (_, None) => None,
        (_, Some(_)) => return Err(invalid("The current cell value supplies the display text.")),
    };
    let mut edits = Vec::new();
    if let Some(text) = text {
        let text = CellText::new(ExcelText::from_interop_assignment(text))
            .ok_or_else(|| invalid("The hyperlink display text is too long."))?;
        if entry != Some(&CellInput::Text(text.clone())) {
            edits.extend(
                state
                    .session()
                    .prepare_literal_entries(at, CellInput::Text(text), &[area])
                    .map_err(|error| match error {
                        calc_host::IntentError::Validation(failure) => Refusal::Validation {
                            target: batch::source_area(area),
                            reason: failure.to_string(),
                        },
                        other => batch::refusal(other),
                    })?,
            );
        }
    }
    let display = text
        .map(str::to_owned)
        .or_else(|| existing.and_then(|(_, link)| link.display.clone()));
    let link = ReviewLink {
        area,
        source: None,
        target,
        location,
        display,
        tooltip,
    };
    if let Some((index, previous)) = existing {
        if previous.target == link.target
            && previous.location == link.location
            && previous.display == link.display
            && previous.tooltip == link.tooltip
        {
            return Ok(edits);
        }
        links[index] = link;
    } else {
        links.push(link);
    }
    edits.push(CellEdit::ReviewLinks {
        sheet: at.sheet(),
        links,
    });
    Ok(edits)
}
