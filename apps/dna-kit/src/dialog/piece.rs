//! A part of a dialog that its family places itself, out of controls of the dialog's form.

use dna_forms::{Control, Event, Kind, Place, TreeRow, Value};
use leptos::prelude::*;

/// Between controls beside each other, and under each other.
pub(crate) const GAP: f64 = 6.;
/// How high a text field and a button are.
pub(crate) const BOX: f64 = 16.;
pub(crate) const BUTTON: f64 = 18.;
const LINE: f64 = 12.;

/// The controls and the room they take, both from the upper left corner of the part, in points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub width: f64,
    pub height: f64,
    pub controls: Vec<Control>,
}

/// The attribute that tests and styles know a control by.
pub(crate) fn known(name: &str) -> Vec<(String, String)> {
    vec![("data-dnacalc".into(), name.into())]
}

impl Piece {
    /// Adds a control with its upper left corner at `x`, `y`.
    pub(crate) fn add(&mut self, control: Control) -> &mut Control {
        let Place { x, y, w, h } = control.place;
        if control.parent.is_none() {
            self.width = self.width.max(x + w);
            self.height = self.height.max(y + h);
        }
        self.controls.push(control);
        self.controls.last_mut().expect("a control was added")
    }

    pub(crate) fn put(&mut self, id: impl Into<String>, kind: Kind, x: f64, y: f64, w: f64, h: f64) -> &mut Control {
        self.add(Control::new(id, kind, Place { x, y, w, h }))
    }

    /// A text no wider than `widest`, as wide and high as it needs.
    pub(crate) fn text(&mut self, id: impl Into<String>, text: &str, x: f64, y: f64, bold: bool, widest: f64) -> &mut Control {
        let (width, height) = dna_forms::text_size(text, bold, Some(widest));
        let wrap = height > 1.5 * LINE || text.contains('\n');
        let control = self.put(id, Kind::Label { wrap }, x, y, if wrap { widest } else { width + 3. }, height.max(LINE));
        control.caption = text.to_owned();
        control.bold = bold;
        control
    }

    /// A button as wide as its caption needs. `next` is where the one after it goes.
    pub(crate) fn button(&mut self, id: impl Into<String>, caption: &str, next: &mut f64, y: f64) -> &mut Control {
        let width = (dna_forms::text_size(caption, false, None).0 + 12.).max(48.);
        let x = *next;
        *next += width + GAP;
        let control = self.put(id, Kind::Button { default: false }, x, y, width, BUTTON);
        control.caption = caption.to_owned();
        control
    }

    /// The first control that can take the focus.
    pub(super) fn first(&self) -> Option<&str> {
        let takes = |control: &&Control| {
            control.enabled && control.shown && control.tab_stop && !matches!(control.kind, Kind::Label { .. } | Kind::Group | Kind::Spin)
        };
        self.controls.iter().find(takes).map(|control| control.id.as_str())
    }
}

/// What the dialog is about: a text and, in bold, the name of it.
pub(crate) fn about(says: &str, of: &str, name: &str) -> Piece {
    let mut piece = Piece::default();
    let after = piece.text("says", says, 0., 0., false, 240.).place.w;
    piece.text("name", of, after, 0., true, 240.).marks = known(name);
    piece
}

/// A list of names, each with a check box. `name` is what tests know a row by.
pub(crate) fn checks(heading: &str, name: &str, names: &[String], chosen: &[bool]) -> Piece {
    /// More rows than this scroll.
    const MOST: usize = 10;
    let mut piece = Piece::default();
    let top = piece.text("heading", heading, 0., 0., false, 240.).place.h + 3.;
    let widest = names.iter().take(200).map(|name| dna_forms::text_size(name, false, None).0).fold(0., f64::max);
    let rows = names.len().clamp(3, MOST) as f64;
    let list = piece.put("rows", Kind::Tree { checks: true }, 0., top, (widest + 45.).clamp(160., 280.), rows * dna_forms::TREE_ROW + 6.);
    list.marks = vec![("aria-label".into(), heading.into())];
    list.tree = names.iter().enumerate().map(|(at, text)| TreeRow {
        id: at.to_string(),
        text: text.replace(['\n', '\t'], " "),
        enabled: true,
        checked: Some(chosen.get(at).copied().unwrap_or(false)),
        marks: known(name),
        ..TreeRow::default()
    }).collect();
    piece
}

/// What a click in a list from [`checks`] changes.
pub(crate) fn check(event: &Event, chosen: RwSignal<Vec<bool>>) {
    let (row, on) = match event {
        Event::Checked { row, on, .. } => (row, Some(*on)),
        // Its text, which ticks the box too.
        Event::Chosen { row, .. } => (row, None),
        _ => return,
    };
    chosen.update(|chosen| if let Some(one) = row.parse().ok().and_then(|at: usize| chosen.get_mut(at)) {
        *one = on.unwrap_or(!*one);
    });
}

/// The text of a field of the part that changed.
pub(crate) fn typed(event: &Event) -> Option<(&str, &str)> {
    match event {
        Event::Changed { id, value: Value::Text(text) } => Some((id, text)),
        _ => None,
    }
}

/// The row chosen in a list of the part, or in one that opens.
pub(crate) fn picked(event: &Event) -> Option<(&str, usize)> {
    match event {
        Event::Changed { id, value: Value::Rows(rows) } => Some((id, *rows.first()?)),
        _ => None,
    }
}
