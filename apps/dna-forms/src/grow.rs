//! A form in a window that the person made larger: what has more to show takes the room, the rest keeps its size.

use crate::runtime::{SCROLL_BAR, placed};
use crate::{Control, Form, Kind};

/// How far edges can be apart and still be in one line.
const NEAR: f64 = 9.;

fn right(at: [f64; 4]) -> f64 {
    at[0] + at[2]
}

fn bottom(at: [f64; 4]) -> f64 {
    at[1] + at[3]
}

/// Whether two of them stand side by side.
fn level(a: [f64; 4], b: [f64; 4]) -> bool {
    a[1] < bottom(b) && b[1] < bottom(a)
}

impl Kind {
    /// A list that can be longer than its box, or a text of several lines.
    fn has_more(&self) -> bool {
        matches!(self, Kind::List { .. } | Kind::Tree { .. } | Kind::Text { lines: true, .. })
    }

    /// Whether more width is of use to it when it ends where a list does.
    fn widens(&self) -> bool {
        self.has_more() || matches!(self, Kind::Text { .. } | Kind::Reference { .. } | Kind::Combo | Kind::Label { .. } | Kind::Group | Kind::Tabs)
    }
}

impl Form {
    fn lists(&self) -> impl Iterator<Item = (usize, &Control)> {
        self.controls.iter().enumerate().filter(|(_, control)| control.shown && control.kind.has_more())
    }

    /// Whether the form is of more use in a larger window: it shows a list or a text of several lines.
    pub fn can_grow(&self) -> bool {
        self.lists().next().is_some()
    }

    /// The form with this much more width and height, in points. The highest list or text gets it, with those that
    /// stand beside it. What stands below or to the right moves along. `corner`: the names of controls that stay in the
    /// lower right corner whatever is beside them, as OK and Cancel do.
    pub fn grown(&self, wide: f64, high: f64, corner: &[&str]) -> Form {
        let (wide, high) = (wide.max(0.), high.max(0.));
        let mut form = self.clone();
        if wide == 0. && high == 0. {
            return form;
        }
        form.width += wide;
        form.height += high;
        // The places on the form, and not in the boxes, which move and grow themselves.
        let before: Vec<[f64; 4]> = self.controls.iter().map(|control| placed(self, control)).collect();
        let mut after = before.clone();
        let in_corner = |control: &Control| corner.contains(&control.id.as_str());
        for (at, control) in self.controls.iter().enumerate().filter(|(_, control)| in_corner(control)) {
            after[at][0] += wide;
            after[at][1] += high;
            debug_assert!(control.parent.is_none(), "{} stands in a box", control.id);
        }
        let main = self.lists().map(|(at, _)| at).reduce(|most, at| if before[at][3] > before[most][3] { at } else { most });
        let others = || self.controls.iter().enumerate().filter(|(_, control)| control.shown && !in_corner(control));
        let Some(main) = main else {
            for (at, _) in others().filter(|(_, control)| control.kind == Kind::Tabs) {
                after[at][2] += wide;
            }
            form.place_at(&after);
            return form;
        };
        let end = bottom(before[main]);
        for (at, control) in others() {
            if before[at][1] >= end - 1. {
                after[at][1] += high;
            } else if bottom(before[at]) > end - 1. && control.kind == Kind::Group || bottom(before[at]) > end - NEAR && control.kind.has_more() {
                after[at][3] += high;
            }
        }
        // Lists beside each other share the width.
        let mut row = vec![main];
        for (at, _) in self.lists() {
            if row.iter().all(|one| level(before[at], before[*one]) && (right(before[at]) <= before[*one][0] || right(before[*one]) <= before[at][0])) {
                row.push(at);
            }
        }
        let share = wide / row.len() as f64;
        for list in &row {
            let edge = right(before[*list]);
            for (at, control) in others() {
                if before[at][0] >= edge - 1. {
                    after[at][0] += share;
                } else if at == *list || right(before[at]) > edge - NEAR && control.kind.widens() && !row.contains(&at) {
                    after[at][2] += share;
                }
            }
        }
        // The columns widen with their list, and so does what stands over them.
        for (at, _) in self.lists() {
            let (old, new) = (before[at], after[at]);
            let around = SCROLL_BAR + 6.;
            let Kind::List { columns, .. } = &mut form.controls[at].kind else { continue };
            if columns.is_empty() || new[2] <= old[2] || old[2] <= around {
                continue;
            }
            let by = (new[2] - around) / (old[2] - around);
            columns.iter_mut().for_each(|width| *width *= by);
            for (over, _) in others() {
                let head = before[over];
                let above = bottom(head) <= old[1] + 1. && bottom(head) > old[1] - NEAR && head[0] >= old[0] && right(head) <= right(old) + 1.;
                if above && self.controls[over].kind != Kind::Tabs {
                    after[over][0] = new[0] + (head[0] - old[0]) * by;
                    after[over][2] = head[2] * by;
                }
            }
        }
        form.place_at(&after);
        form
    }

    /// Puts each control at its place on the form.
    fn place_at(&mut self, places: &[[f64; 4]]) {
        for at in 0..self.controls.len() {
            let parent = self.controls[at].parent.as_deref();
            let from = parent.and_then(|id| self.controls.iter().position(|group| group.id == id)).map_or([0.; 4], |group| places[group]);
            let [x, y, w, h] = places[at];
            self.controls[at].place = crate::Place { x: x - from[0], y: y - from[1], w, h };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Choose, Place};

    fn control(id: &str, kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Control {
        Control::new(id, kind, Place { x, y, w, h })
    }

    fn list(columns: &[f64]) -> Kind {
        Kind::List { columns: columns.to_vec(), choose: Choose::One, marks: false }
    }

    fn place(form: &Form, id: &str) -> [f64; 4] {
        placed(form, form.controls.iter().find(|control| control.id == id).unwrap())
    }

    #[test]
    fn a_list_takes_the_room_and_what_is_around_it_keeps_its_distance() {
        let within = |control: Control| Control { parent: Some("part".into()), ..control };
        let label = || Kind::Label { wrap: false };
        let around = SCROLL_BAR + 6.;
        let form = Form {
            title: "Add-ins".into(),
            width: 220.,
            height: 200.,
            controls: vec![
                control("part", Kind::Group, 10., 10., 200., 140.),
                within(control("name", label(), 3., 0., 40., 12.)),
                within(control("kind", label(), 103., 0., 40., 12.)),
                within(control("list", list(&[100., 100. - around]), 0., 14., 200., 84.)),
                within(control("load", Kind::Button { default: false }, 0., 110., 48., 18.)),
                control("close", Kind::Button { default: false }, 150., 170., 60., 18.),
            ],
        };
        assert!(form.can_grow());
        assert_eq!(form.grown(0., 0., &["close"]), form);
        let grown = form.grown(100., 50., &["close"]);
        assert_eq!((grown.width, grown.height), (320., 250.));
        assert_eq!(place(&grown, "part"), [10., 10., 300., 190.]);
        assert_eq!(place(&grown, "list"), [10., 24., 300., 134.]);
        assert_eq!(place(&grown, "load"), [10., 170., 48., 18.]);
        assert_eq!(place(&grown, "close"), [250., 220., 60., 18.]);
        let Kind::List { columns, .. } = &grown.controls[3].kind else { unreachable!() };
        assert!((columns.iter().sum::<f64>() - (300. - around)).abs() < 0.01, "{columns:?}");
        assert!((place(&grown, "kind")[0] - 13. - columns[0]).abs() < 2., "{:?} over {columns:?}", place(&grown, "kind"));
    }

    #[test]
    fn two_lists_share_the_width_and_the_buttons_between_them_stay_between() {
        let form = Form {
            title: "Two lists".into(),
            width: 300.,
            height: 160.,
            controls: vec![
                control("all", list(&[]), 10., 10., 100., 100.),
                control("add", Kind::Button { default: false }, 120., 10., 60., 18.),
                control("chosen", list(&[]), 190., 10., 100., 100.),
                control("more", Kind::Text { lines: false, secret: false, locked: false, most: 0 }, 10., 116., 280., 16.),
            ],
        };
        let grown = form.grown(40., 30., &[]);
        assert_eq!(place(&grown, "all"), [10., 10., 120., 130.]);
        assert_eq!(place(&grown, "add"), [140., 10., 60., 18.]);
        assert_eq!(place(&grown, "chosen"), [210., 10., 120., 130.]);
        assert_eq!(place(&grown, "more"), [10., 146., 320., 16.]);
    }

    #[test]
    fn without_a_list_only_the_corner_moves() {
        let form = Form {
            title: "Tabs".into(),
            width: 200.,
            height: 100.,
            controls: vec![
                control("tabs", Kind::Tabs, 0., 0., 200., 18.),
                Control { shown: false, ..control("list", list(&[]), 10., 24., 100., 40.) },
                control("ok", Kind::Button { default: true }, 130., 75., 60., 18.),
            ],
        };
        assert!(!form.can_grow());
        let grown = form.grown(50., 20., &["ok"]);
        assert_eq!(place(&grown, "tabs"), [0., 0., 250., 18.]);
        assert_eq!(place(&grown, "list"), [10., 24., 100., 40.]);
        assert_eq!(place(&grown, "ok"), [180., 95., 60., 18.]);
    }
}
