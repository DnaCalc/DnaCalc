//! `CommandBars.GetEnabledMso`, `GetVisibleMso` and `GetPressedMso`: what an add-in asks of Excel's own ribbon controls
//! by their Office names, which are told apart by case. Whether a control exists is known here. What depends on the
//! selection is known only to the page, and is refused by name. `ExecuteMso` does what macros can do by other members at
//! once, as Excel does. Other commands go to that page, which runs them when the macro has ended or asks something, as it
//! presses the keys that a macro sends (send_keys.rs). `CommandBars("Ribbon")` is the ribbon itself.
//! Answers of Excel 16.0.20729: calc-host-vba tests/fixtures/ribbon-commands.

use super::*;
use calc_object_model::command_bars::CommandBars;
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
    is: Is,
    caption: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
enum Is {
    Button,
    /// It is pressed or not.
    Toggle,
    /// A tab or a group, which only has a caption and can be seen.
    Part,
}

static CONTROLS: LazyLock<BTreeMap<&'static str, Control>> = LazyLock::new(|| {
    NAMES.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut fields = line.split('\t');
        let (name, runs, is, caption) = (fields.next()?, fields.next()? == "x", fields.next()?, fields.next()?);
        let is = match is { "t" => Is::Toggle, "g" => Is::Part, _ => Is::Button };
        let (name, always) = name.strip_prefix('-').map_or((name, true), |name| (name, false));
        Some((name, Control { name, always, runs, is, caption }))
    }).collect()
});

/// What a Guarded macro may run of the page's commands: they change only how this window's ribbon stands.
const HARMLESS: [&str; 1] = ["MinimizeRibbon"];

/// How the ribbon stands by the commands that macros ran.
#[derive(Default)]
pub(crate) struct RibbonState {
    folded: Cell<bool>,
    hidden: Cell<bool>,
    /// Only the line with the tabs' place is left of it, which `HideRibbon` does to a ribbon that shows.
    line: Cell<bool>,
}

fn no_such() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

/// The command can't run now.
fn failed() -> AutoError {
    AutoError::Status(0x8000_4005_u32 as i32)
}

impl WorkbookAutomation {
    /// `None`: not a question of these.
    pub(super) fn office_control(&self, call: &Call<'_>) -> Option<Reply> {
        let member = call.member.name.as_str();
        if !matches!(member, "GetEnabledMso" | "GetVisibleMso" | "GetPressedMso" | "GetLabelMso" | "ExecuteMso") {
            return None;
        }
        let [name] = call.args.as_slice() else { return Some(Err(geometry::bad_count())) };
        let Some(name) = name.as_text() else { return Some(Err(geometry::type_mismatch())) };
        let Some(control) = CONTROLS.get(name.as_str()) else { return Some(Err(no_such())) };
        let refused = || Err(AutoError::not_modelled(format!("CommandBars.{member}(\"{name}\")"), "dc-1r82v"));
        Some(match member {
            "GetLabelMso" if !control.caption.is_empty() => Ok(AutoValue::text(control.caption)),
            "GetVisibleMso" if control.always => Ok(AutoValue::Bool(true)),
            "GetLabelMso" | "GetVisibleMso" => refused(),
            _ if control.is == Is::Part => Err(no_such()),
            "GetPressedMso" if control.is == Is::Button => Err(no_such()),
            "GetPressedMso" => self.pressed_control(control.name).unwrap_or_else(refused),
            // A macro hides the ribbon only for itself here, as with SHOW.TOOLBAR.
            "ExecuteMso" if control.name == "HideRibbon" => {
                let ribbon = &self.runtime().app.ribbon;
                ribbon.hidden.set(!ribbon.hidden.get());
                ribbon.line.set(ribbon.hidden.get() && matches!(self.ribbon_shown(), AutoValue::Bool(true)));
                Ok(AutoValue::Empty)
            }
            "ExecuteMso" => match self.at_once(control.name) {
                Some(done) => done.map_err(|why| if matches!(why, AutoError::Excel { .. }) { failed() } else { why }),
                None if control.runs => self.execute_control(control),
                None => refused(),
            },
            // Excel's list of what can be undone is empty once a macro has changed something.
            _ if matches!(control.name, "Undo" | "Redo") => Ok(AutoValue::Bool(false)),
            _ if control.name.starts_with("Paste") => self.copied().map(AutoValue::Bool),
            _ if !control.always => refused(),
            // Excel turns these off while a cell is edited or a dialog is open. No macro or add-in is asked anything then.
            _ => Ok(AutoValue::Bool(true)),
        })
    }

    /// Cells of this program wait to be pasted.
    fn copied(&self) -> Result<bool, AutoError> {
        let mode = self.invoke_named(&self.application(), "CutCopyMode", InvokeKind::Get, &[])?;
        Ok(geometry::integer(&mode).is_ok_and(|mode| mode != 0))
    }

    fn of_application(&self, name: &str) -> Result<ObjectRef, AutoError> {
        match self.invoke_named(&self.application(), name, InvokeKind::Get, &[])? {
            AutoValue::Object(object) => Ok(object),
            _ => Err(failed()),
        }
    }

    /// What a macro can do itself by another member, which Excel has done when `ExecuteMso` returns.
    fn at_once(&self, id: &str) -> Option<Reply> {
        use InvokeKind::{Method, Put};
        let paste = |what: i32, transpose: bool| {
            if !self.copied()? {
                return Err(failed());
            }
            let args = [AutoValue::I4(what), AutoValue::I4(-4142), AutoValue::Bool(false), AutoValue::Bool(transpose)];
            self.invoke_named(&self.of_application("Selection")?, "PasteSpecial", Method, &args)
        };
        let turn = |of: Option<&str>, member: &str, on: AutoValue, off: AutoValue| {
            let AutoValue::Bool(pressed) = self.pressed_control(id).unwrap_or(Err(failed()))? else { return Err(failed()) };
            let mut object = self.of_application(if of == Some("Window") { "ActiveWindow" } else { "Selection" })?;
            if of == Some("Font") {
                let AutoValue::Object(font) = self.invoke_named(&object, "Font", InvokeKind::Get, &[])? else { return Err(failed()) };
                object = font;
            }
            self.invoke_named(&object, member, Put, &[if pressed { off } else { on }])
        };
        let (yes, no) = (AutoValue::Bool(true), AutoValue::Bool(false));
        let general = AutoValue::I4(1);
        let done = match id {
            "Bold" => turn(Some("Font"), "Bold", yes, no),
            "Italic" => turn(Some("Font"), "Italic", yes, no),
            "WrapText" => turn(None, "WrapText", yes, no),
            "AlignLeft" => turn(None, "HorizontalAlignment", AutoValue::I4(-4131), general),
            "AlignCenter" => turn(None, "HorizontalAlignment", AutoValue::I4(-4108), general),
            "AlignRight" => turn(None, "HorizontalAlignment", AutoValue::I4(-4152), general),
            "GridlinesExcel" => turn(Some("Window"), "DisplayGridlines", yes, no),
            "ViewHeadings" | "ViewSheetHeadings" => turn(Some("Window"), "DisplayHeadings", yes, no),
            "Copy" | "Cut" => self.of_application("Selection").and_then(|chosen| self.invoke_named(&chosen, id, Method, &[])),
            // Without copied cells this is for what another program left, which the page knows.
            "Paste" => match self.copied() {
                Ok(true) => self.of_application("ActiveSheet").and_then(|sheet| self.invoke_named(&sheet, "Paste", Method, &[])),
                Ok(false) => return None,
                Err(why) => Err(why),
            },
            "PasteValues" => paste(-4163, false),
            "PasteFormulas" => paste(-4123, false),
            "PasteFormatting" => paste(-4122, false),
            "PasteFormulasAndNumberFormatting" => paste(11, false),
            "PasteValuesAndNumberFormatting" => paste(12, false),
            "PasteNoBorders" => paste(7, false),
            "PasteTranspose" => paste(-4104, true),
            "CalculateNow" => self.invoke_named(&self.application(), "Calculate", Method, &[]),
            "CalculateSheet" => self.of_application("ActiveSheet").and_then(|sheet| self.invoke_named(&sheet, "Calculate", Method, &[])),
            _ => return None,
        };
        Some(done.map(|_| AutoValue::Empty))
    }

    fn execute_control(&self, control: &Control) -> Reply {
        let harmless = HARMLESS.contains(&control.name);
        // The level of the workbook's macros, which the policy of the object model does not know.
        if self.host.runs_guarded() && !harmless {
            return Err(AutoError::excel(70, "Permission denied"));
        }
        let ribbon = &self.runtime().app.ribbon;
        let sent = if harmless {
            if ribbon.hidden.get() {
                return Err(failed());
            }
            // The page is told how the ribbon is to stand: the person may have folded it before.
            ribbon.folded.set(!ribbon.folded.get());
            self.runtime().send_command(if ribbon.folded.get() { "MinimizeRibbon:on" } else { "MinimizeRibbon:off" });
            true
        } else {
            self.runtime().send_command(control.name)
        };
        if !sent {
            return Err(AutoError::NotAvailableHere {
                capability: Need::Keys,
                route: Some("DNA Calc desktop"),
                subject: format!("CommandBars.ExecuteMso(\"{}\")", control.name),
            });
        }
        Ok(AutoValue::Empty)
    }

    /// What the active cell or the window says of a button that is pressed or not.
    fn pressed_control(&self, id: &str) -> Option<Reply> {
        let ribbon = &self.runtime().app.ribbon;
        let (of, part, member, wanted) = match id {
            "MinimizeRibbon" => return Some(Ok(AutoValue::Bool(ribbon.folded.get()))),
            "HideRibbon" => return Some(Ok(AutoValue::Bool(ribbon.hidden.get()))),
            "Bold" => ("ActiveCell", Some("Font"), "Bold", None),
            "Italic" => ("ActiveCell", Some("Font"), "Italic", None),
            "WrapText" => ("ActiveCell", None, "WrapText", None),
            "AlignLeft" => ("ActiveCell", None, "HorizontalAlignment", Some(-4131)),
            "AlignCenter" => ("ActiveCell", None, "HorizontalAlignment", Some(-4108)),
            "AlignRight" => ("ActiveCell", None, "HorizontalAlignment", Some(-4152)),
            "GridlinesExcel" => ("ActiveWindow", None, "DisplayGridlines", None),
            "ViewHeadings" | "ViewSheetHeadings" => ("ActiveWindow", None, "DisplayHeadings", None),
            _ => return None,
        };
        let ask = || {
            let AutoValue::Object(mut object) = self.invoke_named(&self.application(), of, InvokeKind::Get, &[])? else {
                return Ok(AutoValue::Bool(false));
            };
            if let Some(part) = part {
                object = match self.invoke_named(&object, part, InvokeKind::Get, &[])? {
                    AutoValue::Object(part) => part,
                    _ => return Err(AutoError::Disconnected),
                };
            }
            let said = self.invoke_named(&object, member, InvokeKind::Get, &[])?;
            Ok(AutoValue::Bool(match wanted {
                Some(wanted) => geometry::integer(&said).is_ok_and(|said| said == wanted),
                None => geometry::boolean(&said).unwrap_or(false),
            }))
        };
        Some(ask())
    }

    /// `CommandBars("Ribbon")` and its members. `None`: not the ribbon.
    pub(super) fn ribbon_bar(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let bars = &self.runtime().command_bars;
        if CommandBars::is_collection(target) {
            let named = call.member.name == "Item" && call.arg(0).as_text().is_some_and(|name| name.eq_ignore_ascii_case("Ribbon"));
            return named.then(|| Ok(AutoValue::Object(bars.ribbon())));
        }
        let control = CommandBars::is_ribbon_control(target);
        if !control && *target != bars.ribbon() || call.member.invoke != InvokeKind::Get {
            return None;
        }
        let ribbon = &self.runtime().app.ribbon;
        Some(Ok(match call.member.name.as_str() {
            "Visible" => self.ribbon_shown(),
            // In pixels, as the window of the machine that Excel was asked on had them.
            "Width" => AutoValue::I4(1424),
            "Height" => AutoValue::I4(if ribbon.line.get() { 21 } else if ribbon.folded.get() { 78 } else { 178 }),
            _ if control => return None,
            "Protection" => AutoValue::I4(63),
            "RowIndex" => AutoValue::I4(1),
            "Left" | "Top" => AutoValue::I4(0),
            _ => return None,
        }))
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
            assert_eq!(fields.len(), 4, "{line}");
        }
    }
}
