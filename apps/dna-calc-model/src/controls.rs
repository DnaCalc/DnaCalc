//! Legacy form controls as the grid draws them (dc-zjsg.8): the wire form (a control's kind, place, caption and the
//! state it shows now, worked out from its linked cell as Excel does), the markup of one control, and what a click on
//! one of its parts writes to the linked cell. The controls are drawn flat, in the look of Excel's form controls on
//! Windows 10 and later (assumed until Excel's render: sizes of the box, the circle, the arrows and the list rows).

use crate::projection::{ChartPlace, Key};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnControl {
    pub id: u32,
    pub name: String,
    /// `Button`, `CheckBox`, `Radio`, `List`, `Drop`, `Scroll`, `Spin`, `GBox`, `Label` (others are drawn as a frame).
    pub kind: String,
    pub place: ChartPlace,
    pub caption: Option<String>,
    /// A check box's state: `Checked`, `Mixed` or `Unchecked`; a radio button's `Checked` or `Unchecked`.
    pub checked: String,
    /// A list or combo box's selected item (from 0), a scroll bar's or spinner's value.
    pub selected: Option<usize>,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    pub increment: i64,
    pub page: i64,
    pub items: Vec<String>,
    pub horizontal: bool,
    /// The cell a click writes: the control's linked cell (a radio button's group's).
    pub link: Option<Key>,
    /// A radio button's place in its group, from 1: what it writes to the group's linked cell.
    pub position: usize,
    pub macro_name: Option<String>,
}

/// What a click asks: write to a linked cell or use the drawing's assigned action.
#[derive(Clone, Debug, PartialEq)]
pub enum ControlAction {
    Write(Key, String),
    RunMacro(String),
}

/// The markup of `c` in a box `w` by `h` pixels at `zoom`. The parts a click acts on carry `data-act`: `toggle`, `item`
/// (with `data-index`), `dec`, `inc`, `select` (a combo box's list), `run`.
pub fn control_markup(c: &DrawnControl, w: f64, h: f64, zoom: f64) -> String {
    calc_skin::control_markup(calc_skin::ControlFace {
        kind: &c.kind,
        caption: c.caption.as_deref(),
        checked: &c.checked,
        selected: c.selected,
        items: &c.items,
        horizontal: c.horizontal,
        value: c.value,
        min: c.min,
        max: c.max,
    }, w, h, zoom)
}

/// What a click on the part `act` (with `index` for a list's item) of `c` does, as Excel's control does it: a check box
/// writes TRUE or FALSE, a radio button its place in its group, a list its item's place (from 1), a scroll bar or
/// spinner its value moved by its increment (a scroll bar's track by its page), within its limits. A button or a
/// checkbox with an assigned macro uses the drawing click command. `None` when the click does nothing.
pub fn control_action(c: &DrawnControl, act: &str, index: Option<usize>) -> Option<ControlAction> {
    if act == "run" {
        return c.macro_name.clone().map(ControlAction::RunMacro);
    }
    if c.kind == "CheckBox" && act == "toggle" && let Some(assignment) = &c.macro_name {
        return Some(ControlAction::RunMacro(assignment.clone()));
    }
    let link = c.link?;
    let text = match (c.kind.as_str(), act) {
        ("CheckBox", "toggle") => if c.checked == "Checked" { "FALSE" } else { "TRUE" }.to_owned(),
        ("Radio", "toggle") => c.position.to_string(),
        ("List" | "Drop", "item") => (index? + 1).to_string(),
        ("Scroll" | "Spin", _) => {
            let step = match act {
                "inc" => c.increment,
                "dec" => -c.increment,
                "pageinc" => c.page,
                "pagedec" => -c.page,
                _ => return None,
            };
            (c.value + step).clamp(c.min.min(c.max), c.max.max(c.min)).to_string()
        }
        _ => return None,
    };
    Some(ControlAction::Write(link, text))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn control(kind: &str) -> DrawnControl {
        DrawnControl {
            id: 1025,
            name: "Control".into(),
            kind: kind.into(),
            place: ChartPlace::Absolute { x: 0.0, y: 0.0, width: 100.0, height: 20.0 },
            caption: Some("A & B".into()),
            checked: "Unchecked".into(),
            selected: None,
            value: 0,
            min: 0,
            max: 100,
            increment: 1,
            page: 10,
            items: Vec::new(),
            horizontal: false,
            link: Some(Key(0, 1, 2, 2)),
            position: 2,
            macro_name: None,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_8__clicks_write_the_linked_cell_as_excel_does() {
        let mut check = control("CheckBox");
        assert_eq!(control_action(&check, "toggle", None), Some(ControlAction::Write(Key(0, 1, 2, 2), "TRUE".into())));
        check.checked = "Checked".into();
        assert_eq!(control_action(&check, "toggle", None), Some(ControlAction::Write(Key(0, 1, 2, 2), "FALSE".into())));
        assert_eq!(control_action(&control("Radio"), "toggle", None), Some(ControlAction::Write(Key(0, 1, 2, 2), "2".into())));
        assert_eq!(control_action(&control("List"), "item", Some(2)), Some(ControlAction::Write(Key(0, 1, 2, 2), "3".into())));
        let mut scroll = control("Scroll");
        scroll.value = 95;
        assert_eq!(control_action(&scroll, "pageinc", None), Some(ControlAction::Write(Key(0, 1, 2, 2), "100".into())));
        scroll.value = 3;
        assert_eq!(control_action(&scroll, "dec", None), Some(ControlAction::Write(Key(0, 1, 2, 2), "2".into())));
        let mut unlinked = control("CheckBox");
        unlinked.link = None;
        assert_eq!(control_action(&unlinked, "toggle", None), None);
        unlinked.macro_name = Some("[0]!Run".into());
        assert_eq!(control_action(&unlinked, "toggle", None), Some(ControlAction::RunMacro("[0]!Run".into())));
        let mut button = control("Button");
        button.macro_name = Some("[0]!Run".into());
        assert_eq!(control_action(&button, "run", None), Some(ControlAction::RunMacro("[0]!Run".into())));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_8__each_kind_draws_its_parts() {
        let mut check = control("CheckBox");
        check.checked = "Checked".into();
        let markup = control_markup(&check, 100.0, 20.0, 1.0);
        assert!(markup.contains("data-act=\"toggle\"") && markup.contains("<path") && markup.contains("A &amp; B"), "{markup}");
        let mut list = control("List");
        list.items = vec!["North".into(), "South".into()];
        list.selected = Some(1);
        let markup = control_markup(&list, 100.0, 60.0, 1.0);
        assert_eq!(markup.matches("data-act=\"item\"").count(), 2);
        assert!(markup.contains("data-index=\"1\" style=\"height:15px;line-height:15px;padding:0 2px;background:#0078D7"), "{markup}");
        let markup = control_markup(&control("Scroll"), 17.0, 100.0, 1.0);
        assert!(markup.contains("data-act=\"dec\"") && markup.contains("data-act=\"inc\""));
        assert!(control_markup(&control("GBox"), 100.0, 60.0, 1.0).contains("A &amp; B"));
    }
}
