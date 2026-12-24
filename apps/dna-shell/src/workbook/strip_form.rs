//! The status strip as a form of CalcForms: texts from the left, and the figures, the view buttons and the zoom
//! at the right end. What does not fit between is cut off.

use dna_forms::{Arrow, Control, FONT_SIZE, Face, Form, Kind, Place, Value, text_size};
use dna_kit::pane_form::mark;
use std::sync::Arc;

/// In points: Excel's bar is as high.
pub(super) const HEIGHT: f64 = 19.5;
const EDGE: f64 = 6.;
const GAP: f64 = 8.;
const SLIDER: f64 = 78.;

/// One text, button or slider of the strip.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
    pub name: &'static str,
    /// The id of a button's event, unlike every other on the strip.
    pub id: String,
    pub kind: PartKind,
    pub text: String,
    pub bold: bool,
    pub tip: String,
    pub shown: bool,
    pub marks: Vec<(String, String)>,
    /// The name of the group of parts that it stands in, close to each other.
    pub group: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum PartKind {
    Text,
    Button { picture: Option<Arc<str>>, on: Option<bool>, enabled: bool },
    /// The zoom in percent, with 100% in the middle as in Excel.
    Zoom { percent: f64, enabled: bool },
}

impl Part {
    pub fn text(name: &'static str, text: impl Into<String>) -> Self {
        Self {
            name,
            id: name.to_owned(),
            kind: PartKind::Text,
            text: text.into(),
            bold: false,
            tip: String::new(),
            shown: true,
            marks: Vec::new(),
            group: None,
        }
    }

    pub fn button(name: &'static str, label: &str, text: impl Into<String>) -> Self {
        Self {
            kind: PartKind::Button { picture: None, on: None, enabled: true },
            tip: label.to_owned(),
            ..Self::text(name, text)
        }
    }

    /// Whether it takes any room.
    fn seen(&self) -> bool {
        self.shown && (self.kind != PartKind::Text || !self.text.is_empty())
    }

    fn width(&self) -> f64 {
        let text = || text_size(&self.text, self.bold, None).0;
        match &self.kind {
            _ if !self.seen() => 0.,
            PartKind::Text => text().ceil() + 1.,
            PartKind::Button { picture: Some(_), .. } => 18.,
            // As wide as its widest text, so that nothing moves while the zoom changes.
            PartKind::Button { .. } if self.name == "zoom" => text_size("400%", false, None).0.ceil() + 9.,
            PartKind::Button { .. } => text().ceil() + 9.,
            PartKind::Zoom { .. } => SLIDER,
        }
    }

    fn control(self, place: Place, parent: Option<&str>) -> Control {
        let mut marks = self.marks;
        marks.push(mark("data-dnacalc", self.name));
        let made = |kind, value| Control { value, ..Control::new(&self.id, kind, place) };
        let (control, enabled) = match self.kind {
            PartKind::Text => (made(Kind::Label { wrap: false }, Value::None), true),
            PartKind::Button { picture, on, enabled } => {
                marks.extend([mark("tabindex", "0"), mark("aria-label", if self.text.is_empty() { &self.tip } else { &self.text })]);
                marks.extend(on.map(|on| mark("aria-pressed", on.to_string())));
                let face = Value::Face(Face { on, ..Face::default() });
                (Control { picture, ..made(Kind::RibbonButton { large: false, arrow: Arrow::None }, face) }, enabled)
            }
            PartKind::Zoom { percent, enabled } => {
                marks.push(mark("tabindex", "0"));
                (made(Kind::Slider { least: 10., middle: 100., most: 400. }, Value::Number(percent)), enabled)
            }
        };
        Control {
            caption: self.text, bold: self.bold, tip: self.tip, shown: self.shown, enabled, marks,
            parent: parent.map(str::to_owned),
            ..control
        }
    }
}

/// The room before a part that follows another.
fn gap(before: Option<&Part>, part: &Part) -> f64 {
    match before {
        _ if !part.seen() => 0.,
        Some(before) if part.group.is_some() && before.group == part.group && part.kind != PartKind::Text => 0.,
        Some(_) => GAP,
        None => 0.,
    }
}

pub(super) fn form(width: f64, left: Vec<Part>, right: Vec<Part>) -> Form {
    let wide = |parts: &[Part]| {
        let gaps = parts.iter().enumerate().map(|(at, part)| gap(at.checked_sub(1).map(|at| &parts[at]), part));
        parts.iter().map(Part::width).sum::<f64>() + gaps.sum::<f64>()
    };
    let start = (width - EDGE - wide(&right)).max(EDGE);
    let mut controls = Vec::new();
    row(&mut controls, left, EDGE, start - GAP);
    row(&mut controls, right, start, width);
    Form { title: "Status".to_owned(), width, height: HEIGHT, controls }
}

/// Places parts from the left. One that goes beyond `end` is cut off there.
fn row(controls: &mut Vec<Control>, parts: Vec<Part>, start: f64, end: f64) {
    let line = text_size("Hg", false, None).1;
    let mut x = start;
    let mut before: Option<Part> = None;
    // The group that is open, by its place among the controls.
    let mut open: Option<usize> = None;
    for part in parts {
        x += gap(before.as_ref(), &part);
        let own = part.width();
        let width = own.min(end - x).max(0.);
        if before.as_ref().and_then(|before| before.group) != part.group {
            open = part.group.map(|group| {
                controls.push(Control {
                    marks: vec![mark("data-dnacalc", group)],
                    ..Control::new(group, Kind::Group, Place { x, y: 0., w: 0., h: HEIGHT })
                });
                controls.len() - 1
            });
        }
        let left = open.map_or(0., |open| controls[open].place.x);
        if let Some(open) = open {
            controls[open].place.w = x + width - left;
        }
        let (y, h) = match part.kind {
            PartKind::Text => ((HEIGHT - line) / 2., line),
            PartKind::Button { .. } => (0.75, HEIGHT - 1.5),
            PartKind::Zoom { .. } => ((HEIGHT - FONT_SIZE - 3.) / 2., FONT_SIZE + 3.),
        };
        before = Some(part.clone());
        let mut part = part;
        // The whole text is in the tip of one that is cut off.
        if width < own && part.tip.is_empty() {
            part.tip.clone_from(&part.text);
        }
        controls.push(part.control(Place { x: x - left, y, w: width, h }, open.and(before.as_ref().and_then(|before| before.group))));
        x += width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_end_keeps_its_room_and_a_long_notice_is_cut_off() {
        let figures = ["Count: 2", "Sum: 3"].map(|text| Part { id: text.into(), group: Some("status-figures"), ..Part::text("status-figure", text) });
        let long = Part::text("notice", "A notice that goes on and on ".repeat(20));
        let form = form(400., vec![Part::text("mode", "Ready"), long], figures.into());
        let find = |id: &str| form.controls.iter().find(|control| control.id == id).unwrap();
        let (group, notice) = (find("status-figures"), find("notice"));
        assert!(notice.place.x + notice.place.w < group.place.x && !notice.tip.is_empty(), "{notice:?} {group:?}");
        assert!((group.place.x + group.place.w - 394.).abs() < 0.01, "{group:?}");
        assert_eq!(find("Sum: 3").parent.as_deref(), Some("status-figures"));
        assert!(find("Sum: 3").place.x > find("Count: 2").place.w);
    }
}
