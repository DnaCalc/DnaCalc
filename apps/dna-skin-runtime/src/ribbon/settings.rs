//! A person's Excel settings file, as changes to our ribbon and Quick Access Toolbar.
//!
//! The host reads `Excel.officeUI` or an exported `.exportedUI` and tells what it says
//! ([`calc_skin::UiCustomization`]). [`imported`] turns that into a [`Layer`] for [`super::customize::apply`]
//! and into toolbar places. It runs nothing: a control of the file that stands for no command of ours stays
//! in the layer, where the profile draws it as not built, and is left out of the toolbar with a note.
//!
//! Nothing is lost in silence: every item that could not be taken as it stands is in [`Imported::notes`].

use calc_skin::{UiAnchor, UiCustomization, UiItem, UiName, ViewRibbon};
use serde_json::json;

use super::customize::{Anchor, Entry, Layer, apply};
use super::{ControlDef, ControlKind, RibbonProfile};
use crate::qat::QatPlacement;

/// The namespace of what a person's own file names for itself.
pub const PERSON: &str = "person";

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

fn entries(items: &[UiItem], at: &str, notes: &mut Vec<String>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let at = format!("{at}[{index}]");
        let Some(name) = &item.id else {
            // A separator or a box between controls: our groups are laid out by the profile.
            notes.push(format!("{at}: a {} without a name is not placed", item.element));
            continue;
        };
        let id = id(name);
        let control = match name {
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
            children: entries(&item.children, &format!("{at}.children"), notes),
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
        let Some(command) = profile.command_for(id) else {
            notes.push(format!("{at}: {id} has no command here yet, so it is not on the toolbar"));
            continue;
        };
        if out.iter().any(|place| !place.separator && place.command == command) {
            notes.push(format!("{at}: {id} runs {command}, which is on the toolbar already"));
            continue;
        }
        out.push(QatPlacement { hidden: item.visible == Some(false), ..QatPlacement::command(&key, command) });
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
        tabs: entries(&file.tabs, "tabs", &mut notes),
        contextual: file.contextual.iter().map(|(set, tabs)| (set.clone(), entries(tabs, &format!("contextual.{set}"), &mut notes))).collect(),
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
}
