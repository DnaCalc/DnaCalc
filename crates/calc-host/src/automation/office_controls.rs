//! `CommandBars.GetEnabledMso`, `GetVisibleMso` and `GetPressedMso`: what an add-in asks of Excel's own ribbon controls
//! by their Office names. Whether a control exists is known here. What depends on the selection or on what was done
//! before is known only to the page, and is refused by name.

use super::*;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const NAMES: &str = include_str!("../../data/office-controls.txt");

/// Every control by its name in small letters: whether it is always on the ribbon.
static CONTROLS: LazyLock<BTreeMap<String, bool>> = LazyLock::new(|| {
    NAMES.lines().filter(|line| !line.starts_with('#')).map(|line| match line.strip_prefix('-') {
        Some(name) => (name.to_ascii_lowercase(), false),
        None => (line.to_ascii_lowercase(), true),
    }).collect()
});

/// On or off by what can be undone, as pasting is by the clipboard.
const BY_STATE: [&str; 3] = ["undo", "redo", "repeat"];

impl WorkbookAutomation {
    /// `None`: not a question of these.
    pub(super) fn office_control(&self, call: &Call<'_>) -> Option<Reply> {
        let member = call.member.name.as_str();
        if !matches!(member, "GetEnabledMso" | "GetVisibleMso" | "GetPressedMso") {
            return None;
        }
        let [name] = call.args.as_slice() else { return Some(Err(geometry::bad_count())) };
        let Some(name) = name.as_text() else { return Some(Err(geometry::type_mismatch())) };
        let id = name.to_ascii_lowercase();
        let Some(always) = CONTROLS.get(&id).copied() else {
            return Some(Err(AutoError::excel(5, "Invalid procedure call or argument")));
        };
        let refused = || Err(AutoError::not_modelled(format!("CommandBars.{member}(\"{name}\")"), "dc-1r82v"));
        Some(match member {
            "GetPressedMso" => self.pressed_control(&id).unwrap_or_else(refused),
            _ if !always => refused(),
            "GetVisibleMso" => Ok(AutoValue::Bool(true)),
            _ if id.starts_with("paste") || BY_STATE.contains(&id.as_str()) => refused(),
            // Excel turns these off while a cell is edited or a dialog is open. No macro or add-in is asked anything then.
            _ => Ok(AutoValue::Bool(true)),
        })
    }

    /// What the active cell says of a button of the Home tab.
    fn pressed_control(&self, id: &str) -> Option<Reply> {
        let (of, member, wanted) = match id {
            "bold" => (Some("Font"), "Bold", None),
            "italic" => (Some("Font"), "Italic", None),
            "wraptext" => (None, "WrapText", None),
            "alignleft" => (None, "HorizontalAlignment", Some(-4131)),
            "aligncenter" => (None, "HorizontalAlignment", Some(-4108)),
            "alignright" => (None, "HorizontalAlignment", Some(-4152)),
            _ => return None,
        };
        let ask = || {
            let AutoValue::Object(cell) = self.invoke_named(&self.application(), "ActiveCell", InvokeKind::Get, &[])? else {
                return Ok(AutoValue::Bool(false));
            };
            let object = match of {
                Some(part) => match self.invoke_named(&cell, part, InvokeKind::Get, &[])? {
                    AutoValue::Object(part) => part,
                    _ => return Err(AutoError::Disconnected),
                },
                None => cell,
            };
            let said = self.invoke_named(&object, member, InvokeKind::Get, &[])?;
            Ok(AutoValue::Bool(match wanted {
                Some(wanted) => geometry::integer(&said).is_ok_and(|said| said == wanted),
                None => geometry::boolean(&said).unwrap_or(false),
            }))
        };
        Some(ask())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    /// The list follows the page's, which has their places too.
    #[test]
    fn the_names_are_those_of_the_ribbon() {
        let mut always = std::collections::BTreeSet::new();
        let mut selected = always.clone();
        for line in include_str!("../../../../apps/dna-skin-runtime/data/excel-365.controls.tsv").lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = line.split('\t').collect();
            if fields[2] != "-" {
                if matches!(fields[0], "contextual" | "context") { &mut selected } else { &mut always }.insert(fields[2]);
            }
        }
        let names: Vec<_> = always.union(&selected).map(|name| if always.contains(name) { (*name).to_owned() } else { format!("-{name}") }).collect();
        assert_eq!(super::NAMES.lines().filter(|line| !line.starts_with('#')).collect::<Vec<_>>(), names);
    }
}
