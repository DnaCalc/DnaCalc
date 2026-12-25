//! Automation objects issued for workbook ribbon callbacks.
use crate::{ProcedureArg, ProcedureResult, WorkbookEvents};
use calc_doc::{RibbonDocument, RibbonElement, RibbonKind};
use calc_host::{HostSession, automation::WorkbookAutomation};
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectKey, ObjectModel, ObjectRef,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

/// Input supplied by the page for a ribbon control.
pub enum RibbonInput {
    /// Press a button or choose a menu item.
    Click,
    /// Set a checkbox or toggle's checked state.
    Toggle(bool),
    /// Submit the text of an edit box or combo box.
    Text(String),
    /// Choose a drop-down item by its displayed position.
    Select(usize),
}

pub(super) struct AddinRibbon {
    definition: RibbonDocument,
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
        let controls = ribbon_nodes(&definition.root)
            .filter_map(|element| {
                let id = element.id()?.to_owned();
                let tag = element.attribute("tag").unwrap_or_default().to_owned();
                Some((id, tag))
            })
            .collect::<BTreeMap<_, _>>();
        Self {
            definition,
            initialized: Cell::new(false),
            model: Rc::new(RibbonUi {
                automation,
                target,
                live: Cell::new(true),
                controls: controls.into_iter().collect(),
                properties: RefCell::new(BTreeMap::new()),
                values: RefCell::new(BTreeMap::new()),
                revision: Cell::new(0),
            }),
        }
    }

    pub(super) fn initialize(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
    ) -> Result<(), String> {
        if let Some(callback) = self
            .definition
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
        self.initialized.set(true);
        Ok(())
    }

    fn definition(&self) -> Option<&RibbonDocument> {
        self.initialized.get().then_some(&self.definition)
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
        let element =
            available_control(&snapshot.root, id, in_table).ok_or("The ribbon control is unavailable")?;
        let new_value = match &input {
            RibbonInput::Click => None,
            RibbonInput::Toggle(value) => Some(("pressed", value.to_string())),
            RibbonInput::Text(value) => Some(("text", value.clone())),
            RibbonInput::Select(index) => Some(("selectedItemIndex", index.to_string())),
        };
        use RibbonKind::*;
        let (attribute, args) = match (element.kind, input) {
            (Button, RibbonInput::Click) => ("onAction", vec![]),
            (ToggleButton | CheckBox, RibbonInput::Toggle(pressed)) => {
                ("onAction", vec![ProcedureArg::Bool(pressed)])
            }
            (ComboBox | EditBox, RibbonInput::Text(text)) => {
                ("onChange", vec![ProcedureArg::Text(text)])
            }
            (DropDown, RibbonInput::Select(index)) => {
                let item = element
                    .children_of(Item)
                    .nth(index)
                    .and_then(RibbonElement::id)
                    .ok_or("The ribbon choice is no longer available")?;
                (
                    "onAction",
                    vec![
                        ProcedureArg::Text(item.into()),
                        ProcedureArg::Number(index as f64),
                    ],
                )
            }
            _ => return Err("The input does not match the ribbon control".into()),
        };
        let callback = element
            .attribute(attribute)
            .ok_or("This ribbon control has no callback")?;
        let handle = self
            .handle(id)
            .ok_or("The workbook did not issue this ribbon control")?;
        let model: Rc<dyn ObjectModel> = self.model.clone();
        events.run_ribbon_callback(
            session, callback, &model, handle, &args, element.is_saved_toolbar_button(),
        )?;
        if let Some(value) = new_value {
            self.model.values.borrow_mut().insert(id.to_owned(), value);
        }
        Ok(())
    }

    fn handle(&self, id: &str) -> Option<ObjectRef> {
        let index = self.model.control_index(id)?;
        let interface = Descriptor::get()
            .id("IRibbonControl")
            .expect("Office IRibbonControl");
        Some(ObjectRef::new(interface, ObjectKey::Host(index as u64 + 1)))
    }
}

fn available_control<'a>(element: &'a RibbonElement, id: &str, in_table: bool) -> Option<&'a RibbonElement> {
    if element.kind == RibbonKind::TabSet && !(element.is_table_tab_set() && in_table) {
        return None;
    }
    if ["enabled", "visible"]
        .into_iter()
        .any(|name| matches!(element.attribute(name), Some("false" | "0")))
    {
        return None;
    }
    if element.id() == Some(id) {
        return Some(element);
    }
    element
        .children
        .iter()
        .find_map(|child| available_control(child, id, in_table))
}

fn ribbon_nodes(root: &RibbonElement) -> impl Iterator<Item = &RibbonElement> {
    let mut pending = vec![root];
    std::iter::from_fn(move || {
        let current = pending.pop()?;
        pending.extend(current.children.iter().rev());
        Some(current)
    })
}

impl Drop for AddinRibbon {
    fn drop(&mut self) {
        self.model.live.set(false);
    }
}

type GetterValue = Result<Option<String>, String>;
type GetterKey = (u64, &'static str, Option<usize>);

struct RibbonUi {
    automation: Rc<WorkbookAutomation>,
    target: ObjectRef,
    live: Cell<bool>,
    controls: Vec<(String, String)>,
    properties: RefCell<BTreeMap<GetterKey, GetterValue>>,
    values: RefCell<BTreeMap<String, (&'static str, String)>>,
    revision: Cell<u64>,
}

impl RibbonUi {
    fn control_index(&self, id: &str) -> Option<usize> {
        self.controls
            .binary_search_by(|(name, _)| name.as_str().cmp(id))
            .ok()
    }

    fn invalidate(&self, token: Option<u64>) {
        self.revision.set(self.revision.get().wrapping_add(1));
        self.properties
            .borrow_mut()
            .retain(|(control, _, _), _| token.is_some_and(|token| *control != token));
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
                "Invalidate" => self.invalidate(None),
                "InvalidateControl" => {
                    let id = call
                        .arg(0)
                        .as_text()
                        .ok_or_else(|| AutoError::excel(13, "Type mismatch"))?;
                    if let Some(index) = self.control_index(&id) {
                        self.invalidate(Some(index as u64 + 1));
                    }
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
            .and_then(|token| self.controls.get(token as usize))
            .ok_or(AutoError::Disconnected)?;
        match call.member.name.as_str() {
            "Id" => Ok(AutoValue::text(id)),
            "Tag" => Ok(AutoValue::text(tag)),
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

const GETTERS: &[(&str, &str)] = &[
    ("getLabel", "label"),
    ("getVisible", "visible"),
    ("getEnabled", "enabled"),
    ("getPressed", "pressed"),
    ("getText", "text"),
    ("getScreentip", "screentip"),
    ("getSelectedItemIndex", "selectedItemIndex"),
    ("getSize", "size"),
];

impl AddinRibbon {
    pub(super) fn snapshot(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
    ) -> Option<(RibbonDocument, Vec<String>)> {
        let mut document = self.definition()?.clone();
        let mut errors = Vec::new();
        self.project_element(events, session, &mut document.root, &mut errors);
        Some((document, errors))
    }

    fn project_element(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
        element: &mut RibbonElement,
        errors: &mut Vec<String>,
    ) {
        if let Some(id) = element.id().map(str::to_owned)
            && let Some(control) = self.handle(&id)
        {
            if let Some((name, value)) = self.model.values.borrow().get(&id) {
                element.set_attribute(name, value.clone());
            }
            for &(getter, attribute) in GETTERS {
                let Some(callback) = element.attribute(getter) else {
                    continue;
                };
                match self.get_property(events, session, &control, getter, callback, None) {
                    Ok(Some(value)) => element.set_attribute(attribute, value),
                    Ok(None) => {}
                    Err(error) => {
                        errors.push(format!("{id} {getter}: {error}"));
                        element.set_attribute("enabled", "false".into());
                    }
                }
            }
            if matches!(element.kind, RibbonKind::DropDown | RibbonKind::ComboBox)
                && !matches!(element.attribute("visible"), Some("false" | "0"))
                && let Err(error) = self.project_items(events, session, element, &control)
            {
                errors.push(format!("{id} items: {error}"));
                element.set_attribute("enabled", "false".into());
            }
        }
        if element
            .attribute("visible")
            .is_some_and(|visible| matches!(visible, "false" | "0"))
        {
            return;
        }
        for child in &mut element.children {
            if child.kind != RibbonKind::Item {
                self.project_element(events, session, child, errors);
            }
        }
    }

    fn project_items(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
        element: &mut RibbonElement,
        control: &ObjectRef,
    ) -> Result<(), String> {
        let Some(callback) = element.attribute("getItemCount") else {
            return Ok(());
        };
        let count = self.get_property(events, session, control, "getItemCount", callback, None)?
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&value| value <= 1000)
            .ok_or("getItemCount must return an integer from 0 to 1000")?;
        let mut items = Vec::with_capacity(count);
        for index in 0..count {
            let mut item_property = |name| -> Result<String, String> {
                let Some(callback) = element.attribute(name) else {
                    return Ok(String::new());
                };
                self.get_property(events, session, control, name, callback, Some(index))
                    .map(Option::unwrap_or_default)
                    .map_err(|error| format!("{name}({index}): {error}"))
            };
            let id = item_property("getItemID")?;
            let label = item_property("getItemLabel")?;
            items.push(RibbonElement::item(id, label));
        }
        element.children.retain(|child| child.kind != RibbonKind::Item);
        element.children.splice(..0, items);
        Ok(())
    }

    fn get_property(
        &self,
        events: &WorkbookEvents,
        session: &mut HostSession,
        control: &calc_object_model::ObjectRef,
        name: &'static str,
        callback: &str,
        index: Option<usize>,
    ) -> Result<Option<String>, String> {
        let ObjectKey::Host(token) = control.key else {
            return Err("The ribbon did not issue this control".into());
        };
        let key = (token, name, index);
        if let Some(value) = self.model.properties.borrow().get(&key).cloned() {
            return value;
        }
        let revision = self.model.revision.get();
        let model: Rc<dyn ObjectModel> = self.model.clone();
        let argument = index.map(|index| ProcedureArg::Number(index as f64));
        let value = events
            .run_ribbon_getter(session, callback, &model, control.clone(), argument.as_slice())
            .and_then(|value| match value {
                ProcedureResult::Empty => Ok(None),
                ProcedureResult::Text(text) => Ok(Some(text)),
                ProcedureResult::Bool(value) => Ok(Some(value.to_string())),
                ProcedureResult::Number(value) => Ok(Some(value.to_string())),
                ProcedureResult::Other(kind) => Err(format!("Ribbon property returned {kind}")),
            });
        if self.model.revision.get() == revision {
            self.model
                .properties
                .borrow_mut()
                .insert(key, value.clone());
        }
        value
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
