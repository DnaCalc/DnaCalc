//! The places a person gave blocks, kept in the workbook as this view's own document. They are how the model is
//! drawn, never what it calculates; Excel keeps the document and doesn't show it.

use super::*;
use crate::studio::Studio;
use calc_skin::{Batch, Change, Coverage, DocId, PresentationChange, ViewId};
use std::collections::BTreeMap;
use std::num::NonZeroU128;

const SCHEMA: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct Places {
    #[serde(default)]
    places: BTreeMap<String, (f64, f64)>,
}

/// The document and its places. `None` when the workbook has none, or one of a later version.
fn kept(session: Session) -> Option<(DocId, BTreeMap<String, (f64, f64)>)> {
    let Live::Ready(part) = session.view_part() else { return None };
    let doc = part.body.documents.iter().find(|doc| doc.view.0 == ID && doc.schema == SCHEMA)?;
    Some((doc.id, serde_json::from_value::<Places>(doc.body.clone()).ok()?.places))
}

/// Shows the places of the workbook that is open, also after Undo.
pub(super) fn follow(session: Session, studio: Studio) {
    let kept = Memo::new(move |_| kept(session).map(|(_, places)| places).unwrap_or_default());
    Effect::new(move |_| {
        let places = kept.get();
        if studio.moved.with_untracked(|moved| *moved != places) {
            studio.moved.set(places);
        }
    });
}

/// Keeps the places as they are drawn now.
pub(super) fn keep(session: Session, studio: Studio) -> Result<(), String> {
    if !matches!(session.seam(), dna_kit::Seam::Idle) {
        return Err("Finish the change in progress first.".into());
    }
    let places = studio.moved.get_untracked();
    let Live::Ready(part) = session.view_part() else { return Err("The workbook is still being read.".into()) };
    if part.coverage != Coverage::Complete || part.body.opaque {
        return Err("This workbook's layouts were written by a later version, so the new places are not kept.".into());
    }
    let held = kept(session);
    let expect = part.stamp.view;
    let body = serde_json::to_value(Places { places }).map_err(|error| error.to_string())?;
    let change = match held {
        Some((doc, _)) => PresentationChange::PatchDoc { doc, expect_view_rev: expect, body },
        None => {
            let ids = part.body.documents.iter().map(|doc| doc.id.0.get()).chain(part.body.anchors.iter().map(|anchor| anchor.id.0.get()));
            let id = ids.max().unwrap_or(0).checked_add(1).and_then(NonZeroU128::new).ok_or("The workbook has no free number for a layout.")?;
            PresentationChange::CreateDoc { doc: DocId(id), expect_view_rev: Some(expect), view: ViewId(ID.into()), sheet: None, schema: SCHEMA, body }
        }
    };
    session.submit(Batch {
        id: String::new(),
        workbook: Some(part.stamp.workbook),
        base: Some(part.stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some("Move a block".into()),
        changes: vec![Change::Presentation(change)],
    });
    Ok(())
}
