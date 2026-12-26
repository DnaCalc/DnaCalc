//! What an add-in puts on the ribbon: a ribbon of its own in Office's XML (`xlDnaRibbon`), and the menus of Excel's old
//! menu bar (`ADD.MENU` and what goes with it), which Excel has shown on the Add-ins tab since 2007.

use crate::{FAILED, INVALID_COUNT, INVALID_FUNCTION, INVALID_OPER};
use crate::toolbars::{Toolbars, is_toolbar_function};
use calc_value::{CalcValue, ExcelText, WorksheetErrorCode};
use std::collections::VecDeque;

pub const XLF_ADD_MENU: i32 = 152;
pub const XLF_ADD_COMMAND: i32 = 153;
pub const XLF_ENABLE_COMMAND: i32 = 154;
pub const XLF_CHECK_COMMAND: i32 = 155;
pub const XLF_RENAME_COMMAND: i32 = 156;
pub const XLF_DELETE_MENU: i32 = 158;
pub const XLF_DELETE_COMMAND: i32 = 159;
pub const XLF_GET_BAR: i32 = 182;

/// One ribbon of an add-in, as `customUI` XML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonText {
    pub xml: String,
    /// The command that hears what the person does on it. Without one an `onAction` names the command it runs.
    pub command: Option<String>,
}

#[derive(Clone, Debug)]
struct Entry {
    text: String,
    command: String,
    enabled: bool,
    checked: Option<bool>,
    /// The entries of a menu within the menu.
    entries: Vec<Entry>,
}

#[derive(Clone, Debug)]
struct Menu {
    name: String,
    entries: Vec<Entry>,
}

/// The ribbons of one add-in, and what the person did on them until it asks.
#[derive(Debug, Default)]
pub struct AddinRibbon {
    ribbon: Option<RibbonText>,
    menus: Vec<Menu>,
    toolbars: Toolbars,
    events: VecDeque<String>,
    revision: u64,
}

/// A name as menus compare it: without the mark of its underlined letter.
fn plain(name: &str) -> String {
    name.replace('&', "").to_lowercase()
}

pub(crate) fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn shown_menu(id: &str, name: &str, entries: &[Entry]) -> String {
    let entries = entries.iter().enumerate().map(|(at, held)| {
        if held.text == "-" {
            return "<menuSeparator/>".to_owned();
        }
        let id = format!("{id}-{at}");
        if !held.entries.is_empty() {
            return shown_menu(&id, &held.text, &held.entries);
        }
        let (kind, pressed) = held.checked.map_or(("button", String::new()), |on| ("toggleButton", format!(r#" pressed="{on}""#)));
        format!(
            r#"<{kind} id="{id}" label="{}" onAction="{}" enabled="{}"{pressed}/>"#,
            escaped(&held.text.replace('&', "")), escaped(&held.command), held.enabled,
        )
    });
    format!(r#"<menu id="{id}" label="{}">{}</menu>"#, escaped(&name.replace('&', "")), entries.collect::<String>())
}

/// A text, or one longer than Excel's longest as an array of pieces.
fn long_text(value: &CalcValue) -> Option<String> {
    if let Some(pieces) = value.as_array() {
        let units = pieces.iter_row_major().filter_map(|piece| piece.as_text()).flat_map(|piece| piece.utf16_code_units());
        return Some(String::from_utf16_lossy(&units.copied().collect::<Vec<_>>()));
    }
    value.as_text().map(|text| text.to_string_lossy())
}

fn refused(what: &str) -> (i32, String) {
    (INVALID_OPER, what.to_owned())
}

impl AddinRibbon {
    /// Counts the changes of what is to be shown.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Keep what the person did, as JSON text, for the add-in's command.
    pub fn tell(&mut self, event: String) {
        self.events.push_back(event);
    }

    /// What the add-in shows: its own ribbon, and its menus and toolbars on the Add-ins tab.
    pub fn texts(&self) -> Vec<RibbonText> {
        let menus = self.menus.iter().filter(|menu| !menu.entries.is_empty()).enumerate().map(|(at, menu)| {
            shown_menu(&format!("menu-{at}"), &menu.name, &menu.entries)
        });
        let menus = menus.collect::<String>();
        let group = |id: &str, label: &str, controls: String| {
            if controls.is_empty() { String::new() } else { format!(r#"<group id="{id}" label="{label}">{controls}</group>"#) }
        };
        let groups = group("menu-commands", "Menu Commands", menus) + &group("custom-toolbars", "Custom Toolbars", self.toolbars.controls());
        let menus = (!groups.is_empty()).then(|| RibbonText {
            xml: format!(
                concat!(
                    r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui"><ribbon><tabs><tab idMso="TabAddIns">"#,
                    "{}</tab></tabs></ribbon></customUI>",
                ),
                groups
            ),
            command: None,
        });
        self.ribbon.clone().into_iter().chain(menus).collect()
    }

    /// `xlDnaRibbon`: `(xml, command)` shows a ribbon, `(xml)` one whose buttons name commands, `("")` takes it away, and `()`
    /// gives the next thing the person did, or "".
    pub fn call(&mut self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        let [xml, rest @ ..] = operands else {
            let event = self.events.pop_front().unwrap_or_default();
            return Ok(CalcValue::text(ExcelText::from_interop_assignment(&event)));
        };
        let command = match rest {
            [] => None,
            [command] if command.is_missing() || command.is_empty() => None,
            [command] => Some(command.as_text().ok_or_else(|| refused("xlDnaRibbon takes texts"))?.to_string_lossy()),
            _ => return Err((INVALID_COUNT, "xlDnaRibbon expects at most two arguments".into())),
        };
        let xml = long_text(xml).ok_or_else(|| refused("xlDnaRibbon takes texts"))?;
        let ribbon = (!xml.trim().is_empty()).then(|| RibbonText { xml, command: command.filter(|name| !name.is_empty()) });
        if ribbon != self.ribbon {
            self.ribbon = ribbon;
            self.revision += 1;
        }
        Ok(CalcValue::logical(true))
    }

    fn at(&self, name: &str) -> Option<usize> {
        self.menus.iter().position(|menu| plain(&menu.name) == plain(name))
    }

    /// The rows of a menu description from `first` on: the text, the command, and columns that are not kept.
    fn rows(description: &CalcValue, first: usize) -> Vec<Entry> {
        let of = |text: Option<&CalcValue>| text.and_then(CalcValue::as_text).map(|text| text.to_string_lossy()).unwrap_or_default();
        let entry = |cells: &[&CalcValue]| Entry { text: of(cells.first().copied()), command: of(cells.get(1).copied()), enabled: true, checked: None, entries: Vec::new() };
        let Some(array) = description.as_array() else { return vec![entry(&[description])] };
        let cells: Vec<_> = array.iter_row_major().collect();
        cells.chunks(array.shape().cols).skip(first).map(entry).filter(|entry| !entry.text.is_empty()).collect()
    }

    /// The functions of Excel's toolbars, and those of its menu bar, for the bar of worksheets (1, or 10 as GET.BAR() names it). A menu can be named only by its text.
    pub fn menu(&mut self, function: i32, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
        if is_toolbar_function(function) {
            let (answer, changed) = self.toolbars.answer(function, operands)?;
            self.revision += u64::from(changed);
            return Ok(answer);
        }
        let text = |at: usize| operands.get(at).and_then(CalcValue::as_text).map(|text| text.to_string_lossy());
        let missing = |at: usize| operands.get(at).is_none_or(|value| value.is_missing() || value.is_empty());
        let none = || Ok(CalcValue::error(WorksheetErrorCode::NA));
        if operands.is_empty() {
            // Excel 16.0.20625: the active bar is number 10, and 11 while a chart is active, which is not known here.
            return if function == XLF_GET_BAR { Ok(CalcValue::number(10.)) } else { Err((INVALID_COUNT, "a menu bar is missing".into())) };
        }
        // GET.BAR() answers 10, and the SDK's Generic sample adds its menu to that bar.
        if !matches!(operands[0].as_number(), Some(1. | 10.)) {
            return Err((INVALID_FUNCTION, "dc-gm23w: DNA Calc has the menu bars of worksheets (1 and 10) only".into()));
        }
        if operands.len() < 2 {
            return Err((INVALID_COUNT, "a menu is missing".into()));
        }
        if function == XLF_ADD_MENU {
            let title = operands[1].as_array().and_then(|array| array.iter_row_major().next()).and_then(CalcValue::as_text)
                .ok_or_else(|| refused("ADD.MENU takes a menu description"))?.to_string_lossy();
            let entries = Self::rows(&operands[1], 1);
            // With a menu and a place in it, the new menu goes within that menu.
            if !missing(2) && !missing(3) {
                let menu = text(2).and_then(|name| self.at(&name)).or_else(|| {
                    operands[2].as_number().filter(|number| *number >= 1.).map(|number| number as usize - 1)
                });
                let Some(menu) = menu.filter(|menu| *menu < self.menus.len()) else { return none() };
                let held = &mut self.menus[menu].entries;
                let place = match (text(3), operands[3].as_number()) {
                    (Some(name), _) => held.iter().position(|entry| plain(&entry.text) == plain(&name)),
                    (None, number) => number.filter(|number| *number >= 1.).map(|number| number as usize - 1),
                };
                let place = place.unwrap_or(held.len()).min(held.len());
                held.insert(place, Entry { text: title, command: String::new(), enabled: true, checked: None, entries });
                self.revision += 1;
                return Ok(CalcValue::number(place as f64 + 1.));
            }
            let at = self.at(&title).unwrap_or(self.menus.len());
            if at == self.menus.len() {
                self.menus.push(Menu { name: title, entries: Vec::new() });
            }
            self.menus[at].entries.extend(entries);
            self.revision += 1;
            return Ok(CalcValue::number(at as f64 + 1.));
        }
        let name = text(1).ok_or_else(|| (FAILED, "dc-gm23w: name the menu by its text".to_owned()))?;
        let menu = self.at(&name);
        let wanted = |menu: &Menu| match (text(2), operands.get(2).and_then(CalcValue::as_number)) {
            (Some(text), _) => menu.entries.iter().position(|entry| plain(&entry.text) == plain(&text)),
            (None, Some(number)) if number >= 1. => Some(number as usize - 1).filter(|at| *at < menu.entries.len()),
            _ => None,
        };
        match function {
            XLF_GET_BAR => {
                let Some(menu) = menu else { return none() };
                if missing(2) || operands[2].as_number() == Some(0.) {
                    return Ok(CalcValue::number(menu as f64 + 1.));
                }
                wanted(&self.menus[menu]).map_or_else(none, |at| Ok(CalcValue::number(at as f64 + 1.)))
            }
            XLF_ADD_COMMAND => {
                let description = operands.get(2).ok_or((INVALID_COUNT, "a command is missing".to_owned()))?;
                let entries = Self::rows(description, 0);
                // One of Excel's own menus, such as Tools, is there although no add-in made it.
                let menu = menu.unwrap_or_else(|| {
                    self.menus.push(Menu { name, entries: Vec::new() });
                    self.menus.len() - 1
                });
                self.menus[menu].entries.extend(entries);
                self.revision += 1;
                Ok(CalcValue::number(self.menus[menu].entries.len() as f64))
            }
            XLF_DELETE_MENU => {
                let Some(menu) = menu else { return none() };
                self.menus.remove(menu);
                self.revision += 1;
                Ok(CalcValue::logical(true))
            }
            _ => {
                let Some((menu, entry)) = menu.and_then(|menu| Some((menu, wanted(&self.menus[menu])?))) else { return none() };
                let entries = &mut self.menus[menu].entries;
                let on = || operands.get(3).is_some_and(|value| value.as_logical().unwrap_or(value.as_number().is_some_and(|n| n != 0.)));
                match function {
                    XLF_DELETE_COMMAND => drop(entries.remove(entry)),
                    XLF_ENABLE_COMMAND => entries[entry].enabled = on(),
                    XLF_CHECK_COMMAND => entries[entry].checked = Some(on()),
                    XLF_RENAME_COMMAND => entries[entry].text = text(3).ok_or_else(|| refused("RENAME.COMMAND takes a name"))?,
                    _ => return Err((INVALID_FUNCTION, format!("{function} is no function of menus"))),
                }
                self.revision += 1;
                Ok(CalcValue::logical(true))
            }
        }
    }
}

/// Whether [`AddinRibbon::menu`] answers `function`.
pub fn is_menu_function(function: i32) -> bool {
    is_toolbar_function(function) || matches!(
        function,
        XLF_ADD_MENU | XLF_ADD_COMMAND | XLF_ENABLE_COMMAND | XLF_CHECK_COMMAND | XLF_RENAME_COMMAND | XLF_DELETE_MENU | XLF_DELETE_COMMAND | XLF_GET_BAR
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_value::CalcArray;

    fn text(text: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_interop_assignment(text))
    }

    /// The calls Excel-DNA makes for two commands of one menu, and those with which it takes them away.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn menus_come_and_go_as_excel_dna_asks_for_them() {
        let (one, mut ribbon) = (CalcValue::number(1.), AddinRibbon::default());
        let known = |ribbon: &mut AddinRibbon, command| ribbon.menu(XLF_GET_BAR, &[one.clone(), text("My &Tools"), command]).unwrap();
        assert!(known(&mut ribbon, CalcValue::number(0.)).as_error().is_some());
        let menu = CalcArray::from_rows(vec![vec![text("My &Tools"), CalcValue::empty()], vec![text("Say <hello>"), text("Hello")]]).unwrap();
        ribbon.menu(XLF_ADD_MENU, &[one.clone(), CalcValue::array(menu)]).unwrap();
        assert_eq!(known(&mut ribbon, CalcValue::number(0.)), CalcValue::number(1.));
        assert!(known(&mut ribbon, text("Bye")).as_error().is_some());
        let row = CalcArray::from_rows(vec![vec![text("Bye"), text("Goodbye")]]).unwrap();
        ribbon.menu(XLF_ADD_COMMAND, &[one.clone(), text("My Tools"), CalcValue::array(row)]).unwrap();
        assert_eq!(known(&mut ribbon, text("Bye")), CalcValue::number(2.));
        let shown = ribbon.texts();
        assert_eq!(shown.len(), 1);
        assert!(shown[0].xml.contains(r#"<menu id="menu-0" label="My Tools"><button id="menu-0-0" label="Say &lt;hello&gt;" onAction="Hello" enabled="true"/>"#), "{}", shown[0].xml);
        ribbon.menu(XLF_CHECK_COMMAND, &[one.clone(), text("My Tools"), text("Bye"), CalcValue::logical(true)]).unwrap();
        assert!(ribbon.texts()[0].xml.contains(r#"onAction="Goodbye" enabled="true" pressed="true""#));
        ribbon.menu(XLF_DELETE_COMMAND, &[one.clone(), text("My Tools"), text("Bye")]).unwrap();
        ribbon.menu(XLF_DELETE_MENU, &[one.clone(), text("My Tools")]).unwrap();
        assert!(ribbon.texts().is_empty());
        assert_eq!(ribbon.menu(XLF_ADD_MENU, &[CalcValue::number(2.), one]).unwrap_err().0, INVALID_FUNCTION);
        let ten = CalcValue::number(10.);
        assert_eq!(ribbon.menu(XLF_GET_BAR, &[]).unwrap(), ten);
        let row = CalcArray::from_rows(vec![vec![text("Generic"), CalcValue::empty()], vec![text("Say"), text("Hello")]]).unwrap();
        ribbon.menu(XLF_ADD_MENU, &[ten.clone(), CalcValue::array(row)]).unwrap();
        assert_eq!(ribbon.menu(XLF_GET_BAR, &[ten.clone(), text("Generic"), text("Say")]).unwrap(), CalcValue::number(1.));
        ribbon.menu(XLF_DELETE_MENU, &[ten, text("Generic")]).unwrap();
        assert!(ribbon.texts().is_empty());
    }

    /// PyXLL adds to the bar 10, and puts a menu within a menu at a place.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_menu_goes_within_a_menu() {
        let (bar, mut ribbon) = (CalcValue::number(10.), AddinRibbon::default());
        let menu = |name: &str, entry: &str| {
            CalcValue::array(CalcArray::from_rows(vec![vec![text(name), CalcValue::empty()], vec![text(entry), text("Command")]]).unwrap())
        };
        ribbon.menu(XLF_ADD_MENU, &[bar.clone(), menu("Outer", "One")]).unwrap();
        ribbon.menu(XLF_ADD_MENU, &[bar, menu("Inner", "Two"), text("Outer"), CalcValue::number(2.)]).unwrap();
        let shown = ribbon.texts();
        assert!(
            shown[0].xml.contains(concat!(
                r#"<menu id="menu-0" label="Outer"><button id="menu-0-0" label="One" onAction="Command" enabled="true"/>"#,
                r#"<menu id="menu-0-1" label="Inner"><button id="menu-0-1-0" label="Two" onAction="Command" enabled="true"/></menu></menu>"#
            )),
            "{}",
            shown[0].xml
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_add_in_hears_what_the_person_did_in_order() {
        let mut ribbon = AddinRibbon::default();
        ribbon.call(&[text("<customUI/>"), text("Heard")]).unwrap();
        let first = ribbon.revision();
        ribbon.call(&[text("<customUI/>"), text("Heard")]).unwrap();
        assert_eq!((first, ribbon.revision()), (1, 1), "the same ribbon again is no change");
        assert_eq!(ribbon.texts(), [RibbonText { xml: "<customUI/>".into(), command: Some("Heard".into()) }]);
        ribbon.tell("one".into());
        ribbon.tell("two".into());
        assert_eq!([0; 3].map(|_| ribbon.call(&[]).unwrap()), ["one", "two", ""].map(text));
        let long = CalcArray::from_rows(vec![vec![text("<custom")], vec![text("UI></customUI>")]]).unwrap();
        ribbon.call(&[CalcValue::array(long)]).unwrap();
        assert_eq!(ribbon.texts(), [RibbonText { xml: "<customUI></customUI>".into(), command: None }]);
        ribbon.call(&[text("")]).unwrap();
        assert!(ribbon.texts().is_empty());
    }
}
