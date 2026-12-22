//! Work a macro asks the page for: measuring text for `Range.AutoFit`, and printing (UI_PLAN U3.08, dc-rti9g).
//!
//! The part of the page that can do a job offers it while it is mounted. A job nobody offers is refused.

use crate::Session;
use calc_skin::{Capability, Refusal, Service, SurfaceAnswer, SurfaceId};
use leptos::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceKind {
    Fit,
    Print,
}

type Serve = Rc<dyn Fn(SurfaceId, Service)>;

struct Offers(StoredValue<Vec<(u64, ServiceKind, Serve)>, LocalStorage>);

impl Clone for Offers {
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for Offers {}

impl Default for Offers {
    fn default() -> Self {
        Self(StoredValue::new_local(Vec::new()))
    }
}

/// Do jobs of `kind` until the current owner goes away. `serve` answers the surface it is given, now or later.
pub fn offer(session: Session, kind: ServiceKind, serve: impl Fn(SurfaceId, Service) + 'static) {
    let offers = session.local::<Offers>().0;
    let ticket = offers.with_value(|offers| offers.last().map_or(0, |(ticket, ..)| ticket + 1));
    offers.update_value(|offers| offers.push((ticket, kind, Rc::new(serve))));
    on_cleanup(move || {
        offers.try_update_value(|offers| offers.retain(|(other, ..)| *other != ticket));
    });
}

/// Hand a job to the part of the page offering it last.
pub(crate) fn run(session: Session, id: SurfaceId, service: Service) {
    let (kind, capability) = match service {
        Service::MeasureText { .. } | Service::FitContents { .. } => (ServiceKind::Fit, Capability::Workbook),
        _ => (ServiceKind::Print, Capability::Printing),
    };
    let serve = session.local::<Offers>().0.with_value(|offers| {
        offers.iter().rev().find(|(_, offered, _)| *offered == kind).map(|(.., serve)| serve.clone())
    });
    match serve {
        Some(serve) => serve(id, service),
        None => answer(session, id, SurfaceAnswer::Refused(Refusal::NotAvailableHere { capability, route: None })),
    }
}

/// Answer job `id`. A job that has ended in the meantime needs no answer.
pub fn answer(session: Session, id: SurfaceId, answer: SurfaceAnswer) {
    session.answer_surface(id, answer, |_| {});
}
