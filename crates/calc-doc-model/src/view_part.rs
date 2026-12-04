//! Authored view metadata. Sheet identities are mapped to stable keys by the package codec.

use crate::SheetKey;
use calc_syntax::{AnchorId, DocId, NoteId};
use calc_value::GridArea;
use std::{collections::BTreeMap, sync::Arc};

pub const VIEW_PART_NAMESPACE: &str = "urn:dnacalc:views:v1";

/// A user-defined name or table an anchor follows by name (SKIN_ARCHITECTURE 12.2 step 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NamedTarget {
    /// A defined name: workbook scope, or the sheet it is local to.
    Name { scope: Option<SheetKey>, name: String },
    /// A table's display name.
    Table { name: String },
}

/// Where an anchor stands after a load or an edit (SKIN_ARCHITECTURE 12.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnchorResolution {
    /// The saved target holds: address matches its fingerprint, or the name, table or object exists.
    Bound,
    /// A file edited outside DNA Calc moved the content; the one matching location is shown and
    /// waits for a person to confirm it. `from` is the saved address.
    Relocated { from: GridArea },
    /// No live location: the saved content is gone or matches more than one place. The saved
    /// reference is retained for Rebind or Remove, never snapped to a guess.
    Orphan { saved: Option<GridArea> },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewAnchor {
    pub id: AnchorId,
    pub spill: bool,
    /// An orphan has no live location. It can be rebound by using the same ID in an edit.
    location: Option<GridArea>,
    object: Option<(SheetKey, String)>,
    named: Option<NamedTarget>,
    /// Set while `location` is a relocation nobody confirmed: the address the file saved.
    relocated_from: Option<GridArea>,
    /// An orphan's saved address (unchanged by the reconciliation that orphaned it).
    saved: Option<GridArea>,
}

impl ViewAnchor {
    pub fn cells(id: AnchorId, area: GridArea) -> Self {
        Self {
            id,
            spill: false,
            location: Some(area),
            object: None,
            named: None,
            relocated_from: None,
            saved: None,
        }
    }

    pub fn spill(id: AnchorId, at: calc_value::CellKey) -> Self {
        Self {
            id,
            spill: true,
            location: Some(GridArea::cell(at)),
            object: None,
            named: None,
            relocated_from: None,
            saved: None,
        }
    }

    pub fn orphan(id: AnchorId, spill: bool) -> Self {
        Self {
            id,
            spill,
            location: None,
            object: None,
            named: None,
            relocated_from: None,
            saved: None,
        }
    }

    pub fn object(id: AnchorId, sheet: SheetKey, name: String) -> Self {
        Self {
            id,
            spill: false,
            location: None,
            object: Some((sheet, name)),
            named: None,
            relocated_from: None,
            saved: None,
        }
    }

    /// An anchor on a user-defined name or table; it has no cell location of its own.
    pub fn named(id: AnchorId, target: NamedTarget) -> Self {
        Self {
            id,
            spill: false,
            location: None,
            object: None,
            named: Some(target),
            relocated_from: None,
            saved: None,
        }
    }

    /// An anchor that lost its location but keeps the address the file saved.
    pub fn orphan_saved(id: AnchorId, spill: bool, saved: GridArea) -> Self {
        Self {
            saved: Some(saved),
            ..Self::orphan(id, spill)
        }
    }

    /// This anchor's content was found at one other place, `area`, after an outside edit:
    /// it points there and is marked for confirmation.
    pub fn relocated(&self, area: GridArea) -> Option<Self> {
        let from = self.location?;
        Some(Self {
            location: Some(area),
            relocated_from: Some(from),
            ..self.clone()
        })
    }

    /// `anchor` marked as a relocation from `from` (a stored mark read back from the part).
    pub fn from_relocation(anchor: Self, from: GridArea) -> Self {
        Self {
            relocated_from: Some(from),
            ..anchor
        }
    }

    /// The same anchor with its relocation confirmed.
    pub fn confirmed(&self) -> Self {
        Self {
            relocated_from: None,
            ..self.clone()
        }
    }

    pub fn named_target(&self) -> Option<&NamedTarget> {
        self.named.as_ref()
    }

    pub fn resolution(&self) -> AnchorResolution {
        match (self.location, self.relocated_from) {
            (Some(_), Some(from)) => AnchorResolution::Relocated { from },
            (None, _) if self.object.is_none() && self.named.is_none() => {
                AnchorResolution::Orphan { saved: self.saved }
            }
            _ => AnchorResolution::Bound,
        }
    }

    /// The address the file saved for an orphan.
    pub fn saved_area(&self) -> Option<GridArea> {
        self.saved
    }

    pub fn object_target(&self) -> Option<(SheetKey, &str)> {
        self.object.as_ref().map(|(sheet, name)| (*sheet, name.as_str()))
    }

    pub fn area(&self) -> Option<GridArea> {
        self.location
    }
}

/// A person's plain-text note follows its view anchor across structural edits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewNote {
    pub id: NoteId,
    pub anchor: AnchorId,
    pub text: String,
}

/// A declaration in the v1 view part. Coordinates belong in anchors, not in the JSON body.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewDocument {
    pub id: DocId,
    pub view: String,
    pub sheet: Option<SheetKey>,
    pub schema: u32,
    pub body: String,
}

/// A code-free workbook skin declaration in the v1 view part.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewSkin {
    pub id: String,
    pub body: String,
}

/// The number of agent events the v1 view part retains.
pub const TRAIL_LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewTrailOutcome {
    Accepted,
    Rejected,
    Undone,
}

/// A proposal unit's decision or undo, with targets as shown at the time of the action.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewTrailEvent {
    pub timestamp_millis: u64,
    pub agent: String,
    pub proposal: String,
    pub unit: String,
    pub intent: String,
    pub targets: Vec<String>,
    pub outcome: ViewTrailOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewTrail {
    pub enabled: bool,
    pub dropped: u64,
    events: Vec<ViewTrailEvent>,
}

impl Default for ViewTrail {
    fn default() -> Self {
        Self {
            enabled: true,
            dropped: 0,
            events: Vec::new(),
        }
    }
}

impl ViewTrail {
    pub fn from_data(enabled: bool, dropped: u64, events: Vec<ViewTrailEvent>) -> Self {
        let mut trail = Self {
            enabled,
            dropped,
            events,
        };
        trail.trim();
        trail
    }

    pub fn events(&self) -> &[ViewTrailEvent] {
        &self.events
    }

    pub fn record(&mut self, events: impl IntoIterator<Item = ViewTrailEvent>) {
        if self.enabled {
            self.events.extend(events);
            self.trim();
        }
    }

    fn trim(&mut self) {
        let evicted = self.events.len().saturating_sub(TRAIL_LIMIT);
        self.events.drain(..evicted);
        self.dropped = self.dropped.saturating_add(evicted as u64);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ViewPart {
    source: Option<Arc<[u8]>>,
    opaque: bool,
    preferred: Option<String>,
    skin: Option<ViewSkin>,
    trail: Option<ViewTrail>,
    anchors: BTreeMap<AnchorId, ViewAnchor>,
    notes: BTreeMap<NoteId, ViewNote>,
    documents: BTreeMap<DocId, ViewDocument>,
}

impl ViewPart {
    pub fn loaded(
        source: Vec<u8>,
        anchors: impl IntoIterator<Item = ViewAnchor>,
        notes: impl IntoIterator<Item = ViewNote>,
        documents: impl IntoIterator<Item = ViewDocument>,
    ) -> Self {
        Self {
            source: Some(source.into()),
            opaque: false,
            preferred: None,
            skin: None,
            trail: None,
            anchors: anchors
                .into_iter()
                .map(|anchor| (anchor.id, anchor))
                .collect(),
            notes: notes.into_iter().map(|note| (note.id, note)).collect(),
            documents: documents.into_iter().map(|doc| (doc.id, doc)).collect(),
        }
    }

    pub fn opaque(source: Vec<u8>) -> Self {
        Self {
            source: Some(source.into()),
            opaque: true,
            ..Self::default()
        }
    }

    pub fn is_opaque(&self) -> bool {
        self.opaque
    }

    pub fn source(&self) -> Option<&[u8]> {
        self.source.as_deref()
    }

    pub fn preferred(&self) -> Option<&str> {
        self.preferred.as_deref()
    }

    pub fn with_preferred(mut self, view: Option<String>) -> Self {
        self.preferred = view;
        self
    }

    /// The code-free skin declaration stored in the v1 custom XML part.
    pub fn skin(&self) -> Option<&ViewSkin> {
        self.skin.as_ref()
    }

    pub fn with_skin(mut self, skin: Option<ViewSkin>) -> Self {
        self.skin = skin;
        self
    }

    pub fn trail(&self) -> Option<&ViewTrail> {
        self.trail.as_ref()
    }

    pub fn with_trail(mut self, trail: Option<ViewTrail>) -> Self {
        self.trail = trail;
        self
    }

    /// Restore view preferences while retaining the current append-only agent records.
    pub fn retaining_trail_events(mut self, current: &Self) -> Self {
        if let Some(current) = current.trail() {
            let mut retained = current.clone();
            retained.enabled = self.trail().is_none_or(|trail| trail.enabled);
            self.trail = Some(retained);
        }
        self
    }

    pub fn anchor(&self, id: AnchorId) -> Option<&ViewAnchor> {
        self.anchors.get(&id)
    }

    pub fn anchors(&self) -> impl Iterator<Item = &ViewAnchor> {
        self.anchors.values()
    }

    pub fn with_anchor(mut self, anchor: ViewAnchor) -> Self {
        self.anchors.insert(anchor.id, anchor);
        self
    }

    pub fn without_anchor(mut self, id: AnchorId) -> Self {
        self.anchors.remove(&id);
        self
    }

    pub fn note(&self, id: NoteId) -> Option<&ViewNote> {
        self.notes.get(&id)
    }

    pub fn notes(&self) -> impl Iterator<Item = &ViewNote> {
        self.notes.values()
    }

    pub fn with_note(mut self, note: ViewNote) -> Self {
        self.notes.insert(note.id, note);
        self
    }

    pub fn without_note(mut self, id: NoteId) -> Self {
        self.notes.remove(&id);
        self
    }

    pub fn document(&self, id: DocId) -> Option<&ViewDocument> {
        self.documents.get(&id)
    }

    pub fn documents(&self) -> impl Iterator<Item = &ViewDocument> {
        self.documents.values()
    }

    pub fn with_document(mut self, doc: ViewDocument) -> Self {
        self.documents.insert(doc.id, doc);
        self
    }

    pub fn without_document(mut self, id: DocId) -> Self {
        self.documents.remove(&id);
        self
    }

    pub fn mapped(&self, mut map: impl FnMut(GridArea, bool) -> Option<GridArea>) -> Option<Self> {
        let mut next = None;
        for anchor in self.anchors() {
            if let Some(area) = anchor.location {
                let location = map(area, anchor.spill);
                if location != Some(area) {
                    let mapped = ViewAnchor {
                        location,
                        ..anchor.clone()
                    };
                    next.get_or_insert_with(|| self.clone())
                        .anchors
                        .insert(anchor.id, mapped);
                }
            }
        }
        next
    }
}
