//! Insert and edit a worksheet cell's hyperlink in the shared Classic dialog frame.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::grid::Area;
use calc_skin::{Coverage, HyperlinkTarget, Interest, ModelChange, RawValue, Refusal, query};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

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
    begin,
    poll,
    end,
    enabled: |state, id| {
        !matches!(id, DISPLAY | INTERNAL_DISPLAY) || state.flag(LABEL_LOCKED) != Some(true)
    },
    shown: Family::always,
    changed,
    press: Family::unlinked,
    custom: Family::no_custom,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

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

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::Cells>>>);

fn begin(session: Session, target: &Target) {
    let interest = Interest::Areas(vec![Area(target.active, target.active)]);
    session
        .local::<Reading>()
        .0
        .set(Some(session.watch(query::Cells { interest })));
}

fn end(session: Session) {
    if let Some(watch) = session
        .local::<Reading>()
        .0
        .try_update(Option::take)
        .flatten()
    {
        session.unwatch(watch);
    }
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Reading>().0.get() else {
        return Live::Loading;
    };
    match session.read(watch) {
        Live::Ready(answer)
            if answer.stamp.workbook == target.workbook
                && answer.stamp.model == target.revision =>
        {
            if answer.coverage != Coverage::Complete {
                return Live::Refused(Refusal::Invalid {
                    reason: "Cannot read the linked cell.".into(),
                });
            }
            if let Some(cell) = answer
                .body
                .cells
                .iter()
                .find(|cell| cell.at == target.active)
            {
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
            }
            Live::Ready(())
        }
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
