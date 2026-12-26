//! What add-ins put on the ribbon (UI_PLAN U3.10), of any kind: the program says it on the [`AddinDesk`], each workbook's
//! page gets it as one [`Contribution`] an add-in, and a press waits on the desk like the commands of the Add-ins
//! window.

use crate::command_bars;
use crate::surfaces::SurfaceSpec;
use crate::{Connection, State};
use calc_doc::{RibbonDocument, RibbonElement, RibbonInput, RibbonKind, XmlPart};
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

/// The tabs and context menus of a ribbon as a page gets them. What presses a control is `token` of its id. Hidden
/// controls are left out, and so is what a page cannot show: the File page and the tabs of a selection. A menu has a token
/// too where its add-in is asked when it opens: the page then presses that.
pub fn ribbon_controls(document: &RibbonDocument, token: &dyn Fn(&str) -> String) -> Vec<ContributedControl> {
    let ribbons = document.root.children_of(RibbonKind::Ribbon);
    let tabs = ribbons.flat_map(|ribbon| ribbon.children_of(RibbonKind::Tabs)).flat_map(|tabs| tabs.children_of(RibbonKind::Tab));
    let menus = document.root.children_of(RibbonKind::ContextMenus).flat_map(|menus| menus.children_of(RibbonKind::ContextMenu));
    let mut unnamed = 0;
    let mut controls: Vec<_> = tabs.flat_map(|tab| control(tab, token, &mut unnamed)).collect();
    for menu in menus {
        let Some(id) = menu.attribute("idMso") else { continue };
        let children: Vec<_> = menu.children.iter().flat_map(|child| {
            // One of Excel's own entries that the add-in hides.
            match child.attribute("idMso").filter(|_| is(child, "visible") == Some(false)) {
                Some(id) => vec![hidden(id)],
                None => control(child, token, &mut unnamed),
            }
        }).collect();
        if !children.is_empty() {
            let action = asks_when_open(menu).then(|| ActionToken(token(id)));
            controls.push(ContributedControl { id: id.into(), kind: CONTEXT_MENU.into(), props: BTreeMap::new(), action, children });
        }
    }
    controls
}

/// The kind of a control that stands for a context menu of the program, by its Office name.
pub(crate) const CONTEXT_MENU: &str = "contextMenu";

fn hidden(id: &str) -> ContributedControl {
    let props = BTreeMap::from([("idMso".to_owned(), SurfaceValue::Text(id.into())), ("visible".to_owned(), SurfaceValue::Boolean(false))]);
    ContributedControl { id: id.into(), kind: "button".into(), props, action: None, children: Vec::new() }
}

/// A dynamic menu in another menu opens by itself.
fn asks_when_open(menu: &RibbonElement) -> bool {
    is(menu, "invalidateContentOnDrop") == Some(true) || is(menu, calc_doc::RIBBON_FILLS) == Some(true)
        || menu.children.iter().any(|child| child.kind != RibbonKind::DynamicMenu && asks_when_open(child))
}

/// What a press of a page does to a ribbon that its add-in answers for ([`calc_doc::LiveRibbon`]).
#[derive(Clone, Debug, PartialEq)]
pub enum LivePress {
    /// The menu of this id is about to open.
    Opens(String),
    Used(String, RibbonInput),
}

/// Reads `press`, whose token is a control's id, on what is shown now.
pub fn live_press(shown: &RibbonDocument, press: &RibbonPress) -> Result<LivePress, String> {
    let gone = || "The add-in has changed its ribbon.".to_owned();
    let element = pressed_control(shown, &press.control).ok_or_else(gone)?;
    Ok(LivePress::Used(press.control.clone(), match &press.how {
        Invocation::Click if matches!(element.kind, RibbonKind::ContextMenu | RibbonKind::DynamicMenu) => return Ok(LivePress::Opens(press.control.clone())),
        Invocation::Click => RibbonInput::Click,
        Invocation::Toggle(on) => RibbonInput::Toggle(*on),
        Invocation::Text(text) => RibbonInput::Text(text.clone()),
        Invocation::Select(item) => {
            RibbonInput::Select(element.children_of(RibbonKind::Item).position(|known| known.id() == Some(item)).ok_or_else(gone)?)
        }
    }))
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
        Menu | DynamicMenu => "menu",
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
    let acts = !matches!(element.kind, RibbonKind::Tab | RibbonKind::Group | RibbonKind::Menu | RibbonKind::DynamicMenu | RibbonKind::SplitButton | RibbonKind::Item | RibbonKind::Separator);
    let asks = element.kind == RibbonKind::DynamicMenu && asks_when_open(element);
    let action = own.filter(|_| acts || asks).map(|id| ActionToken(token(id)));
    vec![ContributedControl { id, kind: kind.into(), props, action, children }]
}

/// The control with the token `token` in `document`, unless it or what holds it is off or hidden now.
pub fn pressed_control<'a>(document: &'a RibbonDocument, id: &str) -> Option<&'a RibbonElement> {
    fn within<'a>(element: &'a RibbonElement, id: &str) -> Option<&'a RibbonElement> {
        if is(element, "visible") == Some(false) || is(element, "enabled") == Some(false) {
            return None;
        }
        let menu = element.kind == RibbonKind::ContextMenu && element.attribute("idMso") == Some(id);
        if menu || element.attribute("id") == Some(id) || element.attribute("idQ") == Some(id) {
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
        let mut controls: Vec<_> = self.parts().flat_map(|(part, document, _)| ribbon_controls(&document, &|id| part_token(part, id))).collect();
        // Such an add-in gives its menus filled, and hears nothing of their opening.
        fn deaf(control: &mut ContributedControl) {
            if matches!(control.kind.as_str(), CONTEXT_MENU | "menu") {
                control.action = None;
            }
            control.children.iter_mut().for_each(deaf);
        }
        controls.iter_mut().for_each(deaf);
        controls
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
    /// The desk's revision that is shown, and that of the command bars.
    revision: (u64, u64),
    /// By add-in, and by the name of a context menu for what stands there.
    open: BTreeMap<(String, Option<String>), SurfaceId>,
}

/// What an add-in has on the ribbon, and in each context menu.
fn places(controls: Vec<ContributedControl>) -> Vec<(Option<String>, Vec<ContributedControl>)> {
    let (menus, tabs): (Vec<_>, Vec<_>) = controls.into_iter().partition(|control| control.kind == CONTEXT_MENU);
    let mut places = if tabs.is_empty() { Vec::new() } else { vec![(None, tabs)] };
    places.extend(menus.into_iter().map(|menu| (Some(menu.id.clone()), vec![menu])));
    places
}

fn press(state: &Weak<RefCell<State>>, addin: &str, input: SurfaceInput) {
    let SurfaceInput::Invoke { action, how } = input else { return };
    let Some(state) = state.upgrade() else { return };
    let state = state.borrow();
    if addin == command_bars::PROVIDER {
        return command_bars::press(&state.runtime, &action.0, &how);
    }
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
        // A page that has said nothing yet, or that shows no surfaces, gets them when it can.
        if !state.surfaces.listens(self.id) {
            return;
        }
        let desk = state.addins.clone();
        let revision = (desk.as_ref().map_or(0, |desk| desk.ribbon_revision()), state.runtime.command_bars_revision());
        let gone = state.ribbons.open.values().any(|id| !state.surfaces.is_open(*id));
        if state.ribbons.revision == revision && !gone {
            return;
        }
        let mut shown = std::mem::take(&mut state.ribbons.open);
        shown.retain(|_, id| state.surfaces.is_open(*id));
        let mut ribbons = desk.map_or_else(Vec::new, |desk| desk.ribbons());
        // A shortcut menu that a macro opens stands in the window of the active workbook.
        let active = state.runtime.active_workbook() == Some(state.workbook);
        ribbons.push((command_bars::PROVIDER.to_owned(), command_bars::controls(&state.runtime, active)));
        let ribbons = ribbons.into_iter().flat_map(|(addin, controls)| {
            places(controls).into_iter().map(move |(menu, controls)| ((addin.clone(), menu), controls))
        });
        for (place, controls) in ribbons {
            let (addin, menu) = place.clone();
            let placement = menu.map_or(ContributionPlacement::Ribbon, |menu| ContributionPlacement::Context { menu });
            let next = Contribution { provider: addin.clone(), generation: revision.0 + revision.1, placement, controls };
            if let Some(id) = shown.remove(&place) {
                let same = state.surfaces.contribution(id).is_some_and(|before| before.controls == next.controls);
                if !same {
                    let _ = state.surfaces.update(id, SurfacePatch::Contribution(next));
                }
                state.ribbons.open.insert(place, id);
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
            let (host, of) = (Rc::downgrade(&self.host), addin);
            state.surfaces.on_input(id, Rc::new(move |input| press(&host, &of, input)));
            state.ribbons.open.insert(place, id);
        }
        for id in shown.into_values() {
            state.surfaces.withdraw(id);
        }
        state.ribbons.revision = revision;
    }
}
