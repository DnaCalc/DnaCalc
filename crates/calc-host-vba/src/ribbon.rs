//! Automation objects issued for workbook ribbon callbacks.
use crate::{ProcedureArg, ProcedureResult, WorkbookEvents};
use calc_doc::{LiveRibbon, RibbonAnswer, RibbonArgument, RibbonDocument, RibbonElement, RibbonInput, RibbonQuestion};
use calc_host::{HostSession, automation::WorkbookAutomation};
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectKey, ObjectModel, ObjectRef,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) struct AddinRibbon {
    initialized: Cell<bool>,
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
            initialized: Cell::new(false),
            model: Rc::new(RibbonUi {
                automation,
                target,
                live: Cell::new(true),
                controls: RefCell::default(),
                ribbon: LiveRibbon::new(definition),
            }),
        }
    }

    pub(super) fn initialize(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
    ) -> Result<(), String> {
        self.initialized.set(true);
        if let Some(callback) = self
            .model
            .ribbon
            .definition()
            .root
            .attribute("onLoad")
            .filter(|name| !name.is_empty())
        {
            let model: Rc<dyn ObjectModel> = self.model.clone();
            events.run_ribbon_callback(
                session,
                callback,
                &model,
                self.model.target.clone(),
                &[],
                false,
            )?;
        }
        Ok(())
    }

    /// Changes when the ribbon has to be shown anew.
    pub(super) fn revision(&self) -> u64 {
        self.model.ribbon.revision()
    }

    /// Before the menu `menu` opens. Whether the ribbon has to be shown anew for it.
    pub(super) fn opens(&self, shown: &RibbonDocument, menu: &str) -> bool {
        self.model.ribbon.opens(shown, menu)
    }

    pub(super) fn invoke(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
        id: &str,
        input: RibbonInput,
        in_table: bool,
    ) -> Result<(), String> {
        let (snapshot, _) = self
            .snapshot(events, session)
            .ok_or("The add-in's ribbon did not initialize")?;
        let element = named(&snapshot.root, id).ok_or("The ribbon control is unavailable")?;
        let saved = element.is_saved_toolbar_button();
        let handle = self.model.handle(id, element.attribute("tag").unwrap_or_default());
        let call = self.model.ribbon.used(&snapshot, id, input, in_table)?;
        let arguments: Vec<_> = call.arguments.into_iter().map(|argument| match argument {
            RibbonArgument::Bool(value) => ProcedureArg::Bool(value),
            RibbonArgument::Text(text) => ProcedureArg::Text(text),
            RibbonArgument::Number(number) => ProcedureArg::Number(number as f64),
        }).collect();
        let model: Rc<dyn ObjectModel> = self.model.clone();
        events.run_ribbon_callback(session, &call.callback, &model, handle, &arguments, saved)
    }

    pub(super) fn snapshot(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
    ) -> Option<(RibbonDocument, Vec<String>)> {
        self.initialized.get().then(|| self.model.ribbon.snapshot(&mut |question| self.ask(events, session, question)))
    }

    fn ask(&self, events: &WorkbookEvents, session: &mut HostSession, question: RibbonQuestion<'_>) -> RibbonAnswer {
        // A picture comes as an object that the page cannot draw, so none is asked for.
        if matches!(question.getter, "getImage" | "loadImage") {
            return Ok(None);
        }
        let model: Rc<dyn ObjectModel> = self.model.clone();
        let control = self.model.handle(question.id, question.tag);
        let argument = question.index.map(|index| ProcedureArg::Number(index as f64));
        events.run_ribbon_getter(session, question.callback, &model, control, argument.as_slice()).and_then(|value| match value {
            ProcedureResult::Empty => Ok(None),
            ProcedureResult::Text(text) => Ok(Some(text)),
            ProcedureResult::Bool(value) => Ok(Some(value.to_string())),
            ProcedureResult::Number(value) => Ok(Some(value.to_string())),
            ProcedureResult::Other(kind) => Err(format!("Ribbon property returned {kind}")),
        })
    }
}

fn named<'a>(element: &'a RibbonElement, id: &str) -> Option<&'a RibbonElement> {
    if element.id() == Some(id) {
        return Some(element);
    }
    element.children.iter().find_map(|child| named(child, id))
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
    /// The id and tag of each control that the add-in was given an object for. A menu can bring new ones at any time.
    controls: RefCell<Vec<(String, String)>>,
    ribbon: LiveRibbon,
}

impl RibbonUi {
    fn handle(&self, id: &str, tag: &str) -> ObjectRef {
        let mut controls = self.controls.borrow_mut();
        let index = controls.iter().position(|known| known.0 == id && known.1 == tag).unwrap_or_else(|| {
            controls.push((id.to_owned(), tag.to_owned()));
            controls.len() - 1
        });
        let interface = Descriptor::get().id("IRibbonControl").expect("Office IRibbonControl");
        ObjectRef::new(interface, ObjectKey::Host(index as u64 + 1))
    }
}

impl ObjectModel for RibbonUi {
    fn application(&self) -> ObjectRef {
        self.automation.application()
    }

    fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
        if !self.live.get() {
            return Err(AutoError::Disconnected);
        }
        if target.interface == self.target.interface {
            if *target != self.target {
                return Err(AutoError::Disconnected);
            }
            match call.member.name.as_str() {
                "Invalidate" => self.ribbon.invalidate(None),
                "InvalidateControl" => {
                    let id = call
                        .arg(0)
                        .as_text()
                        .ok_or_else(|| AutoError::excel(13, "Type mismatch"))?;
                    self.ribbon.invalidate(Some(&id));
                }
                name => {
                    return Err(AutoError::not_modelled(
                        format!("IRibbonUI.{name}"),
                        "dc-y42xo",
                    ));
                }
            }
            return Ok(AutoValue::Empty);
        }
        let descriptor = Descriptor::get();
        let interface = descriptor
            .id("IRibbonControl")
            .expect("Office IRibbonControl");
        if target.interface != interface {
            return self.automation.invoke(target, call);
        }
        let ObjectKey::Host(token) = target.key else {
            return Err(AutoError::Disconnected);
        };
        let (id, tag) = token
            .checked_sub(1)
            .and_then(|token| self.controls.borrow().get(token as usize).cloned())
            .ok_or(AutoError::Disconnected)?;
        match call.member.name.as_str() {
            "Id" => Ok(AutoValue::text(&id)),
            "Tag" => Ok(AutoValue::text(&tag)),
            "Context" => {
                let app = self.automation.application();
                let member = descriptor
                    .member(app.interface, "ActiveWindow", InvokeKind::Get)
                    .expect("Excel Application.ActiveWindow");
                self.automation.invoke(
                    &app,
                    &Call {
                        interface: app.interface,
                        member,
                        args: Vec::new(),
                        lcid: call.lcid,
                    },
                )
            }
            name => Err(AutoError::not_modelled(
                format!("IRibbonControl.{name}"),
                "dc-y42xo",
            )),
        }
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

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ribbon_ui_requires_a_live_issued_identity() {
        let part = XmlPart::from_bytes(
            "ribbon.xml",
            br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui"/>"#.to_vec(),
        );
        let runtime = HostRuntime::new();
        let host = Rc::new(crate::VbaAutomationHost::new(Default::default(), None, false));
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
            Ok(AutoValue::Empty)
        ));
        drop(ribbon);
        assert!(matches!(
            model.invoke(&model.target, &call),
            Err(AutoError::Disconnected)
        ));
    }
}
