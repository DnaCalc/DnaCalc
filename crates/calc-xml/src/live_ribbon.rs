//! A ribbon whose add-in answers for it: what its callbacks said, kept until the add-in asks to be asked again, and
//! what a person's use of a control calls. The hosts of VBA and of COM add-ins only carry the questions.

use crate::{RibbonDocument, RibbonElement, RibbonKind};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// A question to one of the add-in's callbacks.
#[derive(Clone, Copy, Debug)]
pub struct RibbonQuestion<'a> {
    /// The control asked about. Empty for `loadImage`, which is asked about a picture.
    pub id: &'a str,
    pub tag: &'a str,
    /// What is asked: the attribute that names the callback, such as `getLabel`.
    pub getter: &'static str,
    /// The add-in's procedure.
    pub callback: &'a str,
    /// Which item of a list is asked about.
    pub index: Option<usize>,
    /// The picture's name, for `loadImage`.
    pub image: Option<&'a str>,
}

/// What the add-in answered, as the text of an attribute. Nothing: the control stays as its XML says.
pub type RibbonAnswer = Result<Option<String>, String>;

/// Carries a question to the add-in.
pub type AskRibbon<'a> = dyn FnMut(RibbonQuestion<'_>) -> RibbonAnswer + 'a;

/// How a person used a control.
#[derive(Clone, Debug, PartialEq)]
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

/// What a callback gets after the control.
#[derive(Clone, Debug, PartialEq)]
pub enum RibbonArgument {
    Bool(bool),
    Text(String),
    Number(usize),
}

/// The call that a person's use of a control makes.
#[derive(Clone, Debug, PartialEq)]
pub struct RibbonCall {
    pub callback: String,
    pub arguments: Vec<RibbonArgument>,
}

const GETTERS: &[(&str, &str)] = &[
    ("getLabel", "label"),
    ("getVisible", "visible"),
    ("getEnabled", "enabled"),
    ("getPressed", "pressed"),
    ("getText", "text"),
    ("getTitle", "title"),
    ("getScreentip", "screentip"),
    ("getSupertip", "supertip"),
    ("getKeytip", "keytip"),
    ("getSelectedItemIndex", "selectedItemIndex"),
    ("getSelectedItemID", "selectedItemID"),
    ("getSize", "size"),
    ("getShowLabel", "showLabel"),
    ("getShowImage", "showImage"),
    ("getImage", "image"),
];

type Key = (String, &'static str, Option<usize>);

/// The ribbon of one loaded add-in.
pub struct LiveRibbon {
    definition: RibbonDocument,
    answers: RefCell<BTreeMap<Key, RibbonAnswer>>,
    /// The pictures of `loadImage`, which an add-in is asked for once.
    pictures: RefCell<BTreeMap<String, Option<String>>>,
    /// What the person set, by control, where the add-in is not asked.
    set: RefCell<BTreeMap<String, (&'static str, String)>>,
    /// The dynamic menus that the person has opened since the add-in last asked to be asked again.
    opened: RefCell<BTreeSet<String>>,
    /// Those of them whose add-in asked to be asked again while it gave their content: at their next opening.
    again: RefCell<BTreeSet<String>>,
    revision: Cell<u64>,
}

/// On a dynamic menu of [`LiveRibbon::snapshot`]: the add-in fills it when it opens, which it hasn't yet.
pub const FILLS: &str = "fillsOnOpen";

fn is_off(element: &RibbonElement, name: &str) -> bool {
    matches!(element.attribute(name), Some("false" | "0"))
}

fn is_on(element: &RibbonElement, name: &str) -> bool {
    matches!(element.attribute(name), Some("true" | "1"))
}

/// A callback gives a picture, or the name of one of Office's.
fn picture_attribute(answer: &str) -> &'static str {
    if answer.starts_with("data:") { "image" } else { "imageMso" }
}

/// The getter that says what `attribute` is.
fn getter_of(attribute: &str) -> Option<&'static str> {
    GETTERS.iter().find(|known| known.1 == attribute).map(|known| known.0)
}

impl LiveRibbon {
    pub fn new(definition: RibbonDocument) -> Self {
        Self { definition, answers: RefCell::default(), pictures: RefCell::default(), set: RefCell::default(), opened: RefCell::default(), again: RefCell::default(), revision: Cell::new(0) }
    }

    /// The ribbon as the add-in's XML declares it.
    pub fn definition(&self) -> &RibbonDocument {
        &self.definition
    }

    /// Changes whenever the add-in asks to be asked again, and when the person sets something.
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    fn changed(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }

    /// `IRibbonUI.Invalidate`, or `InvalidateControl` with the control's id.
    pub fn invalidate(&self, id: Option<&str>) {
        self.changed();
        self.answers.borrow_mut().retain(|(known, ..), _| id.is_some_and(|id| known != id));
        for menus in [&self.opened, &self.again] {
            menus.borrow_mut().retain(|known| id.is_some_and(|id| known != id));
        }
    }

    /// A menu is about to open. A dynamic menu gets its content now, as in Excel, and not before: an add-in may be
    /// ready for the question only then. What asks for its content each time (`invalidateContentOnDrop`) is asked again.
    /// `menu` is the id of the context menu or of the menu itself. Gives whether anything is asked.
    pub fn opens(&self, shown: &RibbonDocument, menu: &str) -> bool {
        fn within(element: &RibbonElement, found: bool, menu: &str, asked: &mut Vec<String>) {
            let own = element.id() == Some(menu);
            let dynamic = element.kind == RibbonKind::DynamicMenu;
            if own && dynamic && is_on(element, FILLS) || (own || found && !dynamic) && is_on(element, "invalidateContentOnDrop") {
                asked.extend(element.id().map(str::to_owned));
            }
            // A dynamic menu in this one opens by itself.
            let found = own || found && !dynamic;
            element.children.iter().for_each(|child| within(child, found, menu, asked));
        }
        let mut asked = Vec::new();
        within(&shown.root, false, menu, &mut asked);
        if asked.is_empty() {
            return false;
        }
        let list = ["getContent", "getItemCount", "getItemID", "getItemLabel"];
        self.opened.borrow_mut().extend(asked.iter().cloned());
        self.answers.borrow_mut().retain(|(known, getter, _), _| !(list.contains(getter) && asked.contains(known)));
        self.changed();
        true
    }

    /// The ribbon as it is shown now, and what went wrong in asking the add-in. A control whose answer failed is off.
    pub fn snapshot(&self, ask: &mut AskRibbon<'_>) -> (RibbonDocument, Vec<String>) {
        let mut document = self.definition.clone();
        let mut errors = Vec::new();
        let loader = document.root.attribute("loadImage").filter(|name| !name.is_empty()).map(str::to_owned);
        self.project(&mut document.root, loader.as_deref(), ask, &mut errors);
        (document, errors)
    }

    fn project(&self, element: &mut RibbonElement, loader: Option<&str>, ask: &mut AskRibbon<'_>, errors: &mut Vec<String>) {
        if let Some(id) = element.id().map(str::to_owned) {
            if let Some((name, value)) = self.set.borrow().get(&id) {
                element.set_attribute(name, value.clone());
            }
            for &(getter, attribute) in GETTERS {
                match self.answer(element, &id, getter, None, ask) {
                    Ok(Some(value)) => element.set_attribute(if getter == "getImage" { picture_attribute(&value) } else { attribute }, value),
                    Ok(None) => {}
                    // Without its picture a control still shows its label.
                    Err(_) if getter == "getImage" => {}
                    Err(error) => {
                        errors.push(format!("{id} {getter}: {error}"));
                        element.set_attribute("enabled", "false".into());
                    }
                }
            }
            if !is_off(element, "visible") {
                let filled = match element.kind {
                    RibbonKind::DropDown | RibbonKind::ComboBox => self.items(element, &id, ask),
                    RibbonKind::DynamicMenu => self.content(element, &id, ask),
                    _ => Ok(()),
                };
                if let Err(error) = filled {
                    errors.push(format!("{id}: {error}"));
                    element.set_attribute("enabled", "false".into());
                }
            }
        }
        if let (Some(loader), Some(name)) = (loader, element.attribute("image").filter(|image| !image.starts_with("data:")).map(str::to_owned)) {
            let known = self.pictures.borrow().get(&name).cloned();
            let picture = known.unwrap_or_else(|| {
                let picture = ask(RibbonQuestion { id: "", tag: "", getter: "loadImage", callback: loader, index: None, image: Some(&name) }).unwrap_or_default();
                self.pictures.borrow_mut().insert(name, picture.clone());
                picture
            });
            if let Some(picture) = picture {
                element.set_attribute(picture_attribute(&picture), picture);
            }
        }
        if is_off(element, "visible") {
            return;
        }
        for child in element.children.iter_mut().filter(|child| child.kind != RibbonKind::Item) {
            self.project(child, loader, ask, errors);
        }
    }

    /// The answer to one question, from what is known where the add-in has said it.
    fn answer(&self, element: &RibbonElement, id: &str, getter: &'static str, index: Option<usize>, ask: &mut AskRibbon<'_>) -> RibbonAnswer {
        let Some(callback) = element.attribute(getter).filter(|name| !name.is_empty()) else { return Ok(None) };
        let key = (id.to_owned(), getter, index);
        if let Some(known) = self.answers.borrow().get(&key) {
            return known.clone();
        }
        let revision = self.revision.get();
        let tag = element.attribute("tag").unwrap_or_default();
        let answer = ask(RibbonQuestion { id, tag, getter, callback, index, image: None });
        // An add-in can ask to be asked again while it answers.
        if self.revision.get() == revision {
            self.answers.borrow_mut().insert(key, answer.clone());
        }
        answer
    }

    fn items(&self, element: &mut RibbonElement, id: &str, ask: &mut AskRibbon<'_>) -> Result<(), String> {
        if element.attribute("getItemCount").is_none() {
            return Ok(());
        }
        let count = self.answer(element, id, "getItemCount", None, ask)?
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&value| value <= 1000)
            .ok_or("getItemCount must return an integer from 0 to 1000")?;
        let mut items = Vec::with_capacity(count);
        for index in 0..count {
            let mut property = |name| {
                let said = self.answer(element, id, name, Some(index), ask);
                said.map(Option::unwrap_or_default).map_err(|error| format!("{name}({index}): {error}"))
            };
            let named = property("getItemID")?;
            let label = property("getItemLabel")?;
            items.push(RibbonElement::item(if named.is_empty() { index.to_string() } else { named }, label));
        }
        element.children.retain(|child| child.kind != RibbonKind::Item);
        element.children.splice(..0, items);
        Ok(())
    }

    fn content(&self, element: &mut RibbonElement, id: &str, ask: &mut AskRibbon<'_>) -> Result<(), String> {
        if element.attribute("getContent").is_none_or(str::is_empty) {
            return Ok(());
        }
        if !self.opened.borrow().contains(id) {
            element.set_attribute(FILLS, "true".into());
            return Ok(());
        }
        let content = self.answer(element, id, "getContent", None, ask);
        if !self.answers.borrow().contains_key(&(id.to_owned(), "getContent", None)) {
            // The add-in asked to be asked again while it answered, as Microsoft's Data Streamer does each time. This
            // is still the content of the menu that is open now.
            self.answers.borrow_mut().insert((id.to_owned(), "getContent", None), content.clone());
            if self.opened.borrow_mut().insert(id.to_owned()) {
                self.again.borrow_mut().insert(id.to_owned());
            }
        }
        if self.again.borrow().contains(id) {
            element.set_attribute("invalidateContentOnDrop", "true".into());
        }
        if let Some(xml) = content?.filter(|xml| !xml.trim().is_empty()) {
            element.children = RibbonElement::parse_menu(&xml)?.children;
        }
        Ok(())
    }

    /// What `input` on the control `id` of `shown` calls. What the person set is kept, so that the control shows it.
    pub fn used(&self, shown: &RibbonDocument, id: &str, input: RibbonInput, in_table: bool) -> Result<RibbonCall, String> {
        let element = available(&shown.root, id, in_table).ok_or("The ribbon control is unavailable")?;
        use RibbonKind::*;
        let (attribute, set, arguments) = match (element.kind, input) {
            (Button, RibbonInput::Click) => ("onAction", None, vec![]),
            (ToggleButton | CheckBox, RibbonInput::Toggle(pressed)) => {
                ("onAction", Some(("pressed", pressed.to_string())), vec![RibbonArgument::Bool(pressed)])
            }
            (ComboBox | EditBox, RibbonInput::Text(text)) => ("onChange", Some(("text", text.clone())), vec![RibbonArgument::Text(text)]),
            (DropDown, RibbonInput::Select(index)) => {
                let item = element.children_of(Item).nth(index).and_then(RibbonElement::id).ok_or("The ribbon choice is no longer available")?;
                ("onAction", Some(("selectedItemIndex", index.to_string())), vec![RibbonArgument::Text(item.into()), RibbonArgument::Number(index)])
            }
            _ => return Err("The input does not match the ribbon control".into()),
        };
        if let Some((name, value)) = set {
            // The control shows it until the add-in asks to be asked again.
            let mut answers = self.answers.borrow_mut();
            if let Some(answer) = getter_of(name).and_then(|getter| answers.get_mut(&(id.to_owned(), getter, None))) {
                *answer = Ok(Some(value.clone()));
            }
            if name == "selectedItemIndex" {
                answers.remove(&(id.to_owned(), "getSelectedItemID", None));
            }
            drop(answers);
            self.set.borrow_mut().insert(id.to_owned(), (name, value));
            self.changed();
        }
        let callback = element.attribute(attribute).filter(|name| !name.is_empty()).ok_or("This ribbon control has no callback")?;
        Ok(RibbonCall { callback: callback.to_owned(), arguments })
    }
}

/// The control `id`, unless it or what holds it is off or hidden now.
fn available<'a>(element: &'a RibbonElement, id: &str, in_table: bool) -> Option<&'a RibbonElement> {
    if element.kind == RibbonKind::TabSet && !(element.is_table_tab_set() && in_table) || is_off(element, "enabled") || is_off(element, "visible") {
        return None;
    }
    if element.id() == Some(id) {
        return Some(element);
    }
    element.children.iter().find_map(|child| available(child, id, in_table))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::XmlPart;

    fn ribbon(inside: &str) -> LiveRibbon {
        let xml = format!(r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" loadImage="Picture">{inside}</customUI>"#);
        LiveRibbon::new(RibbonDocument::parse(&XmlPart::from_bytes("ribbon", xml.into_bytes())).unwrap())
    }

    /// The labels and marks of the controls in `document`, each with those inside it.
    fn told(element: &RibbonElement) -> String {
        let own = element.attribute("label").unwrap_or_default();
        let on = if is_on(element, "pressed") { "+" } else { "" };
        let inside: Vec<_> = element.children.iter().filter(|child| !is_off(child, "visible")).map(told).collect();
        if inside.is_empty() { format!("{own}{on}") } else { format!("{own}{on}({})", inside.join(" ")) }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_menu_of_the_cell_is_filled_by_its_add_in_and_asked_again_when_it_opens() {
        let ribbon = ribbon(
            r#"<contextMenus><contextMenu idMso="ContextMenuCell">
                <button id="go" getLabel="Label" onAction="Go"/>
                <toggleButton id="on" label="Follow" getPressed="Pressed" onAction="On"/>
                <dynamicMenu id="recent" label="Recent" getContent="Recent" invalidateContentOnDrop="true"/>
                <dynamicMenu id="fixed" label="Fixed" getContent="Fixed"/>
            </contextMenu></contextMenus>"#,
        );
        let mut asked = Vec::new();
        let mut ask = |question: RibbonQuestion<'_>| {
            asked.push(format!("{}.{}", question.id, question.getter));
            Ok(Some(match question.callback {
                "Label" => format!("Go {}", asked.len()),
                "Pressed" => "false".into(),
                "Recent" => format!(r#"<menu xmlns="http://schemas.microsoft.com/office/2006/01/customui"><button id="r1" label="Run {}" onAction="Run"/><menu id="more" label="More"><button id="r2" getLabel="Label"/></menu></menu>"#, asked.len()),
                "Fixed" => r#"<menu xmlns="http://schemas.microsoft.com/office/2009/07/customui"/>"#.into(),
                _ => return Err("unknown".into()),
            }))
        };
        let (shown, errors) = ribbon.snapshot(&mut ask);
        assert!(errors.is_empty(), "{errors:?}");
        // The add-in is asked for a menu only when that opens.
        assert_eq!(told(&shown.root), "(((Go 1 Follow Recent Fixed)))");
        assert_eq!(ribbon.snapshot(&mut ask).0, shown);
        assert!(!ribbon.opens(&shown, "ContextMenuCell"));
        assert!(ribbon.opens(&shown, "recent"));
        let (shown, _) = ribbon.snapshot(&mut ask);
        assert_eq!(told(&shown.root), "(((Go 1 Follow Recent(Run 3 More(Go 4)) Fixed)))");
        assert_eq!(ribbon.snapshot(&mut ask).0, shown);

        assert_eq!(ribbon.used(&shown, "r1", RibbonInput::Click, false).unwrap().callback, "Run");
        let toggled = ribbon.used(&shown, "on", RibbonInput::Toggle(true), false).unwrap();
        assert_eq!((toggled.callback.as_str(), toggled.arguments), ("On", vec![RibbonArgument::Bool(true)]));
        assert_eq!(told(&ribbon.snapshot(&mut ask).0.root), "(((Go 1 Follow+ Recent(Run 3 More(Go 4)) Fixed)))");

        assert!(ribbon.opens(&shown, "recent") && ribbon.opens(&shown, "fixed"));
        let (shown, _) = ribbon.snapshot(&mut ask);
        assert_eq!(told(&shown.root), "(((Go 1 Follow+ Recent(Run 5 More(Go 4)) Fixed)))");
        // The second is asked once, the first each time.
        assert!(!ribbon.opens(&shown, "fixed"));
        ribbon.invalidate(Some("go"));
        assert_eq!(told(&ribbon.snapshot(&mut ask).0.root), "(((Go 7 Follow+ Recent(Run 5 More(Go 4)) Fixed)))");
        ribbon.invalidate(None);
        assert_eq!(told(&ribbon.snapshot(&mut ask).0.root), "(((Go 8 Follow Recent Fixed)))");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_menu_whose_add_in_invalidates_it_while_it_answers_keeps_that_content_until_it_opens_again() {
        let ribbon = ribbon(
            r#"<ribbon><tabs><tab id="t"><group id="g"><dynamicMenu id="devices" label="Connect" getContent="Devices"/></group></tab></tabs></ribbon>"#,
        );
        let asked = Cell::new(0);
        let mut ask = |_: RibbonQuestion<'_>| {
            asked.set(asked.get() + 1);
            ribbon.invalidate(Some("devices"));
            Ok(Some(format!(r#"<menu xmlns="http://schemas.microsoft.com/office/2006/01/customui"><button id="d" label="COM{}"/></menu>"#, asked.get())))
        };
        let (mut shown, _) = ribbon.snapshot(&mut ask);
        assert_eq!((told(&shown.root), asked.get()), ("(((((Connect)))))".into(), 0));
        for opening in 1..=2 {
            assert!(ribbon.opens(&shown, "devices"));
            for _ in 0..3 {
                shown = ribbon.snapshot(&mut ask).0;
                assert_eq!((told(&shown.root), asked.get()), (format!("(((((Connect(COM{opening}))))))"), opening));
            }
        }
        // Later it is as with any menu: empty until it opens.
        ribbon.invalidate(Some("devices"));
        assert_eq!((told(&ribbon.snapshot(&mut ask).0.root), asked.get()), ("(((((Connect)))))".into(), 2));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_failed_answer_switches_its_control_off_and_a_picture_is_asked_for_once() {
        let ribbon = ribbon(
            r#"<ribbon><tabs><tab id="t"><group id="g">
                <button id="a" label="A" image="cat" onAction="Go"/><button id="b" getLabel="Broken" image="cat"/>
                <dropDown id="d" label="D" getItemCount="Count" getItemLabel="Name" onAction="Day"/>
            </group></tab></tabs></ribbon>"#,
        );
        let mut pictures = 0;
        let (shown, errors) = ribbon.snapshot(&mut |question| match (question.getter, question.index) {
            ("loadImage", _) => {
                pictures += 1;
                Ok(Some(format!("data:image/png;{}", question.image.unwrap())))
            }
            ("getItemCount", _) => Ok(Some("2".into())),
            ("getItemLabel", Some(at)) => Ok(Some(format!("day {at}"))),
            _ => Err("no such procedure".into()),
        });
        assert_eq!((pictures, errors), (1, vec!["b getLabel: no such procedure".to_owned()]));
        assert_eq!(told(&shown.root), "(((((A  D(day 0 day 1))))))");
        assert!(ribbon.used(&shown, "b", RibbonInput::Click, false).is_err());
        let chosen = ribbon.used(&shown, "d", RibbonInput::Select(1), false).unwrap();
        assert_eq!(chosen.arguments, [RibbonArgument::Text("1".into()), RibbonArgument::Number(1)]);
    }
}
