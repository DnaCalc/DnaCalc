//! Finds texts of a form that would not show whole on Windows. DNA Calc's forms are in Segoe UI there, whose lines
//! are higher than those of the fonts that stand in for it elsewhere, so a control that is too low for its text
//! looks right on Linux. The tests of dialogs, ribbon and panels ask [`cut_text`].

use crate::form::{Control, Form, Kind, Look};
use crate::runtime::{Board, Result, placed, use_shaper};
use calc_form_drawing::LetterWidths;
use std::sync::Arc;

/// The line height and the letter widths of Segoe UI, regular and bold, read from Selawik, which Microsoft made to
/// measure the same.
const LETTERS: &str = include_str!("windows-letters.json");

/// The pixels of a point at the scales that Windows offers: 100, 125, 150, 175 and 200%.
const SCALES: [f64; 5] = [4.0 / 3.0, 5.0 / 3.0, 2.0, 7.0 / 3.0, 8.0 / 3.0];

/// Measure text as on Windows. Before the first form or text of this thread.
pub fn measure_as_windows() -> Result<()> {
    use_shaper(Arc::new(LetterWidths::read(LETTERS)?));
    Ok(())
}

/// The texts of `form` that miss a part of their letters at one of the scales of a screen, each with its control and
/// what is wrong. The rows at the edges of what scrolls may be cut, and so may a value that is too long for its box.
pub fn cut_text(form: &Form) -> Result<Vec<String>> {
    let mut board = Board::open(form, Look::default())?;
    let Some(drawing) = board.drawing()? else { return Ok(Vec::new()) };
    let mut found: Vec<String> = Vec::new();
    for scale in SCALES {
        for cut in calc_form_drawing::cut_text(&drawing["steps"], scale) {
            let id = board.control_at(cut.at.0, cut.at.1);
            let control = id.and_then(|id| form.controls.iter().find(|control| control.id == id));
            let wide = cut.right > 1.0 && control.is_none_or(|control| shows_whole(&control.kind));
            let low = (cut.above > 0.0 || cut.below > 0.0) && !control.is_some_and(|control| at_the_edge(form, control, cut.base));
            if !(wide || low || cut.covered) {
                continue;
            }
            let name = control.map_or("no control", |control| &control.id);
            let line = format!("{:?} in {name}: ", cut.text);
            if found.iter().any(|known| known.starts_with(&line)) {
                continue;
            }
            let missing = format!("{} pixels at the top, {} at the bottom, {:.0} at the right", cut.above, cut.below, cut.right.max(0.0));
            let covered = if cut.covered { ", and something stands on it" } else { "" };
            found.push(format!("{line}at {:.0}% it misses {missing}{covered}", scale * 75.0));
        }
    }
    Ok(found)
}

/// Whether the control is made as wide as its text.
fn shows_whole(kind: &Kind) -> bool {
    matches!(kind, Kind::Label { .. } | Kind::Group | Kind::Check | Kind::Choice { .. } | Kind::Button { .. } | Kind::Toggle | Kind::RibbonButton { .. } | Kind::RibbonGroup | Kind::Tabs)
}

/// Whether a line of text of a control that scrolls goes over the control's edge.
fn at_the_edge(form: &Form, control: &Control, base: f64) -> bool {
    let scrolls = matches!(control.kind, Kind::List { .. } | Kind::Tree { .. } | Kind::Menu | Kind::Gallery { .. } | Kind::Palette { .. } | Kind::Text { lines: true, .. });
    let [_, top, _, height] = placed(form, control);
    scrolls && (base - 10.0 < top || base + 3.0 > top + height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::{Captions, Choose, MenuItem, MenuRow, Place, SheetTab, TreeRow, Value};

    /// A label of this height, with another control right below it.
    fn label(height: f64) -> Form {
        let label = Control { caption: "Anything to add? (optional)".into(), ..Control::new("label", Kind::Label { wrap: false }, Place { x: 9.0, y: 9.0, w: 130.0, h: height }) };
        let text = Control::new("text", Kind::Text { lines: true, secret: false, locked: false, most: 0 }, Place { x: 9.0, y: 9.0 + height + 4.0, w: 200.0, h: 40.0 });
        Form { title: String::new(), width: 220.0, height: 80.0, controls: vec![label, text] }
    }

    #[test]
    fn a_label_too_low_for_its_letters_is_found() {
        measure_as_windows().unwrap();
        let line = crate::text_size("Hg", false, None).1;
        assert!((line - 11.97).abs() < 0.02, "{line}");
        assert_eq!(cut_text(&label(12.0)).unwrap(), [""; 0]);
        let cut = cut_text(&label(6.0)).unwrap();
        assert!(cut.len() == 1 && cut[0].starts_with(r#""Anything to add? (optional)" in label: "#), "{cut:?}");
    }

    /// What draws its own rows gives each row room for its letters: menus, galleries, trees, lists, colors and tabs.
    #[test]
    fn every_kind_of_control_shows_its_letters_whole() {
        const TEXT: &str = "Quarterly (gjpqy)";
        measure_as_windows().unwrap();
        let rows = |many: usize| vec![vec![TEXT.to_owned()]; many];
        let item = |at: usize| MenuItem { shortcut: "Ctrl+Q, y".into(), submenu: (at == 1).then_some(false), ..MenuItem::new(format!("row{at}"), TEXT) };
        let menu = vec![MenuRow::Heading(TEXT.into()), MenuRow::Item(item(0)), MenuRow::Line, MenuRow::Item(item(1))];
        let (menu_width, menu_height) = crate::menu_size(&menu);
        let pictures = vec![MenuRow::Heading(TEXT.into()), MenuRow::Picture(item(2)), MenuRow::Item(item(3))];
        let gallery = |captions| Kind::Gallery { columns: 1, width: 110.0, height: 40.0, captions };
        let (wide, high) = crate::gallery_size(&pictures, 1, 110.0, 40.0);
        let text = Kind::Text { lines: false, secret: false, locked: false, most: 0 };
        let palette = Kind::Palette { columns: 2, automatic: TEXT.into(), automatic_color: 0, none: TEXT.into(), more: TEXT.into(), drop: false };
        let colors = vec![vec![TEXT.to_owned()], vec!["FF0000".into(), "Red".into()], vec!["00FF00".into(), "Green".into()]];
        let tree = |id: &str| TreeRow { id: id.into(), text: TEXT.into(), detail: TEXT.into(), enabled: true, open: true, checked: Some(true), ..TreeRow::default() };
        let tab = |id: &str| SheetTab { id: id.into(), text: TEXT.into(), enabled: true, notes: vec![("gy".into(), 0, Vec::new())], ..SheetTab::default() };
        let typed = || Value::Text(TEXT.into());
        let controls: Vec<(Control, f64)> = vec![
            (Control { menu, ..Control::new("menu", Kind::Menu, Place::default()) }, menu_height),
            (Control { menu: pictures.clone(), ..Control::new("below", gallery(Captions::Below), Place::default()) }, high),
            (Control { menu: pictures, ..Control::new("over", gallery(Captions::Over), Place::default()) }, high),
            (Control { tree: vec![tree("a"), TreeRow { level: 1, ..tree("b") }], ..Control::new("tree", Kind::Tree { checks: true }, Place::default()) }, 60.0),
            (Control { items: rows(3), value: Value::Rows(vec![1]), ..Control::new("list", Kind::List { columns: Vec::new(), choose: Choose::One, marks: false }, Place::default()) }, 60.0),
            (Control { items: vec![vec![TEXT.into(), TEXT.into()]; 2], ..Control::new("marks", Kind::List { columns: vec![120.0, 120.0], choose: Choose::Many, marks: true }, Place::default()) }, 60.0),
            (Control { items: rows(2), value: Value::Rows(vec![0]), ..Control::new("drop", Kind::Drop, Place::default()) }, 16.875),
            (Control { items: rows(2), value: typed(), ..Control::new("combo", Kind::Combo, Place::default()) }, 16.875),
            (Control { value: typed(), ..Control::new("text", text, Place::default()) }, 16.0),
            (Control { value: typed(), ..Control::new("reference", Kind::Reference { folded: false }, Place::default()) }, 16.875),
            (Control { items: colors, ..Control::new("palette", palette, Place::default()) }, 120.0),
            (Control { items: rows(2), value: Value::Rows(vec![0]), ..Control::new("tabs", Kind::Tabs, Place::default()) }, 18.0),
            (Control { sheets: vec![tab("a"), tab("b")], ..Control::new("sheets", Kind::SheetTabs { add: Some(true), moves: true }, Place::default()) }, 21.0),
            (Control { caption: TEXT.into(), ..Control::new("check", Kind::Check, Place::default()) }, 15.0),
            (Control { caption: TEXT.into(), ..Control::new("button", Kind::Button { default: true }, Place::default()) }, 19.6),
            (Control { caption: TEXT.into(), ..Control::new("group", Kind::Group, Place::default()) }, 30.0),
        ];
        let mut found = Vec::new();
        for (mut control, height) in controls {
            // One that asks for a width gets it.
            let width = if control.id == "menu" { menu_width } else if control.id == "below" || control.id == "over" { wide } else { 260.0 };
            // Whole pixels fall in another place of the letters at each of these.
            for y in [5.0, 5.2, 5.4, 5.6] {
                control.place = Place { x: 5.3, y, w: width, h: height };
                let form = Form { title: String::new(), width: width + 12.0, height: height + 12.0, controls: vec![control.clone()] };
                found.extend(cut_text(&form).unwrap().into_iter().map(|cut| format!("{cut} (at {y})")));
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
