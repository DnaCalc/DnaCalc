//! What add-ins put on the ribbon (UI_PLAN U3.10), of any kind: the program says it on the [`AddinDesk`], each workbook's
//! page gets it as one [`Contribution`] an add-in, and a press waits on the desk like the commands of the Add-ins
//! window.

use crate::surfaces::SurfaceSpec;
use crate::{Connection, State};
use calc_doc::{RibbonDocument, RibbonElement, RibbonKind, XmlPart};
use calc_host::c_api_macros::RibbonText;
use calc_skin::{
    ActionToken, ContributedControl, Contribution, ContributionPlacement, Invocation, SurfaceBody, SurfaceId, SurfaceInput,
    SurfaceOwner, SurfacePatch, SurfaceValue,
};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// The attributes that a page draws a control by. An add-in's callbacks are names in its code and stay here.
const SHOWN: &[&str] = &[
    "idMso", "label", "size", "imageMso", "image", "screentip", "supertip", "keytip", "text", "insertAfterMso", "insertBeforeMso", "title",
];
const FLAGS: &[&str] = &["enabled", "pressed", "showLabel", "showImage"];

/// The tabs of a ribbon as a page gets them. What presses a control is `token` of its id. Hidden controls are left out,
/// and so is what a page cannot show: the File page, context menus and the tabs of a selection.
pub fn ribbon_controls(document: &RibbonDocument, token: &dyn Fn(&str) -> String) -> Vec<ContributedControl> {
    let ribbons = document.root.children_of(RibbonKind::Ribbon);
    let tabs = ribbons.flat_map(|ribbon| ribbon.children_of(RibbonKind::Tabs)).flat_map(|tabs| tabs.children_of(RibbonKind::Tab));
    let mut unnamed = 0;
    tabs.flat_map(|tab| control(tab, token, &mut unnamed)).collect()
}

fn is(element: &RibbonElement, name: &str) -> Option<bool> {
    element.attribute(name).map(|text| matches!(text, "true" | "1"))
}

fn kind(kind: RibbonKind) -> Option<&'static str> {
    use RibbonKind::*;
    Some(match kind {
        Tab => "tab",
        Group => "group",
        Button => "button",
        ToggleButton => "toggleButton",
        CheckBox => "checkBox",
        Menu => "menu",
        SplitButton => "splitButton",
        ComboBox => "comboBox",
        DropDown => "dropDown",
        EditBox => "editBox",
        Item => "item",
        Separator => "separator",
        _ => return None,
    })
}

fn control(element: &RibbonElement, token: &dyn Fn(&str) -> String, unnamed: &mut usize) -> Vec<ContributedControl> {
    if is(element, "visible") == Some(false) {
        return Vec::new();
    }
    // A box only arranges what it holds.
    if element.kind == RibbonKind::Box {
        return element.children.iter().flat_map(|child| control(child, token, unnamed)).collect();
    }
    let Some(kind) = kind(element.kind) else { return Vec::new() };
    let mut props = BTreeMap::new();
    for name in SHOWN {
        if let Some(text) = element.attribute(name).filter(|text| !text.is_empty()) {
            props.insert((*name).to_owned(), SurfaceValue::Text(text.to_owned()));
        }
    }
    for name in FLAGS {
        if let Some(on) = is(element, name) {
            props.insert((*name).to_owned(), SurfaceValue::Boolean(on));
        }
    }
    let children: Vec<_> = element.children.iter().flat_map(|child| control(child, token, unnamed)).collect();
    if matches!(element.kind, RibbonKind::DropDown | RibbonKind::ComboBox) && !props.contains_key("text") {
        let at = element.attribute("selectedItemIndex").and_then(|index| index.parse::<usize>().ok());
        let named = element.attribute("selectedItemID");
        let chosen = children.iter().enumerate().find(|(index, item)| Some(*index) == at || Some(item.id.as_str()) == named);
        if let Some(label) = chosen.and_then(|(_, item)| item.props.get("label")).cloned() {
            props.insert("text".into(), label);
        }
    }
    let own = element.attribute("id").or_else(|| element.attribute("idQ"));
    let id = element.id().map_or_else(
        || {
            *unnamed += 1;
            format!("unnamed-{unnamed}")
        },
        str::to_owned,
    );
    let acts = !matches!(element.kind, RibbonKind::Tab | RibbonKind::Group | RibbonKind::Menu | RibbonKind::SplitButton | RibbonKind::Item | RibbonKind::Separator);
    let action = own.filter(|_| acts).map(|id| ActionToken(token(id)));
    vec![ContributedControl { id, kind: kind.into(), props, action, children }]
}

/// The control with the token `token` in `document`, unless it or what holds it is off or hidden now.
pub fn pressed_control<'a>(document: &'a RibbonDocument, id: &str) -> Option<&'a RibbonElement> {
    fn within<'a>(element: &'a RibbonElement, id: &str) -> Option<&'a RibbonElement> {
        if is(element, "visible") == Some(false) || is(element, "enabled") == Some(false) {
            return None;
        }
        if element.attribute("id") == Some(id) || element.attribute("idQ") == Some(id) {
            return Some(element);
        }
        element.children.iter().find_map(|child| within(child, id))
    }
    within(&document.root, id)
}

/// The ribbons of one C API add-in (`calc_xll_values::AddinRibbon`): what a page shows of them, and what a press runs.
#[derive(Default)]
pub struct XllRibbon {
    parts: Vec<(RibbonDocument, Option<String>)>,
    /// What the person has set, by the control's token, where the add-in's XML says nothing of it.
    set: BTreeMap<String, (&'static str, String)>,
}

/// What a press runs: a command of the add-in, and what that command then asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct RibbonRun {
    pub command: String,
    pub event: Option<String>,
}

fn part_token(part: usize, id: &str) -> String {
    format!("{part}:{id}")
}

impl XllRibbon {
    /// Take what the add-in shows now. What cannot be read is left out, and returned.
    pub fn show(&mut self, texts: Vec<RibbonText>) -> Result<(), String> {
        let mut wrong = Ok(());
        self.parts.clear();
        for text in texts {
            match RibbonDocument::parse(&XmlPart::from_bytes("ribbon", text.xml.into_bytes())) {
                Ok(document) => self.parts.push((document, text.command)),
                Err(why) => wrong = Err(format!("The add-in's ribbon can't be shown: {why}")),
            }
        }
        wrong
    }

    /// The parts with what the person has set in them.
    fn parts(&self) -> impl Iterator<Item = (usize, RibbonDocument, &Option<String>)> {
        fn fill(element: &mut RibbonElement, part: usize, set: &BTreeMap<String, (&'static str, String)>) {
            if let Some((name, value)) = element.id().and_then(|id| set.get(&part_token(part, id)))
                && element.attribute(name).is_none()
            {
                element.set_attribute(name, value.clone());
            }
            element.children.iter_mut().for_each(|child| fill(child, part, set));
        }
        self.parts.iter().enumerate().map(|(at, (document, command))| {
            let mut document = document.clone();
            fill(&mut document.root, at, &self.set);
            (at, document, command)
        })
    }

    /// For [`crate::AddinDesk::set_ribbon`].
    pub fn controls(&self) -> Vec<ContributedControl> {
        self.parts().flat_map(|(part, document, _)| ribbon_controls(&document, &|id| part_token(part, id))).collect()
    }

    pub fn press(&mut self, press: &RibbonPress) -> Result<RibbonRun, String> {
        let gone = || "The add-in has changed its ribbon.".to_owned();
        let (part, id) = press.control.split_once(':').and_then(|(part, id)| Some((part.parse::<usize>().ok()?, id))).ok_or_else(gone)?;
        let (_, document, command) = self.parts().nth(part).ok_or_else(gone)?;
        let command = command.clone();
        let element = pressed_control(&document, id).ok_or_else(gone)?;
        let mut event = json!({ "id": id, "tag": element.attribute("tag").unwrap_or_default() });
        let mut set = None;
        let (word, callback) = match (&press.how, element.kind) {
            (Invocation::Click, RibbonKind::Button) => ("click", "onAction"),
            (Invocation::Toggle(on), RibbonKind::ToggleButton | RibbonKind::CheckBox) => {
                event["value"] = (*on).into();
                set = Some(("pressed", on.to_string()));
                ("toggle", "onAction")
            }
            (Invocation::Text(text), RibbonKind::ComboBox | RibbonKind::EditBox) => {
                event["value"] = text.clone().into();
                set = Some(("text", text.clone()));
                ("text", "onChange")
            }
            (Invocation::Select(item), RibbonKind::DropDown) => {
                let index = element.children_of(RibbonKind::Item).position(|known| known.id() == Some(item)).ok_or_else(gone)?;
                event["value"] = item.clone().into();
                event["index"] = index.into();
                set = Some(("selectedItemIndex", index.to_string()));
                ("select", "onAction")
            }
            _ => return Err(gone()),
        };
        let action = element.attribute(callback).filter(|name| !name.is_empty());
        event["event"] = word.into();
        event["action"] = action.unwrap_or_default().into();
        let run = match command {
            Some(command) => RibbonRun { command, event: Some(event.to_string()) },
            None => {
                let command = action.ok_or_else(|| format!("{} does nothing.", element.attribute("label").unwrap_or(id)))?;
                RibbonRun { command: command.to_owned(), event: None }
            }
        };
        if let Some(set) = set {
            self.set.insert(press.control.clone(), set);
        }
        Ok(run)
    }
}

/// What one page shows of the add-ins' ribbons.
#[derive(Default)]
pub(crate) struct ShownRibbons {
    /// The desk's revision that is shown.
    revision: u64,
    open: BTreeMap<String, SurfaceId>,
}

fn contribution(addin: &str, generation: u64, controls: Vec<ContributedControl>) -> Contribution {
    Contribution { provider: addin.into(), generation, placement: ContributionPlacement::Ribbon, controls }
}

fn press(state: &Weak<RefCell<State>>, addin: &str, input: SurfaceInput) {
    let SurfaceInput::Invoke { action, how } = input else { return };
    let Some(state) = state.upgrade() else { return };
    let state = state.borrow();
    let Some(desk) = &state.addins else { return };
    if let Err(why) = desk.ask_press(addin.to_owned(), RibbonPress { control: action.0, how }, state.stamp().workbook) {
        desk.report(addin, why);
    }
}

/// A control of an add-in's ribbon that a person used.
#[derive(Clone, Debug, PartialEq)]
pub struct RibbonPress {
    /// The control's token.
    pub control: String,
    pub how: Invocation,
}

impl Connection {
    /// Bring the page's ribbon up to what the add-ins have on theirs.
    pub(crate) fn show_addin_ribbons(&self) {
        let Ok(mut state) = self.host.try_borrow_mut() else { return };
        let state = &mut *state;
        let Some(desk) = state.addins.clone() else { return };
        // A page that has said nothing yet, or that shows no surfaces, gets them when it can.
        if !state.surfaces.listens(self.id) {
            return;
        }
        let revision = desk.ribbon_revision();
        let gone = state.ribbons.open.values().any(|id| !state.surfaces.is_open(*id));
        if state.ribbons.revision == revision && !gone {
            return;
        }
        let mut shown = std::mem::take(&mut state.ribbons.open);
        shown.retain(|_, id| state.surfaces.is_open(*id));
        for (addin, controls) in desk.ribbons() {
            let next = contribution(&addin, revision, controls);
            if let Some(id) = shown.remove(&addin) {
                let same = state.surfaces.contribution(id).is_some_and(|before| before.controls == next.controls);
                if !same {
                    let _ = state.surfaces.update(id, SurfacePatch::Contribution(next));
                }
                state.ribbons.open.insert(addin, id);
                continue;
            }
            let spec = SurfaceSpec {
                connection: None,
                parent: None,
                owner: SurfaceOwner::Provider { provider: addin.clone() },
                modal: false,
                body: SurfaceBody::Contribution(next),
            };
            let Ok(id) = state.open_surface(spec, Box::new(|_| ())) else { continue };
            let (host, of) = (Rc::downgrade(&self.host), addin.clone());
            state.surfaces.on_input(id, Rc::new(move |input| press(&host, &of, input)));
            state.ribbons.open.insert(addin, id);
        }
        for id in shown.into_values() {
            state.surfaces.withdraw(id);
        }
        state.ribbons.revision = revision;
    }
}
