//! `CommandBars.GetEnabledMso`, `GetVisibleMso` and `GetPressedMso`: what an add-in asks of Excel's own ribbon controls
//! by their Office names. Whether a control exists is known here. What depends on the selection or on what was done
//! before is known only to the page, and is refused by name. `ExecuteMso` hands a command to that page, which runs it when
//! the macro has ended or asks something, as it presses the keys that a macro sends (send_keys.rs).

use super::*;
use calc_object_model::descriptor::Need;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const NAMES: &str = include_str!("../../data/office-controls.txt");

struct Control {
    name: &'static str,
    /// It is always on the ribbon.
    always: bool,
    /// The page has its command.
    runs: bool,
    caption: &'static str,
}

/// Every control by its name in small letters.
static CONTROLS: LazyLock<BTreeMap<String, Control>> = LazyLock::new(|| {
    NAMES.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut fields = line.split('\t');
        let (name, runs, caption) = (fields.next()?, fields.next()? == "x", fields.next()?);
        let (name, always) = name.strip_prefix('-').map_or((name, true), |name| (name, false));
        Some((name.to_ascii_lowercase(), Control { name, always, runs, caption }))
    }).collect()
});

/// What a Guarded macro may run: it changes only how this window's ribbon stands.
const HARMLESS: [&str; 1] = ["MinimizeRibbon"];

/// On or off by what can be undone, as pasting is by the clipboard.
const BY_STATE: [&str; 3] = ["undo", "redo", "repeat"];

impl WorkbookAutomation {
    /// `None`: not a question of these.
    pub(super) fn office_control(&self, call: &Call<'_>) -> Option<Reply> {
        let member = call.member.name.as_str();
        if !matches!(member, "GetEnabledMso" | "GetVisibleMso" | "GetPressedMso" | "GetLabelMso" | "ExecuteMso") {
            return None;
        }
        let [name] = call.args.as_slice() else { return Some(Err(geometry::bad_count())) };
        let Some(name) = name.as_text() else { return Some(Err(geometry::type_mismatch())) };
        let id = name.to_ascii_lowercase();
        let Some(control) = CONTROLS.get(&id) else {
            return Some(Err(AutoError::excel(5, "Invalid procedure call or argument")));
        };
        let refused = || Err(AutoError::not_modelled(format!("CommandBars.{member}(\"{name}\")"), "dc-1r82v"));
        Some(match member {
            "GetPressedMso" => self.pressed_control(&id).unwrap_or_else(refused),
            "GetLabelMso" if !control.caption.is_empty() => Ok(AutoValue::text(control.caption)),
            "ExecuteMso" if control.runs => self.execute_control(control),
            "GetLabelMso" | "ExecuteMso" => refused(),
            _ if !control.always => refused(),
            "GetVisibleMso" => Ok(AutoValue::Bool(true)),
            _ if id.starts_with("paste") || BY_STATE.contains(&id.as_str()) => refused(),
            // Excel turns these off while a cell is edited or a dialog is open. No macro or add-in is asked anything then.
            _ => Ok(AutoValue::Bool(true)),
        })
    }

    fn execute_control(&self, control: &Control) -> Reply {
        let harmless = HARMLESS.contains(&control.name);
        // The level of the workbook's macros, which the policy of the object model does not know.
        if self.host.runs_guarded() && !harmless {
            return Err(AutoError::excel(70, "Permission denied"));
        }
        if !self.runtime().send_command(control.name) && !harmless {
            return Err(AutoError::NotAvailableHere {
                capability: Need::Keys,
                route: Some("DNA Calc desktop"),
                subject: format!("CommandBars.ExecuteMso(\"{}\")", control.name),
            });
        }
        Ok(AutoValue::Empty)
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
        let list: Vec<_> = super::NAMES.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(list.iter().filter_map(|line| line.split('\t').next()).collect::<Vec<_>>(), names);
        // Its commands too.
        let ribbon: serde_json::Value = serde_json::from_str(include_str!("../../../../apps/dna-skin-runtime/data/excel-365-win-en-us.ribbon.json")).unwrap();
        for line in list {
            let fields: Vec<_> = line.split('\t').collect();
            let command = &ribbon["nodes"][fields[0].trim_start_matches('-')]["command"];
            assert_eq!(fields[1] == "x", command.is_string(), "{line}");
        }
    }
}
