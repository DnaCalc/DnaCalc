//! A person's Excel settings file, as changes to our ribbon and Quick Access Toolbar.
//!
//! The host reads `Excel.officeUI` or an exported `.exportedUI` and tells what it says
//! ([`calc_skin::UiCustomization`]). [`imported`] turns that into a [`Layer`] for [`super::customize::apply`]
//! and into toolbar places. It runs nothing: a control of the file that stands for no command of ours stays
//! in the layer, where the profile draws it as not built, and is left out of the toolbar with a note.
//!
//! Nothing is lost in silence: every item that could not be taken as it stands is in [`Imported::notes`].

use calc_skin::{UiAnchor, UiCustomization, UiEdit, UiItem, UiName, ViewRibbon};
use serde_json::{Value, json};

use super::customize::{Anchor, Entry, Layer, apply};
use super::personal::{Group, Item, Tab, Tree};
use super::{ControlDef, ControlKind, Placement, RibbonProfile, Source, source};
use crate::qat::{Qat, QatPlacement};

/// The namespace of what a person's own file names for itself.
pub const PERSON: &str = "person";

/// A settings file that says nothing. An export is written into it.
pub const EMPTY: &[u8] = b"<mso:customUI xmlns:mso=\"http://schemas.microsoft.com/office/2009/07/customui\"><mso:ribbon/></mso:customUI>";

/// The commands of the toolbar's own menu by Office's names, in the order of the files that Excel 16.0.20625 wrote
/// (calc-doc's `office_ui` fixtures). Not all of them stand on the ribbon.
const LISTED: [(&str, &str); 8] = [
    ("FileNewDefault", "file.new"),
    ("FileOpenUsingBackstage", "file.open"),
    ("FileSave", "file.save"),
    ("PrintPreviewAndPrint", "file.print"),
    ("Undo", "edit.undo"),
    ("Redo", "edit.redo"),
    ("SortAscendingExcel", "classic.sort-ascending"),
    ("SortDescendingExcel", "classic.sort-descending"),
];

/// What a settings file asks of our ribbon and toolbar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    /// The file's tabs, groups and controls. It goes last among the layers, as the person's word.
    pub layer: Layer,
    /// The person's toolbar. `None`: the file names none, so the toolbar stays as it is.
    pub toolbar: Option<Vec<QatPlacement>>,
    /// The toolbar places the file keeps for one workbook.
    pub book: Vec<QatPlacement>,
    /// What was not taken as the file has it, in the file's order, and what the host already reported.
    pub notes: Vec<String>,
}

/// A name of the file in the letters a place of ours may have: lower case, digits, `-`, `_`, and `.` where
/// `dots` allows it. Excel's own names for a person's tabs (`mso_c1.EE0C2`) differ in more than their case.
fn plain(name: &str, dots: bool) -> String {
    name.chars()
        .map(|letter| match letter.to_ascii_lowercase() {
            letter @ ('a'..='z' | '0'..='9' | '-' | '_') => letter,
            '.' if dots => '.',
            _ => '-',
        })
        .collect()
}

/// The identifier a layer knows an item by.
fn id(name: &UiName) -> String {
    match name {
        UiName::BuiltIn(id) => id.clone(),
        UiName::Custom(name) => format!("{PERSON}:{}", plain(name, true)),
        UiName::Qualified { namespace, name } => format!("{}:{}", plain(namespace, false), plain(name, true)),
    }
}

/// What kind of control an element of the ribbon grammar is. `control` names a built-in one, whose kind the
/// profile knows.
fn kind(element: &str) -> Option<ControlKind> {
    Some(match element {
        "tab" => ControlKind::Tab,
        "group" => ControlKind::Group,
        "button" | "control" => ControlKind::Button,
        "toggleButton" => ControlKind::Toggle,
        "splitButton" => ControlKind::Split,
        "menu" | "dynamicMenu" => ControlKind::Menu,
        "gallery" => ControlKind::Gallery,
        "comboBox" | "dropDown" | "editBox" => ControlKind::Combo,
        "checkBox" => ControlKind::CheckBox,
        "labelControl" => ControlKind::Label,
        _ => return None,
    })
}

fn own(kind: ControlKind, item: &UiItem, name: &str) -> Option<ControlDef> {
    let label = item.label.clone().unwrap_or_else(|| name.to_owned());
    let mut control = json!({ "kind": kind, "label": label });
    if let Some(image) = &item.image {
        control["image"] = json!(image);
    }
    serde_json::from_value(control).ok()
}

fn entries(items: &[UiItem], profile: &RibbonProfile, at: &str, notes: &mut Vec<String>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let at = format!("{at}[{index}]");
        let Some(name) = &item.id else {
            // A separator or a box between controls: our groups are laid out by the profile.
            notes.push(format!("{at}: a {} without a name is not placed", item.element));
            continue;
        };
        let mut id = id(name);
        let control = match name {
            // Undo and its like run a command of ours and stand nowhere on the ribbon.
            UiName::BuiltIn(name) if !profile.nodes.contains_key(name) => LISTED.iter().find(|(listed, _)| listed == name).and_then(|(_, command)| {
                id = format!("{PERSON}:{}", plain(name, true));
                let label = crate::qat::LISTED.iter().find(|(held, _)| held == command).map_or(name.as_str(), |(_, label)| *label);
                let mut control = own(ControlKind::Button, item, label)?;
                control.command = Some((*command).to_owned());
                Some(control)
            }),
            UiName::BuiltIn(_) => None,
            UiName::Custom(own_name) | UiName::Qualified { name: own_name, .. } => match kind(&item.element) {
                Some(kind) => own(kind, item, own_name),
                None => {
                    notes.push(format!("{at}: {id} is a {}, which is not drawn", item.element));
                    continue;
                }
            },
        };
        out.push(Entry {
            id,
            control,
            at: item.at.as_ref().map(|anchor| match anchor {
                UiAnchor::Before(name) => Anchor::Before(self::id(name)),
                UiAnchor::After(name) => Anchor::After(self::id(name)),
            }),
            visible: item.visible,
            label: item.label.clone(),
            keytip: item.keytip.as_ref().map(|tip| tip.chars().map(|key| key.to_ascii_uppercase().to_string()).collect::<Vec<_>>().join(" ")),
            children: entries(&item.children, profile, &format!("{at}.children"), notes),
        });
    }
    out
}

/// The toolbar places of a list of the file. A built-in control is taken when it stands for a command of
/// ours. One the file hides is kept hidden, so that showing it again puts it where it was.
fn places(items: &[UiItem], profile: &RibbonProfile, at: &str, notes: &mut Vec<String>) -> Vec<QatPlacement> {
    let mut out: Vec<QatPlacement> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let at = format!("{at}[{index}]");
        let key = format!("file-{}", out.len() + 1);
        if item.element == "separator" {
            out.push(QatPlacement { separator: true, hidden: item.visible == Some(false), ..QatPlacement::command(&key, "") });
            continue;
        }
        let Some(UiName::BuiltIn(id)) = &item.id else {
            notes.push(format!("{at}: only Office's own commands go on the toolbar; this {} is the file's own", item.element));
            continue;
        };
        let listed = LISTED.iter().find(|(name, _)| name == id).map(|(_, command)| (*command, Value::Null));
        let on_ribbon = || profile.command_for(id).map(|command| (command, profile.nodes[id].args.clone()));
        let Some((command, args)) = listed.or_else(on_ribbon) else {
            notes.push(format!("{at}: {id} has no command here yet, so it is not on the toolbar"));
            continue;
        };
        if out.iter().any(|place| !place.separator && place.command == command && place.args == args) {
            notes.push(format!("{at}: {id} runs {command}, which is on the toolbar already"));
            continue;
        }
        out.push(QatPlacement { hidden: item.visible == Some(false), args, ..QatPlacement::command(&key, command) });
    }
    out
}

/// What the file says, in our terms. `profile` is the ribbon it is to change: it says which command an Office
/// control stands for.
pub fn imported(file: &UiCustomization, profile: &RibbonProfile) -> Imported {
    let mut notes = file.diagnostics.clone();
    let layer = Layer {
        provider: PERSON.to_owned(),
        from_scratch: file.from_scratch,
        tabs: entries(&file.tabs, profile, "tabs", &mut notes),
        contextual: file.contextual.iter().map(|(set, tabs)| (set.clone(), entries(tabs, profile, &format!("contextual.{set}"), &mut notes))).collect(),
    };
    let toolbar = file.toolbar.as_ref().map(|toolbar| places(&toolbar.shared, profile, "toolbar.shared", &mut notes));
    let book = file.toolbar.as_ref().map(|toolbar| places(&toolbar.document, profile, "toolbar.document", &mut notes)).unwrap_or_default();
    Imported { layer, toolbar, book, notes }
}

/// The Excel ribbon as the file changes it, for a new view to copy, and what the person should be told: what
/// the file holds that was not taken, and what of it could not be placed. The file's toolbar is not part of a
/// view's ribbon; how many places it has is said.
pub fn excel_with(file: &UiCustomization) -> (ViewRibbon, Vec<String>) {
    let base = RibbonProfile::excel();
    let read = imported(file, base);
    let mut notes = read.notes;
    if let Some(toolbar) = &read.toolbar {
        let shown = toolbar.iter().filter(|place| !place.separator && !place.hidden).count();
        notes.push(format!("The file's Quick Access Toolbar is not part of a view and was not taken (commands of ours on it: {shown})"));
    }
    let applied = apply(base, &[read.layer]);
    notes.extend(applied.faults.iter().map(|fault| format!("{}: {}", fault.path, fault.reason)));
    (applied.profile.snapshot(), notes)
}

/// A settings file as the person's own changes, for [`Tree`] and [`crate::workspace::Workspace`]: the changes, the
/// toolbar's places where the file has a toolbar, and what was not taken.
pub fn taken(file: &UiCustomization) -> (Option<Layer>, Option<Vec<QatPlacement>>, Vec<String>) {
    let base = RibbonProfile::excel();
    let Imported { layer, toolbar, book, mut notes } = imported(file, base);
    if layer.from_scratch {
        notes.push("The file asks for a ribbon without the built-in tabs. They stay.".into());
    }
    if !layer.contextual.is_empty() {
        notes.push("The file's changes of the tool tabs are not taken.".into());
    }
    if !book.is_empty() {
        notes.push("The file's toolbar places for one workbook are not taken.".into());
    }
    let faults = apply(base, std::slice::from_ref(&layer)).faults;
    notes.extend(faults.iter().filter(|fault| !fault.path.ends_with(".keytip")).map(ToString::to_string));
    // Only what can be drawn is kept, as the dialog would write it.
    (Tree::of(base, Some(&layer)).layer(base), toolbar, notes)
}

/// The edits that write a person's ribbon and toolbar into the [`EMPTY`] file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exported {
    pub edits: Vec<UiEdit>,
    /// What Office has no name for, and so is not in the file.
    pub notes: Vec<String>,
}

impl Exported {
    /// Adds an element as the last one in `parent`, which holds `count` elements so far.
    fn put(&mut self, parent: &[u32], count: &mut u32, element: &str, attributes: Vec<(&str, String)>) -> Vec<u32> {
        let attributes = attributes.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        self.edits.push(UiEdit::Insert { parent: parent.to_vec(), index: *count, element: element.to_owned(), attributes });
        *count += 1;
        parent.iter().copied().chain([*count - 1]).collect()
    }

    fn toolbar(&mut self, base: &RibbonProfile, toolbar: &Qat, ribbon: &mut u32) {
        let qat = self.put(&[0], ribbon, "qat", Vec::new());
        let shared = self.put(&qat, &mut 0, "sharedControls", Vec::new());
        let mut count = 0;
        let mut written = Vec::new();
        for (index, place) in toolbar.placements.iter().enumerate() {
            let shown = ("visible", (!place.hidden).to_string());
            if place.separator {
                self.put(&shared, &mut count, "separator", vec![("id", format!("separator-{}", index + 1)), shown]);
            } else if let Some(id) = office_id(base, &place.command, &place.args) {
                self.put(&shared, &mut count, "control", vec![("idQ", format!("mso:{id}")), shown]);
                written.push(id);
            } else {
                self.notes.push(format!("{} on the Quick Access Toolbar is not one of Excel's commands", place.command));
            }
        }
        // Excel names the commands of the toolbar's menu that are not on the toolbar too.
        for (id, _) in LISTED.iter().filter(|(id, _)| !written.iter().any(|held| held == id)) {
            self.put(&shared, &mut count, "control", vec![("idQ", format!("mso:{id}")), ("visible", "false".into())]);
        }
    }

    fn tabs(&mut self, base: &RibbonProfile, tree: &Tree, ribbon: &mut u32) {
        let unchanged = Tree::of(base, None);
        let mut tabs = None;
        for (tab, at) in in_file_order(&tree.tabs, &unchanged.tabs, |tab| &tab.id) {
            let before = unchanged.tabs.iter().find(|held| held.id == tab.id);
            let mut attributes = identity(&tab.id);
            let named = attributes.len();
            if before.is_none_or(|before| before.label != tab.label) {
                attributes.push(("label", tab.label.clone()));
            }
            attributes.extend(at);
            if before.map_or(!tab.visible, |before| before.visible != tab.visible) {
                attributes.push(("visible", tab.visible.to_string()));
            }
            let edits = self.edits.len();
            let (path, mut count) = {
                let held = tabs.get_or_insert_with(|| (self.put(&[0], ribbon, "tabs", Vec::new()), 0));
                (self.put(&held.0, &mut held.1, "tab", attributes.clone()), 0)
            };
            let started = self.edits.len();
            self.groups(base, tree, tab, before, &path, &mut count);
            if attributes.len() == named && self.edits.len() == started {
                // The tab is as it came. `tabs` goes again with its first tab.
                self.edits.truncate(edits);
                match &mut tabs {
                    Some((_, 1)) => {
                        tabs = None;
                        *ribbon -= 1;
                    }
                    Some((_, count)) => *count -= 1,
                    None => {}
                }
            }
        }
    }

    fn groups(&mut self, base: &RibbonProfile, tree: &Tree, tab: &Tab, before: Option<&Tab>, path: &[u32], count: &mut u32) {
        let held = before.map_or(&[][..], |before| &before.groups);
        let kept: Vec<Group> = held.iter().filter(|group| tab.groups.iter().any(|now| now.id == group.id)).cloned().collect();
        for (group, at) in in_file_order(&tab.groups, &kept, |group| &group.id) {
            let before = kept.iter().find(|held| held.id == group.id);
            let mut attributes = identity(&group.id);
            let named = attributes.len();
            if before.is_none_or(|before| before.label != group.label) {
                attributes.push(("label", group.label.clone()));
            }
            attributes.extend(at);
            if attributes.len() == named {
                continue;
            }
            if attributes[0].0 == "idQ" && source(&group.id) != Source::BuiltIn {
                self.notes.push(format!("The group {} is not one of Excel's", group.label));
                continue;
            }
            if group.own {
                attributes.push(("autoScale", "true".into()));
            }
            let path = self.put(path, count, "group", attributes);
            let mut count = 0;
            for item in &group.items {
                self.item(base, tree, item, &path, &mut count);
            }
        }
        for group in held.iter().filter(|group| !tab.groups.iter().any(|now| now.id == group.id)) {
            if source(&group.id) == Source::BuiltIn {
                self.put(path, count, "group", vec![("idQ", format!("mso:{}", group.id)), ("visible", "false".into())]);
            }
        }
    }

    fn item(&mut self, base: &RibbonProfile, tree: &Tree, item: &Item, path: &[u32], count: &mut u32) {
        let id = match tree.controls.get(&item.id) {
            Some(own) => own.command.as_deref().and_then(|command| office_id(base, command, &own.args)),
            None => Some(item.id.clone()).filter(|id| source(id) == Source::BuiltIn),
        };
        let Some(id) = id else {
            self.notes.push(format!("{} is not one of Excel's commands", item.label));
            return;
        };
        let mut attributes = vec![("idQ", format!("mso:{id}"))];
        if base.nodes.get(&id).is_some_and(|def| def.label != item.label) {
            attributes.push(("label", item.label.clone()));
        }
        attributes.push(("visible", "true".into()));
        self.put(path, count, "control", attributes);
    }
}

/// The attribute that names a tab or a group: its own `id`, or Office's in the file's namespace.
fn identity(id: &str) -> Vec<(&'static str, String)> {
    vec![match id.strip_prefix(PERSON).and_then(|rest| rest.strip_prefix(':')) {
        Some(own) => ("id", own.to_owned()),
        None => ("idQ", format!("mso:{id}")),
    }]
}

/// The elements as a file lists them, each with where it asks to be put. Office's own come first, each that moved
/// after the one of Office's before it. The person's own come next, each before the next one of Office's, as Excel
/// writes them; without one it goes last.
fn in_file_order<'a, T>(now: &'a [T], was: &[T], id: impl Fn(&T) -> &str) -> Vec<(&'a T, Option<(&'static str, String)>)> {
    let own = |held: &T| source(id(held)) == Source::Provider(PERSON);
    let theirs = |held: &&T| source(id(held)) == Source::BuiltIn;
    let office: Vec<&T> = now.iter().filter(theirs).collect();
    let was: Vec<&T> = was.iter().filter(theirs).collect();
    let moved = !office.iter().map(|held| id(held)).eq(was.iter().map(|held| id(held)));
    let mut listed: Vec<_> = office.iter().enumerate().map(|(index, held)| {
        let at = moved.then(|| match index.checked_sub(1) {
            Some(before) => Some(("insertAfterQ", format!("mso:{}", id(office[before])))),
            None => was.first().filter(|first| id(first) != id(held)).map(|first| ("insertBeforeQ", format!("mso:{}", id(first)))),
        }).flatten();
        (*held, at)
    }).collect();
    listed.extend(now.iter().enumerate().filter(|(_, held)| own(held)).map(|(index, held)| {
        let next = now[index..].iter().find(|held| source(id(held)) == Source::BuiltIn);
        (held, next.map(|next| ("insertBeforeQ", format!("mso:{}", id(next)))))
    }));
    // A group of ours stands where it stood, and is there for its new name to be reported.
    listed.extend(now.iter().filter(|held| !own(held) && !theirs(held)).map(|held| (held, None)));
    listed
}

/// Office's name of a command: the control of the main tabs that runs it, or any other.
fn office_id(base: &RibbonProfile, command: &str, args: &Value) -> Option<String> {
    let runs = |id: &str| source(id) == Source::BuiltIn
        && base.nodes.get(id).is_some_and(|def| def.command.as_deref() == Some(command) && def.args == *args);
    fn placed<'a>(places: &'a [Placement], runs: &impl Fn(&str) -> bool) -> Option<&'a str> {
        places.iter().find_map(|place| runs(&place.def).then_some(place.def.as_str()).or_else(|| placed(&place.children, runs)))
    }
    let listed = LISTED.iter().find(|(_, held)| *held == command && args.is_null()).map(|(id, _)| *id);
    listed.or_else(|| placed(&base.tabs, &runs)).or_else(|| base.nodes.keys().map(String::as_str).find(|id| runs(id))).map(str::to_owned)
}

/// What a person changed, as the edits of the [`EMPTY`] file. Without a toolbar of the person's the file names none.
pub fn exported(layer: Option<&Layer>, toolbar: Option<&Qat>) -> Exported {
    let base = RibbonProfile::excel();
    let mut out = Exported::default();
    let mut ribbon = 0;
    if let Some(toolbar) = toolbar {
        out.toolbar(base, toolbar, &mut ribbon);
    }
    out.tabs(base, &Tree::of(base, layer), &mut ribbon);
    out
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use calc_skin::UiToolbar;

    use super::*;

    fn item(element: &str, id: UiName) -> UiItem {
        UiItem { path: Vec::new(), element: element.to_owned(), id: Some(id), at: None, visible: None, label: None, keytip: None, image: None, children: Vec::new() }
    }

    fn built_in(element: &str, id: &str) -> UiItem {
        item(element, UiName::BuiltIn(id.to_owned()))
    }

    fn tab_keys(profile: &RibbonProfile) -> Vec<&str> {
        profile.tabs.iter().map(|tab| tab.def.as_str()).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__a_file_that_hides_one_tab_hides_that_tab_and_changes_nothing_else() {
        let base = RibbonProfile::excel();
        let file = UiCustomization { tabs: vec![UiItem { visible: Some(false), ..built_in("tab", "TabInsert") }], ..UiCustomization::default() };
        let read = imported(&file, base);
        assert_eq!(read.notes, Vec::<String>::new());
        assert_eq!(read.toolbar, None, "a file without a toolbar leaves the toolbar alone");
        let applied = apply(base, &[read.layer]);
        assert_eq!(applied.faults, Vec::new());
        let expected: Vec<&str> = tab_keys(base).into_iter().filter(|tab| *tab != "TabInsert").collect();
        assert_eq!(tab_keys(&applied.profile), expected);
        let mut with_insert = applied.profile.clone();
        with_insert.tabs = base.tabs.clone();
        assert_eq!(&with_insert, base, "only the tab list differs");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__a_files_own_tab_with_built_in_commands_is_placed_and_its_commands_run_ours() {
        let base = RibbonProfile::excel();
        let group = UiItem {
            label: Some("Mine".to_owned()),
            children: vec![built_in("control", "Bold"), built_in("control", "NoSuchControlAnywhere")],
            ..item("group", UiName::Custom("mso_c2.1".to_owned()))
        };
        let tab = UiItem {
            label: Some("My Tab".to_owned()),
            keytip: Some("bk".to_owned()),
            at: Some(UiAnchor::After(UiName::BuiltIn("TabHome".to_owned()))),
            children: vec![group],
            ..item("tab", UiName::Custom("mso_c1.1".to_owned()))
        };
        let read = imported(&UiCustomization { tabs: vec![tab], ..UiCustomization::default() }, base);
        assert_eq!(read.notes, Vec::<String>::new());
        assert_eq!(read.layer.tabs[0].keytip.as_deref(), Some("B K"));
        let applied = apply(base, &[read.layer]);
        // The control Office does not have is refused by name; everything else is placed.
        assert_eq!(applied.faults.len(), 1, "{:?}", applied.faults);
        assert!(applied.faults[0].reason.contains("NoSuchControlAnywhere"), "{:?}", applied.faults);
        let tabs = tab_keys(&applied.profile);
        let home = tabs.iter().position(|tab| *tab == "TabHome").unwrap();
        assert_eq!(tabs[home + 1], "person:mso_c1.1");
        let mine = &applied.profile.tabs[home + 1];
        assert_eq!(mine.label.as_deref(), Some("My Tab"));
        assert_eq!(mine.children.len(), 1);
        let bold: Vec<&str> = mine.children[0].children.iter().map(|place| place.def.as_str()).collect();
        assert_eq!(bold, ["Bold"]);
        assert_eq!(applied.profile.command_for("Bold"), base.command_for("Bold"));
        assert!(base.command_for("Bold").is_some());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__the_files_toolbar_becomes_places_of_our_commands_and_says_what_it_left_out() {
        let base = RibbonProfile::excel();
        let bold = base.command_for("Bold").unwrap().to_owned();
        let shared = vec![
            built_in("control", "Bold"),
            UiItem { id: None, ..built_in("separator", "") },
            UiItem { visible: Some(false), ..built_in("control", "Bold") },
            built_in("control", "NoSuchControlAnywhere"),
            item("button", UiName::Custom("mine".to_owned())),
        ];
        let file = UiCustomization { toolbar: Some(UiToolbar { shared, document: Vec::new() }), ..UiCustomization::default() };
        let read = imported(&file, base);
        let toolbar = read.toolbar.unwrap();
        assert_eq!(toolbar.len(), 2);
        assert_eq!((toolbar[0].command.as_str(), toolbar[0].separator), (bold.as_str(), false));
        assert!(toolbar[1].separator);
        assert_eq!(crate::qat::faults(&toolbar, "toolbar"), Vec::<String>::new());
        assert_eq!(read.notes.len(), 3, "{:?}", read.notes);
        assert!(read.notes[0].contains("already"));
        assert!(read.notes[1].contains("NoSuchControlAnywhere"));
        assert!(read.notes[2].contains("the file's own"));
        assert!(read.book.is_empty());
        // An empty toolbar element is a toolbar with nothing on it, not "no word about the toolbar".
        let empty = UiCustomization { toolbar: Some(UiToolbar::default()), ..UiCustomization::default() };
        assert_eq!(imported(&empty, base).toolbar, Some(Vec::new()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__a_new_views_copy_of_the_ribbon_takes_the_files_changes_and_is_still_a_ribbon_a_view_may_have() {
        use crate::starters::Starter;
        use crate::view::{self, Known};
        let group = UiItem {
            label: Some("Mine".to_owned()),
            children: vec![built_in("control", "Bold")],
            ..item("group", UiName::Custom("mso_c2.EE0C2".to_owned()))
        };
        let tab = UiItem { label: Some("My Tab".to_owned()), children: vec![group], ..item("tab", UiName::Custom("mso_c1.EE0C1".to_owned())) };
        let file = UiCustomization {
            tabs: vec![UiItem { visible: Some(false), ..built_in("tab", "TabInsert") }, tab],
            toolbar: Some(UiToolbar { shared: vec![built_in("control", "Bold")], document: Vec::new() }),
            ..UiCustomization::default()
        };
        let (ribbon, notes) = excel_with(&file);
        // The file gives its own tab no key tip. Which keys Excel gives such a tab is not measured, so it has none.
        assert_eq!(notes, [
            "The file's Quick Access Toolbar is not part of a view and was not taken (commands of ours on it: 1)",
            "person.mso_c1.ee0c1.keytip: Without a key tip, no keys reach what is inside",
        ]);
        let plain = RibbonProfile::excel().snapshot();
        let labels = |ribbon: &ViewRibbon| ribbon.tabs.iter().map(|tab| tab.label.clone()).collect::<Vec<_>>();
        let mut expected: Vec<String> = labels(&plain).into_iter().filter(|label| label != "Insert").collect();
        expected.push("My Tab".to_owned());
        assert_eq!(labels(&ribbon), expected);
        let mine = ribbon.tabs.last().unwrap();
        let bold = RibbonProfile::excel().command_for("Bold").unwrap();
        fn commands(nodes: &[crate::nodes::CommandNode], out: &mut Vec<String>) {
            for node in nodes {
                out.extend(node.command.clone());
                commands(&node.children, out);
            }
        }
        let mut ran = Vec::new();
        commands(&mine.items, &mut ran);
        assert_eq!(ran, [bold]);
        assert_ne!(ribbon.revision, plain.revision, "the copy counts as changed");
        // The view with this ribbon has no fault that the plain starter has not.
        let blocks = crate::blocks::Blocks::default();
        let mut view = Starter::ExcelRibbon.view(calc_skin::ViewId("custom.mine".into()));
        let before = view::check(&view, Known::blocks(&blocks));
        view.chrome.ribbon = Some(ribbon);
        assert_eq!(view::check(&view, Known::blocks(&blocks)), before);
    }

    /// The file that the edits make, as the host would say it. Only inserts are written.
    fn said(edits: &[UiEdit]) -> UiCustomization {
        let mut root = UiItem { children: vec![UiItem { id: None, ..built_in("ribbon", "") }], id: None, ..built_in("customUI", "") };
        let name = |value: &str| UiName::BuiltIn(value.strip_prefix("mso:").unwrap().to_owned());
        for edit in edits {
            let UiEdit::Insert { parent, index, element, attributes } = edit else { panic!("{edit:?}") };
            let held = parent.iter().fold(&mut root, |held, at| &mut held.children[*at as usize]);
            let value = |name: &str| attributes.iter().find(|(held, _)| held == name).map(|(_, value)| value.as_str());
            assert_eq!(held.children.len(), *index as usize);
            held.children.push(UiItem {
                id: value("idQ").map(name).or_else(|| value("id").map(|id| UiName::Custom(id.to_owned()))),
                at: value("insertBeforeQ").map(|id| UiAnchor::Before(name(id))).or_else(|| value("insertAfterQ").map(|id| UiAnchor::After(name(id)))),
                visible: value("visible").map(|visible| visible == "true"),
                label: value("label").map(str::to_owned),
                ..built_in(element, "")
            });
        }
        let mut file = UiCustomization::default();
        for part in root.children.remove(0).children {
            match part.element.as_str() {
                "qat" => file.toolbar = Some(UiToolbar { shared: part.children.into_iter().next().unwrap().children, document: Vec::new() }),
                _ => file.tabs = part.children,
            }
        }
        file
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_vmj0r__what_a_person_changed_is_written_and_read_back_the_same() {
        let base = RibbonProfile::excel();
        assert_eq!(exported(None, None), Exported::default(), "nothing changed, nothing written");
        let mut tree = Tree::of(base, None);
        let at = |tree: &Tree, id: &str| tree.tabs.iter().position(|tab| tab.id == id).unwrap();
        let developer = at(&tree, "TabDeveloper");
        tree.tabs[developer].visible = true;
        let insert = at(&tree, "TabInsert");
        tree.tabs[insert].label = "Put in".into();
        tree.tabs.swap(insert, insert + 1);
        let home = at(&tree, "TabHome");
        tree.tabs[home].groups.remove(0);
        tree.new_group(home, Some(0));
        let mine = tree.new_tab(home);
        let other = tree.new_tab(mine);
        tree.tabs[other].label = "Other".into();
        tree.add(mine, 0, None, Item { id: "Bold".into(), label: "Heavy".into() }, None).unwrap();
        tree.add(mine, 0, None, Item { id: String::new(), label: "Undo".into() }, Some(("edit.undo", Value::Null))).unwrap();
        tree.add(mine, 0, None, Item { id: String::new(), label: "Ours".into() }, Some(("no.such-office-command", Value::Null))).unwrap();
        let layer = tree.layer(base).unwrap();
        let mut toolbar = Qat::default();
        toolbar.insert_separator(1);
        toolbar.add(base.command_for("Bold").unwrap(), Value::Null);
        let written = exported(Some(&layer), Some(&toolbar));
        assert_eq!(written.notes, ["Ours is not one of Excel's commands"]);

        let (read, places, notes) = taken(&said(&written.edits));
        assert_eq!(notes, Vec::<String>::new());
        let read = Tree::of(base, read.as_ref());
        // The names of the person's own tabs are kept, and the one command Office does not have is gone.
        tree.tabs[mine].groups[0].items.pop();
        let shape = |tree: &Tree| tree.tabs.iter().map(|tab| {
            let groups: Vec<_> = tab.groups.iter()
                .map(|group| (group.id.clone(), group.label.clone(), group.items.iter().map(|item| item.label.clone()).collect::<Vec<_>>())).collect();
            (tab.id.clone(), tab.label.clone(), tab.visible, groups)
        }).collect::<Vec<_>>();
        assert_eq!(shape(&read), shape(&tree));
        let shown = |places: &[QatPlacement]| places.iter().filter(|place| !place.hidden).map(|place| (place.command.clone(), place.separator)).collect::<Vec<_>>();
        assert_eq!(shown(&places.unwrap()), shown(&toolbar.placements));
    }
}
