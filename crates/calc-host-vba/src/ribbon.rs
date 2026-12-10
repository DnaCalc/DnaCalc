//! Automation objects issued for workbook ribbon callbacks.
use crate::WorkbookEvents;
use calc_doc::RibbonDocument;
use calc_host::{HostSession, automation::WorkbookAutomation};
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, ObjectKey, ObjectModel, ObjectRef,
};
use std::{cell::Cell, rc::Rc};

pub(super) struct AddinRibbon {
    definition: RibbonDocument,
    model: Rc<RibbonUi>,
}

impl AddinRibbon {
    pub(super) fn new(
        definition: RibbonDocument,
        workbook: u64,
        automation: Rc<WorkbookAutomation>,
    ) -> Self {
        let interface = Descriptor::get().id("IRibbonUI").expect("Office IRibbonUI");
        let target = ObjectRef::new(interface, ObjectKey::Host(workbook));
        Self {
            definition,
            model: Rc::new(RibbonUi {
                automation,
                target,
                live: Cell::new(true),
            }),
        }
    }

    pub(super) fn initialize(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
    ) -> Result<(), String> {
        let Some(callback) = self
            .definition
            .root
            .attribute("onLoad")
            .filter(|name| !name.is_empty())
        else {
            return Ok(());
        };
        let model: Rc<dyn ObjectModel> = self.model.clone();
        events.run_ribbon_callback(session, callback, &model, self.model.target.clone())
    }
}

impl Drop for AddinRibbon {
    fn drop(&mut self) {
        self.model.live.set(false);
    }
}

struct RibbonUi {
    automation: Rc<WorkbookAutomation>,
    target: ObjectRef,
    live: Cell<bool>,
}

impl ObjectModel for RibbonUi {
    fn application(&self) -> ObjectRef {
        self.automation.application()
    }

    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if !self.live.get() || *target != self.target {
            return Err(AutoError::Disconnected);
        }
        Err(AutoError::not_modelled(
            format!("IRibbonUI.{}", call.member.name),
            "dc-y42xo",
        ))
    }

    fn record_refusal(&self, error: &AutoError) {
        self.automation.record_refusal(error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc::XmlPart;
    use calc_host::automation::HostRuntime;
    use calc_object_model::InvokeKind;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ribbon_ui_requires_a_live_issued_identity() {
        let part = XmlPart::from_bytes(
            "ribbon.xml",
            br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui"/>"#.to_vec(),
        );
        let runtime = HostRuntime::new();
        let host = Rc::new(crate::VbaAutomationHost::new(Default::default()));
        let automation = Rc::new(WorkbookAutomation::with_runtime(host, &runtime));
        let ribbon = AddinRibbon::new(RibbonDocument::parse(&part).unwrap(), 1, automation);
        let model = ribbon.model.clone();
        let interface = model.target.interface;
        let member = Descriptor::get()
            .member(interface, "Invalidate", InvokeKind::Method)
            .unwrap();
        let call = Call {
            interface,
            member,
            args: Vec::new(),
            lcid: 0,
        };
        let forged = ObjectRef::new(interface, ObjectKey::Host(2));
        assert!(matches!(
            model.invoke(&forged, &call),
            Err(AutoError::Disconnected)
        ));
        assert!(matches!(
            model.invoke(&model.target, &call),
            Err(AutoError::NotModelled { .. })
        ));
        drop(ribbon);
        assert!(matches!(
            model.invoke(&model.target, &call),
            Err(AutoError::Disconnected)
        ));
    }
}
