//! Finds text that a page would draw with a part of its letters missing. A page puts the base line of a text and
//! the edges of its room on whole pixels apart from each other, so this looks at one scale of the screen at a time.

use serde_json::Value;

/// A text that does not show whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub text: String,
    /// The height of its base line, in points of the drawing.
    pub base: f64,
    /// A place of what shows of it, in points.
    pub at: (f64, f64),
    /// How many pixels are missing at the top, at the bottom and at the right.
    pub above: f64,
    pub below: f64,
    pub right: f64,
    /// Whether something drawn later stands on its letters.
    pub covered: bool,
}

/// How far the letters of `text` go above and below the base line, in parts of the font size: Segoe UI's, rounded up.
fn reach(text: &str) -> (f64, f64) {
    let one = |letter: char| match letter {
        'g' | 'j' | 'p' | 'q' | 'y' | '|' | '\u{e7}' | '\u{fd}' | '\u{ff}' => (0.77, 0.235),
        'Q' | '@' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '$' | '/' | '_' | '\u{c7}' => (0.8, 0.2),
        '\u{c0}'..='\u{dd}' => (0.9, 0.02),
        'a' | 'c' | 'e' | 'm' | 'n' | 'o' | 'r' | 's' | 'u' | 'v' | 'w' | 'x' | 'z' | '.' | '-' => (0.5, 0.0),
        ' ' => (0.0, 0.0),
        _ => (0.75, 0.0),
    };
    text.chars().map(one).fold((0.0, 0.0), |(up, down): (f64, f64), (more_up, more_down)| (up.max(more_up), down.max(more_down)))
}

/// Left, top, right and bottom, in pixels.
type Edges = [f64; 4];

struct Shown {
    cut: Cut,
    ink: Edges,
}

/// The texts among `steps` ([`super::steps`]) that a page does not show whole when a point is `scale` pixels.
/// Text that is out of sight altogether, as in the rows a list scrolled away, is not among them.
pub fn cut_text(steps: &Value, scale: f64) -> Vec<Cut> {
    const ALL: Edges = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];
    let mut now = ([scale, scale, 0.0, 0.0], ALL);
    let mut before = Vec::new();
    let mut shown: Vec<Shown> = Vec::new();
    for step in steps.as_array().into_iter().flatten() {
        let number = |at: usize| step[at].as_f64().unwrap_or_default();
        let ([sx, sy, tx, ty], room) = now;
        let (px, py) = (|x: f64| x * sx + tx, |y: f64| y * sy + ty);
        // A rectangle on whole pixels, as the page's `whole`.
        let whole = || {
            let (x, y, w, h) = (number(1), number(2), number(3), number(4));
            [px(x).round(), py(y).round(), px(x + w).round(), py(y + h).round()]
        };
        match step[0].as_str().unwrap_or_default() {
            "save" => {
                before.push(now);
                now.0 = [sx * number(1), sy * number(2), px(number(3)), py(number(4))];
            }
            "clip" => {
                before.push(now);
                let [left, top, right, bottom] = whole();
                now.1 = [room[0].max(left), room[1].max(top), room[2].min(right), room[3].min(bottom)];
            }
            "restore" => now = before.pop().unwrap_or(now),
            "fill" | "round" if step[if step[0] == "fill" { 5 } else { 6 }].as_str().is_some_and(|color| color.ends_with("ff")) => {
                let over = whole();
                let over = [over[0].max(room[0]), over[1].max(room[1]), over[2].min(room[2]), over[3].min(room[3])];
                for text in &mut shown {
                    let ink = text.ink;
                    text.cut.covered |= over[0] < ink[2] && ink[0] < over[2] && over[1] < ink[3] && ink[1] < over[3];
                }
            }
            "text" => {
                let text = step[1].as_str().unwrap_or_default();
                let (x, base, size, wide) = (number(2), number(3), number(4), step[7][3].as_f64().unwrap_or_default());
                let (left, foot) = (px(x).round(), py(base).round());
                let (up, down) = reach(text);
                let ink = [left, foot - (up * size * sy).round(), left + wide * sx, foot + (down * size * sy).round()];
                let seen = [ink[0].max(room[0]), ink[1].max(room[1]), ink[2].min(room[2]), ink[3].min(room[3])];
                if text.trim().is_empty() || seen[0] >= seen[2] || seen[1] >= seen[3] {
                    continue;
                }
                let cut = Cut {
                    text: text.to_owned(),
                    base: foot / scale,
                    at: ((seen[0] + 1.0) / scale, (seen[1] + seen[3]) / 2.0 / scale),
                    above: seen[1] - ink[1],
                    below: ink[3] - seen[3],
                    right: ink[2] - seen[2],
                    covered: false,
                };
                shown.push(Shown { cut, ink: seen });
            }
            _ => {}
        }
    }
    let whole = |cut: &Cut| cut.above <= 0.0 && cut.below <= 0.0 && cut.right <= 1.0 && !cut.covered;
    shown.into_iter().map(|text| text.cut).filter(|cut| !whole(cut)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A text of 9 points with its base line at `base`, in a room from 10 points down to `end`.
    fn drawn(text: &str, base: f64, end: f64) -> Value {
        json!([["clip", 0.0, 10.0, 60.0, end - 10.0], ["text", text, 2.0, base, 9.0, "#000000ff", null, ["segoe ui", 0, 0, 40.0]], ["restore"]])
    }

    #[test]
    fn letters_that_lose_their_feet_are_found_and_others_are_not() {
        let below = |text: &str, end: f64| cut_text(&drawn(text, 19.5, end), 4.0 / 3.0).first().map_or(0.0, |cut| cut.below);
        assert_eq!(below("Anything", 21.75), 0.0);
        assert_eq!(below("Anything", 21.0), 1.0);
        assert_eq!(below("Another", 20.0), 0.0, "no letter goes below the line");
        assert_eq!(below("Anything", 5.0), 0.0, "out of sight");
        // The room ends on one pixel at 100% and on another at 125%.
        assert_eq!(cut_text(&drawn("Anything", 19.5, 21.4), 4.0 / 3.0).len(), 0);
        assert_eq!(cut_text(&drawn("Anything", 19.5, 21.4), 5.0 / 3.0).len(), 1);
    }

    #[test]
    fn what_is_drawn_over_a_text_and_a_room_too_narrow_are_found() {
        let mut steps = drawn("Anything", 19.5, 22.5);
        steps.as_array_mut().unwrap().push(json!(["fill", 0.0, 21.0, 60.0, 10.0, "#ffffffff"]));
        assert!(cut_text(&steps, 4.0 / 3.0)[0].covered);
        steps[3][5] = "#ffffff00".into();
        assert!(cut_text(&steps, 4.0 / 3.0).is_empty(), "nothing shows of it");
        steps[0][3] = 30.0.into();
        assert!(cut_text(&steps, 4.0 / 3.0)[0].right > 16.0);
    }
}
