//! Insert and edit a worksheet cell's hyperlink in the shared Classic dialog frame.

use crate::dialog::piece::{self, Piece};
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::grid::Area;
use calc_skin::{HyperlinkTarget, ModelChange, RawValue};

pub const OPEN: &str = "classic.hyperlink";

const DISPLAY: FieldId = "hyperlink.display";
const INTERNAL_DISPLAY: FieldId = "hyperlink.internal-display";
const ADDRESS: FieldId = "hyperlink.address";
const LOCATION: FieldId = "hyperlink.location";
const TOOLTIP: FieldId = "hyperlink.tooltip";
const INTERNAL_TOOLTIP: FieldId = "hyperlink.internal-tooltip";
const LABEL_LOCKED: FieldId = "hyperlink.label-locked";
const OPENED_TAB: FieldId = "hyperlink.opened-tab";

pub static FAMILY: Family = Family {
    id: "hyperlink",
    command: OPEN,
    label: "Insert/Edit Hyperlink",
    chords: &["Ctrl+K"],
    when: "mode:ready && writable",
    target,
    spec,
    begin: super::cell_read::begin,
    poll,
    end: super::cell_read::end,
    enabled: |state, id| {
        !matches!(id, DISPLAY | INTERNAL_DISPLAY) || state.flag(LABEL_LOCKED) != Some(true)
    },
    shown: Family::always,
    changed,
    press: Family::unlinked,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

/// A workbook-local hyperlink destination. The sheet name is quoted using
/// the same rules as Define Name. No file path or cloud address is published.
pub const LINK_TO_RANGE: &str = "grid.link-to-range";

pub fn range_link(session: Session, target: &Target) -> Result<String, &'static str> {
    let book = session.summary().ok_or("Open a workbook first.")?;
    if !book.name.contains('.') {
        return Err("Save the workbook before linking to a range.");
    }
    let [area] = target.areas.as_slice() else { return Err("Select one continuous range."); };
    let sheet = book.sheets.iter().find(|s| s.sheet == target.sheet).ok_or("Select a worksheet.")?;
    Ok(format!("#{}!{}", calc_skin::address::quoted_sheet(&sheet.name), super::absolute_area(*area)))
}

pub fn show_range_link(session: Session, target: Target) -> Result<(), String> {
    static RANGE: Family = Family {
        id: "link-to-range",
        command: LINK_TO_RANGE,
        label: "Link to this Range",
        chords: &[],
        target: Target::selection,
        spec: |_| Spec {
            id: "link-to-range",
            title: "Link to this Range",
            accept: "",
            tabs: vec![Tab {
                id: "range",
                label: "Range",
                fields: vec![Field::new("range.link", "Copy this link for use in this workbook", Kind::Own(&LINK))],
            }],
        },
        begin: Family::no_read,
        poll: |session, target, state| match range_link(session, target) {
            Ok(link) => {
                state.set_text("range.link", link);
                Live::Ready(())
            }
            Err(reason) => Live::Refused(calc_skin::Refusal::Invalid { reason: reason.into() }),
        },
        end: Family::no_end,
        enabled: Family::always,
        changed: Family::unlinked,
        commit: |_, _| Ok(Commit::Nothing),
        ..FAMILY
    };
    crate::dialog::open_with_target(session, &RANGE, || Ok(target))
}

/// The link, which can be copied but not changed.
static LINK: Own = Own::drawn(|session| {
    let mut piece = Piece::default();
    let link = piece.put("link", dna_forms::Kind::Text { lines: false, secret: false, locked: true, most: 0 }, 0., 0., 220., piece::BOX);
    link.value = dna_forms::Value::Text(crate::dialog::read(session, |state| state.text("range.link").to_owned()).unwrap_or_default());
    link.marks = vec![("aria-label".into(), "Link to this Range".into()), ("readonly".into(), String::new())];
    piece
});

fn target(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas != [Area(target.active, target.active)] {
        return Err("Select one worksheet cell for the hyperlink.".into());
    }
    Ok(target)
}

fn spec(_: &Target) -> Spec {
    let tab = |id, label, display, tooltip, destination, caption| Tab {
        id,
        label,
        fields: vec![
            Field::new(
                display,
                "Text to &display",
                Kind::Edit { max_length: 32_767 },
            ),
            Field::new(destination, caption, Kind::Edit { max_length: 2_048 }),
            Field::new(tooltip, "&ScreenTip", Kind::Edit { max_length: 255 }),
        ],
    };
    Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "OK",
        tabs: vec![
            tab(
                "external",
                "Existing File or Web Page",
                DISPLAY,
                TOOLTIP,
                ADDRESS,
                "&Address",
            ),
            tab(
                "internal",
                "Place in This Document",
                INTERNAL_DISPLAY,
                INTERNAL_TOOLTIP,
                LOCATION,
                "Cell &reference or name",
            ),
        ],
    }
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    match super::cell_read::read(session, target) {
        Live::Ready(Some(cell)) => {
            let text = match &cell.shown.value {
                RawValue::Text(units) if !cell.showable_formula => {
                    String::from_utf16_lossy(units)
                }
                _ => cell.text.clone(),
            };
            state.set_text(DISPLAY, text.clone());
            state.set_text(INTERNAL_DISPLAY, text);
            state.set_flag(
                LABEL_LOCKED,
                cell.showable_formula
                    || !matches!(cell.shown.value, RawValue::Text(_) | RawValue::Blank),
            );
            if let Some(link) = &cell.hyperlink {
                match &link.target {
                    HyperlinkTarget::Internal(location) => {
                        state.tab = 1;
                        state.set_choice(OPENED_TAB, "internal");
                        state.set_text(LOCATION, location);
                    }
                    HyperlinkTarget::External { address, location } => {
                        state.tab = 0;
                        state.set_choice(OPENED_TAB, "external");
                        let value = location.as_ref().map_or_else(
                            || address.clone(),
                            |location| {
                                format!(
                                    "{}#{location}",
                                    address.split('#').next().unwrap_or(address)
                                )
                            },
                        );
                        state.set_text(ADDRESS, value);
                    }
                }
                let tooltip = link.tooltip.as_deref().unwrap_or_default();
                state.set_text(TOOLTIP, tooltip);
                state.set_text(INTERNAL_TOOLTIP, tooltip);
            }
            Live::Ready(())
        }
        Live::Ready(None) => Live::Ready(()),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn changed(state: &mut State, field: FieldId) {
    let other = match field {
        DISPLAY => INTERNAL_DISPLAY,
        INTERNAL_DISPLAY => DISPLAY,
        TOOLTIP => INTERNAL_TOOLTIP,
        INTERNAL_TOOLTIP => TOOLTIP,
        _ => return,
    };
    state.set_text(other, state.text(field).to_owned());
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let tab = state.spec.tabs[state.tab].id;
    let destination = if tab == "internal" { LOCATION } else { ADDRESS };
    if state.choice(OPENED_TAB) == Some(tab)
        && !state.changed(destination)
        && !state.changed(DISPLAY)
        && !state.changed(TOOLTIP)
    {
        return Ok(Commit::Nothing);
    }
    let link = if tab == "internal" {
        let address = state.text(LOCATION).trim();
        if address.is_empty() {
            return Err("Enter a cell reference or a defined name.".into());
        }
        HyperlinkTarget::Internal(address.into())
    } else {
        let address = state.text(ADDRESS).trim();
        if address.is_empty() {
            return Err("Enter a hyperlink address.".into());
        }
        HyperlinkTarget::External {
            address: address.into(),
            location: None,
        }
    };
    let display = state
        .changed(DISPLAY)
        .then(|| state.text(DISPLAY).to_owned());
    let tooltip = state.text(TOOLTIP);
    Ok(Commit::Edit(target.batch(
        "Hyperlink",
        ModelChange::SetCellHyperlink {
            at: target.active,
            target: link,
            display,
            tooltip: (!tooltip.is_empty()).then(|| tooltip.to_owned()),
        },
    )))
}
