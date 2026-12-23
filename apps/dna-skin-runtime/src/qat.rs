//! The Quick Access Toolbar as data: an ordered list of placements that a person arranges, kept with their own
//! settings, and the slots a window shows of it. The buttons, the digits after Alt and the tips are all read
//! from [`Qat::shown`], so they cannot disagree. Ctrl+Z and Ctrl+Y are key bindings and do not come from here.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the toolbar stands: in the title bar above the ribbon, or in a row of its own below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QatPosition {
    #[default]
    Above,
    Below,
}

/// Whose a placement is: the person's, in every workbook, or the open workbook's alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QatScope {
    Shared,
    Book,
}

/// One place on the toolbar: a command with the arguments it is run with, or a separator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QatPlacement {
    /// Names the place, once in its list. An edit says which place it means with this.
    pub key: String,
    /// The command the place runs, by the name it is registered under. Empty for a separator.
    #[serde(rename = "ref", default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub args: Value,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub separator: bool,
    /// Kept in the list and not shown, so that it comes back where it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl QatPlacement {
    pub fn command(key: &str, command: &str) -> Self {
        Self { key: key.into(), command: command.into(), args: Value::Null, separator: false, hidden: false }
    }
}

/// A person's toolbar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Qat {
    #[serde(default)]
    pub position: QatPosition,
    pub placements: Vec<QatPlacement>,
}

impl Default for Qat {
    /// Save, Undo and Redo.
    fn default() -> Self {
        Self {
            position: QatPosition::Above,
            placements: vec![
                QatPlacement::command("save", "file.save"),
                QatPlacement::command("undo", "edit.undo"),
                QatPlacement::command("redo", "edit.redo"),
            ],
        }
    }
}

/// What the toolbar's own menu lists, in Excel's order and by its names. Excel's list has AutoSave, Email, Quick
/// Print, Spelling and Touch/Mouse Mode too, which are not commands here.
pub const LISTED: [(&str, &str); 8] = [
    ("file.new", "New"),
    ("file.open", "Open"),
    ("file.save", "Save"),
    ("file.print", "Print Preview and Print"),
    ("edit.undo", "Undo"),
    ("edit.redo", "Redo"),
    ("classic.sort-ascending", "Sort Ascending"),
    ("classic.sort-descending", "Sort Descending"),
];

/// One thing a window shows on the toolbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QatSlot {
    pub placement: QatPlacement,
    pub scope: QatScope,
    /// The key after Alt that runs it: `1` to `9` for the first nine commands shown. A separator has none.
    pub tip: Option<String>,
}

/// How many commands have keys after Alt: 1 to 9, then 09 down to 01, then 0A to 0Z, as Excel 16.0.20625 shows
/// them (docs/research, dc-sun2w). What Excel shows past 0Z is not measured, so later commands have none.
pub const TIPS: usize = 9 + 9 + 26;

/// The keys of the command at a place counted from 1, with a space between two keys.
pub fn tip(place: usize) -> Option<String> {
    match place {
        1..=9 => Some(place.to_string()),
        10..=18 => Some(format!("0 {}", 19 - place)),
        19..=TIPS => Some(format!("0 {}", (b'A' + (place - 19) as u8) as char)),
        _ => None,
    }
}

/// What is wrong with a list of placements, each at its place.
pub fn faults(placements: &[QatPlacement], at: &str) -> Vec<String> {
    let mut faults = Vec::new();
    for (index, placement) in placements.iter().enumerate() {
        let path = format!("{at}[{index}]");
        if placement.key.is_empty() {
            faults.push(format!("{path}.key · A place needs a key"));
        } else if placements[..index].iter().any(|earlier| earlier.key == placement.key) {
            faults.push(format!("{path}.key · {} is there already", placement.key));
        }
        match (placement.separator, placement.command.is_empty()) {
            (true, false) => faults.push(format!("{path}.ref · A separator runs no command")),
            (false, true) => faults.push(format!("{path}.ref · A place that is not a separator names a command")),
            _ => {}
        }
        if placement.separator && !placement.args.is_null() {
            faults.push(format!("{path}.args · A separator takes no arguments"));
        }
    }
    faults
}

impl Qat {
    pub fn faults(&self) -> Vec<String> {
        faults(&self.placements, "placements")
    }

    /// What a window shows, in order: the person's places, then the open workbook's. A place whose command no
    /// provider offers now is left out, and comes back with its provider. A separator shows only between two
    /// commands that show.
    pub fn shown(&self, book: &[QatPlacement], available: &dyn Fn(&str) -> bool) -> Vec<QatSlot> {
        let all = self.placements.iter().map(|placement| (placement, QatScope::Shared))
            .chain(book.iter().map(|placement| (placement, QatScope::Book)));
        let mut slots: Vec<QatSlot> = Vec::new();
        let mut commands = 0;
        for (placement, scope) in all {
            if placement.hidden {
                continue;
            }
            if placement.separator {
                if slots.last().is_some_and(|last| !last.placement.separator) {
                    slots.push(QatSlot { placement: placement.clone(), scope, tip: None });
                }
            } else if available(&placement.command) {
                commands += 1;
                let tip = tip(commands);
                slots.push(QatSlot { placement: placement.clone(), scope, tip });
            }
        }
        if slots.last().is_some_and(|last| last.placement.separator) {
            slots.pop();
        }
        slots
    }

    fn place(&self, key: &str) -> Result<usize, String> {
        self.placements.iter().position(|placement| placement.key == key)
            .ok_or_else(|| format!("The Quick Access Toolbar has no place {key}"))
    }

    /// Puts a place at `index` of the list as it is without that place. Past the end is the end.
    pub fn move_to(&mut self, key: &str, index: usize) -> Result<(), String> {
        let from = self.place(key)?;
        let placement = self.placements.remove(from);
        let index = index.min(self.placements.len());
        self.placements.insert(index, placement);
        Ok(())
    }

    /// A new key for this list from a wanted one.
    fn free_key(&self, wanted: &str) -> String {
        let taken = |key: &str| self.placements.iter().any(|placement| placement.key == key);
        if !taken(wanted) {
            return wanted.to_owned();
        }
        (2usize..).map(|n| format!("{wanted}-{n}")).find(|key| !taken(key)).expect("some number is free")
    }

    /// A separator before the place now at `index`. Its key is returned.
    pub fn insert_separator(&mut self, index: usize) -> String {
        let key = self.free_key("separator");
        let placement = QatPlacement { key: key.clone(), command: String::new(), args: Value::Null, separator: true, hidden: false };
        self.placements.insert(index.min(self.placements.len()), placement);
        key
    }

    /// A command at the end. A command that is there with the same arguments is shown again and not added twice.
    pub fn add(&mut self, command: &str, args: Value) -> String {
        if let Some(there) = self.placements.iter_mut().find(|placement| placement.command == command && placement.args == args) {
            there.hidden = false;
            return there.key.clone();
        }
        let key = self.free_key(command);
        self.placements.push(QatPlacement { key: key.clone(), command: command.into(), args, separator: false, hidden: false });
        key
    }

    pub fn set_hidden(&mut self, key: &str, hidden: bool) -> Result<(), String> {
        let at = self.place(key)?;
        self.placements[at].hidden = hidden;
        Ok(())
    }

    pub fn remove(&mut self, key: &str) -> Result<QatPlacement, String> {
        let at = self.place(key)?;
        Ok(self.placements.remove(at))
    }
}

/// The slot a digit after Alt runs.
pub fn at_tip<'a>(slots: &'a [QatSlot], tip: &str) -> Option<&'a QatSlot> {
    slots.iter().find(|slot| slot.tip.as_deref() == Some(tip))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(slots: &[QatSlot]) -> Vec<String> {
        slots.iter().map(|slot| match (&slot.tip, slot.placement.separator) {
            (_, true) => "|".to_owned(),
            (Some(tip), _) => format!("{tip}:{}", slot.placement.command),
            (None, _) => format!("-:{}", slot.placement.command),
        }).collect()
    }

    const ALL: &dyn Fn(&str) -> bool = &|_| true;

    /// The exit of U2.05, on the data: Redo first, a separator, an action hidden; the digits follow what shows.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sun2w__the_digits_follow_the_order_that_shows() {
        let mut qat = Qat::default();
        assert_eq!(order(&qat.shown(&[], ALL)), ["1:file.save", "2:edit.undo", "3:edit.redo"]);
        qat.move_to("redo", 0).unwrap();
        let separator = qat.insert_separator(1);
        assert_eq!(order(&qat.shown(&[], ALL)), ["1:edit.redo", "|", "2:file.save", "3:edit.undo"]);
        qat.set_hidden("save", true).unwrap();
        assert_eq!(order(&qat.shown(&[], ALL)), ["1:edit.redo", "|", "2:edit.undo"]);
        assert_eq!(at_tip(&qat.shown(&[], ALL), "2").map(|slot| slot.placement.command.as_str()), Some("edit.undo"));
        assert_eq!(at_tip(&qat.shown(&[], ALL), "3"), None);
        // A hidden place comes back where it was, and adding its command again shows it and adds nothing.
        assert_eq!(qat.add("file.save", Value::Null), "save");
        assert_eq!(order(&qat.shown(&[], ALL)), ["1:edit.redo", "|", "2:file.save", "3:edit.undo"]);
        // What is saved reads back the same, and says only what differs from an ordinary place.
        let saved = serde_json::to_string(&qat).unwrap();
        assert_eq!(saved, format!(
            r#"{{"position":"above","placements":[{{"key":"redo","ref":"edit.redo"}},{{"key":"{separator}","separator":true}},{{"key":"save","ref":"file.save"}},{{"key":"undo","ref":"edit.undo"}}]}}"#
        ));
        assert_eq!(serde_json::from_str::<Qat>(&saved).unwrap(), qat);
        assert_eq!(qat.move_to("gone", 0), Err("The Quick Access Toolbar has no place gone".into()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sun2w__a_workbooks_places_follow_the_persons_and_go_with_the_workbook_or_its_provider() {
        let qat = Qat::default();
        let book = [QatPlacement::command("refresh", "acme.refresh"), QatPlacement::command("post", "acme.post")];
        let with = qat.shown(&book, ALL);
        assert_eq!(order(&with), ["1:file.save", "2:edit.undo", "3:edit.redo", "4:acme.refresh", "5:acme.post"]);
        assert_eq!(with.iter().map(|slot| slot.scope).collect::<Vec<_>>(),
            [QatScope::Shared, QatScope::Shared, QatScope::Shared, QatScope::Book, QatScope::Book]);
        // Another workbook: the person's order is as it was.
        assert_eq!(order(&qat.shown(&[], ALL)), ["1:file.save", "2:edit.undo", "3:edit.redo"]);
        // The provider of one command goes: its place is not shown, and the digits close up.
        let without = qat.shown(&book, &|command| command != "acme.refresh");
        assert_eq!(order(&without), ["1:file.save", "2:edit.undo", "3:edit.redo", "4:acme.post"]);
        // No separator shows at an end or beside another, whatever is hidden around it.
        let mut spaced = Qat::default();
        spaced.insert_separator(0);
        spaced.insert_separator(2);
        spaced.insert_separator(3);
        spaced.insert_separator(usize::MAX);
        assert_eq!(order(&spaced.shown(&[], ALL)), ["1:file.save", "|", "2:edit.undo", "3:edit.redo"]);
        assert_eq!(order(&spaced.shown(&[], &|command| command == "file.save")), ["1:file.save"]);
        // Past nine commands the keys are 09 down to 01, then 0A to 0Z, as measured in Excel. A workbook's own
        // places go on in the same count, and a separator takes none. After 0Z there are no keys.
        let mut long = Qat::default();
        for n in 0..8 {
            long.add("grid.bold", serde_json::json!(n));
        }
        long.insert_separator(9);
        let book: Vec<QatPlacement> = (0..40).map(|n| QatPlacement::command(&format!("book-{n}"), "edit.undo")).collect();
        let shown: Vec<QatSlot> = long.shown(&book, ALL).into_iter().filter(|slot| !slot.placement.separator).collect();
        let tips = |range: std::ops::Range<usize>| shown[range].iter().map(|slot| slot.tip.clone().unwrap_or_default()).collect::<Vec<_>>().join(",");
        assert_eq!(shown.len(), 51);
        assert_eq!(tips(7..12), "8,9,0 9,0 8,0 7");
        assert_eq!((shown[11].scope, shown[10].scope), (QatScope::Book, QatScope::Shared));
        assert_eq!(tips(16..21), "0 2,0 1,0 A,0 B,0 C");
        assert_eq!(tips(42..46), "0 Y,0 Z,,");
        assert_eq!(at_tip(&shown, "0 A").map(|slot| slot.placement.key.as_str()), Some("book-7"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sun2w__a_list_that_cannot_be_drawn_says_where() {
        let wrong: Qat = serde_json::from_str(r#"{"placements":[
            {"key":"a","ref":"file.save"},{"key":"a","ref":"edit.undo"},{"key":"","ref":"edit.redo"},
            {"key":"s","separator":true,"ref":"edit.redo","args":1},{"key":"n"}]}"#).unwrap();
        assert_eq!(wrong.faults(), [
            "placements[1].key · a is there already",
            "placements[2].key · A place needs a key",
            "placements[3].ref · A separator runs no command",
            "placements[3].args · A separator takes no arguments",
            "placements[4].ref · A place that is not a separator names a command",
        ]);
        assert!(serde_json::from_str::<Qat>(r#"{"placements":[{"key":"a","ref":"file.save","colour":"red"}]}"#).is_err());
        assert!(Qat::default().faults().is_empty());
    }
}
