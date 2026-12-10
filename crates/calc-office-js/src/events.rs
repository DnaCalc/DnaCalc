//! Workbook event projection for a scoped Office.js connection.

use crate::wire::{Event, FromServer, WorksheetEvent, WorksheetEventKind, text_to_wire};
use calc_object_model::geometry::type_mismatch;
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, EventSource, InvokeKind, ObjectKey, ObjectModel,
    ObjectRef,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, btree_map::Entry};
use std::rc::Weak;

/// Snapshots worksheet events on the owning thread. The connection drains the packets after
/// the current host operation returns, so no JavaScript listener runs from the observer.
pub struct OfficeEventBuffer {
    model: Weak<dyn ObjectModel>,
    workbook: u64,
    pending: RefCell<Vec<FromServer>>,
    subscriptions: Option<RefCell<BTreeMap<u64, ([u32; 2], WorksheetEventKind)>>>,
}

impl OfficeEventBuffer {
    /// Bind notifications to the granted workbook identity. The buffer borrows the model's lifetime.
    pub fn new(model: Weak<dyn ObjectModel>, workbook: u64) -> Self {
        Self {
            model,
            workbook,
            pending: RefCell::new(Vec::new()),
            subscriptions: None,
        }
    }

    /// Limit delivery to the worksheet subscriptions registered by this connection's batches.
    pub fn with_subscriptions(mut self) -> Self {
        self.subscriptions = Some(RefCell::new(BTreeMap::new()));
        self
    }

    pub(crate) fn subscribe(&self, id: u64, sheet: [u32; 2], kind: WorksheetEventKind) -> bool {
        if let Some(subscriptions) = &self.subscriptions
            && let Entry::Vacant(slot) = subscriptions.borrow_mut().entry(id)
        {
            slot.insert((sheet, kind));
            return true;
        }
        false
    }

    pub(crate) fn unsubscribe(&self, id: u64) {
        if let Some(subscriptions) = &self.subscriptions {
            subscriptions.borrow_mut().remove(&id);
        }
    }

    /// Take pending notifications in the order the host raised them.
    pub fn drain(&self) -> Vec<FromServer> {
        std::mem::take(&mut *self.pending.borrow_mut())
    }

    fn worksheet_event(
        &self,
        model: &dyn ObjectModel,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
    ) -> Result<Option<Event>, AutoError> {
        let ObjectKey::Worksheet { workbook, sheet } = &source.key else {
            return Ok(None);
        };
        // The observer also raises workbook and application copies of these notifications.
        if interface != "DocEvents" || *workbook != self.workbook {
            return Ok(None);
        }
        let worksheet = [sheet.slot(), sheet.generation()];
        let event_kind = match event {
            "Change" => WorksheetEventKind::Changed,
            "Calculate" => WorksheetEventKind::Calculated,
            _ => return Ok(None),
        };
        let subscriptions = if let Some(active) = &self.subscriptions {
            let matches: Vec<_> = active
                .borrow()
                .iter()
                .filter_map(|(&id, scope)| (*scope == (worksheet, event_kind)).then_some(id))
                .collect();
            if matches.is_empty() {
                return Ok(None);
            }
            matches
        } else {
            Vec::new()
        };
        let kind = match (event, args) {
            ("Change", [AutoValue::Object(range)]) => {
                let member = Descriptor::get()
                    .member(range.interface, "Address", InvokeKind::Get)
                    .ok_or_else(type_mismatch)?;
                let AutoValue::Text(address) = model.invoke(
                    range,
                    &Call {
                        interface: range.interface,
                        member,
                        args: Vec::new(),
                        lcid: 0,
                    },
                )?
                else {
                    return Err(type_mismatch());
                };
                WorksheetEvent::Changed {
                    address: text_to_wire(&address),
                }
            }
            ("Calculate", []) => WorksheetEvent::Calculated,
            _ => return Err(type_mismatch()),
        };
        Ok(Some(Event::AutomationEvent {
            workbook: *workbook,
            worksheet,
            kind,
            subscriptions,
        }))
    }
}

impl EventSource for OfficeEventBuffer {
    fn raise(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
    ) -> Result<(), AutoError> {
        let Some(model) = self.model.upgrade() else {
            return Ok(());
        };
        let notification = self.worksheet_event(model.as_ref(), source, interface, event, args);
        // Event arguments own their acquisitions, including ignored events and failed snapshots.
        for value in args {
            if let AutoValue::Object(object) = value {
                model.released(object);
            }
        }
        let packet = match notification {
            Ok(None) => return Ok(()),
            Ok(Some(event)) => FromServer::Event(event),
            Err(error) => FromServer::Failed {
                id: None,
                message: error.description(),
            },
        };
        self.pending.borrow_mut().push(packet);
        Ok(())
    }
}
