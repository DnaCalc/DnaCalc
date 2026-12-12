//! Pace picture reads on the shared workbook transport. A view can draw many
//! pictures at once, but it should use only a few of the transport's slots.

use super::{Controller, Request};
use dna_calc_model::TransportAnswer;
use leptos::prelude::*;
use std::collections::BTreeMap;

const MAX_IN_FLIGHT: usize = 8;

struct PictureRequest {
    request: Request,
    answer: TransportAnswer,
    generation: u64,
    view: StoredValue<()>,
}

#[derive(Default)]
pub(super) struct PictureRequests {
    waiting: BTreeMap<u64, PictureRequest>,
    next_id: u64,
    in_flight: usize,
    pumping: bool,
}

impl Controller {
    /// Ask for one picture on behalf of the current view. Cleaning up that view
    /// removes unsent work and prevents a late reply from touching its signals.
    pub(crate) fn request_picture(&self, request: Request, answer: TransportAnswer) {
        let view = StoredValue::new(());
        let generation = self.generation.get_untracked();
        let queue = self.pictures;
        let id = queue.try_update_value(|queue| {
            let id = queue.next_id;
            queue.next_id = id
                .checked_add(1)
                .expect("Picture request identities exhausted");
            queue.waiting.insert(
                id,
                PictureRequest {
                    request,
                    answer,
                    generation,
                    view,
                },
            );
            id
        });
        if let Some(id) = id {
            on_cleanup(move || {
                queue.try_update_value(|queue| queue.waiting.remove(&id));
            });
            self.pump_pictures();
        }
    }

    fn pump_pictures(&self) {
        let queue = self.pictures;
        // An in-process transport can reply inline while this loop is still running.
        if queue.try_update_value(|queue| std::mem::replace(&mut queue.pumping, true))
            != Some(false)
        {
            return;
        }
        let controller = *self;
        while let Some(picture) = queue
            .try_update_value(|queue| {
                if queue.in_flight == MAX_IN_FLIGHT {
                    return None;
                }
                queue.waiting.pop_first().map(|(_, picture)| picture)
            })
            .flatten()
        {
            let PictureRequest {
                request,
                answer,
                generation,
                view,
            } = picture;
            if self.generation.try_get_untracked() != Some(generation)
                || view.try_with_value(|_| ()).is_none()
            {
                continue;
            }
            queue.update_value(|queue| queue.in_flight += 1);
            self.call(request, None, move |reply, bytes| {
                queue.try_update_value(|queue| queue.in_flight -= 1);
                if controller.generation.try_get_untracked() == Some(generation)
                    && view.try_with_value(|_| ()).is_some()
                {
                    answer(reply, bytes);
                }
                controller.pump_pictures();
            });
        }
        queue.try_update_value(|queue| queue.pumping = false);
    }
}
