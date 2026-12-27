//! Lines of text: broken, fitted, and placed on whole device pixels.

use crate::fonts::{Fonts, Line, Style};
use crate::list::{Color, Face, Glyph, Item, Matrix, Rect, Text};
use calc_skin::UnderlineStyle;
use std::sync::Arc;

/// How a line is written.
#[derive(Clone, Copy)]
pub(crate) struct Look<'a> {
    pub style: Style<'a>,
    pub color: Color,
    pub underline: Option<UnderlineStyle>,
    pub strike: bool,
}

impl Style<'_> {
    /// How far the line reaches above and below its baseline.
    pub fn ascent(&self) -> f64 {
        (self.face.ascent_share() * self.size).round()
    }

    pub fn descent(&self) -> f64 {
        (self.face.descent_share() * self.size).round()
    }
}

/// Where a line goes: the start of its baseline, what cuts it, and how it is turned.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub x: f64,
    pub baseline: f64,
    pub clip: Option<Rect>,
    pub turn: Option<Matrix>,
    /// What each space takes more, in justified text.
    pub stretch: f64,
}

pub(crate) fn place(line: &Line, look: &Look<'_>, at: Place, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
    let style = look.style;
    let (x, y) = (at.x.round(), at.baseline.round());
    let spaces = |text: &str| text.bytes().filter(|&byte| byte == b' ').count();
    let width = line.width + at.stretch * line.runs.iter().map(|run| spaces(&run.text)).sum::<usize>() as f64;
    // A clip that cuts nothing is left out.
    let reach = Rect::between(x, y - style.ascent(), x + width, y + style.descent());
    let clip = at.clip.filter(|clip| at.turn.is_some() || !clip.contains(reach));
    if clip.is_some_and(|clip| clip.is_empty() || at.turn.is_none() && clip.meet(reach).is_empty()) {
        return;
    }
    let mut rules = Vec::new();
    let thick = (style.size * 0.066).round().max(1.);
    let mut rule = |down: f64| rules.push(Rect::between(0., down, width, down + thick));
    let under = (style.size * 0.09).round().max(1.);
    match look.underline {
        None | Some(UnderlineStyle::None) => {}
        Some(UnderlineStyle::Single) => rule(under),
        Some(UnderlineStyle::Double) => {
            rule(under);
            rule(under + 2. * thick);
        }
        Some(UnderlineStyle::SingleAccounting) => rule(style.descent()),
        Some(UnderlineStyle::DoubleAccounting) => {
            rule(style.descent());
            rule(style.descent() + 2. * thick);
        }
    }
    if look.strike {
        rule(-(style.size * 0.27).round());
    }
    let mut shift = 0.;
    for run in &line.runs {
        let start = x + (run.x + shift).round();
        let mut moved = 0.;
        let mut glyphs: Vec<Glyph> = run.glyphs.iter().map(|glyph| {
            let glyph = Glyph { x: (f64::from(glyph.x) + run.x + shift + moved + x - start).round() as f32, y: glyph.y.round(), ..glyph.clone() };
            if at.stretch != 0. && run.text.as_bytes().get(glyph.from) == Some(&b' ') {
                moved += at.stretch;
            }
            glyph
        }).collect();
        shift += moved;
        for index in 1..glyphs.len() {
            glyphs[index - 1].advance = glyphs[index].x - glyphs[index - 1].x;
        }
        let face = faces.iter().position(|face| Arc::ptr_eq(face, &run.face)).unwrap_or_else(|| {
            faces.push(run.face.clone());
            faces.len() - 1
        });
        out.push(Item::Text(Text {
            face, size: run.size as f32, color: look.color, at: (start as f32, y as f32), text: run.text.clone(), glyphs,
            rules: std::mem::take(&mut rules), clip, turn: at.turn,
        }));
    }
}

/// `line` with `room` more behind each letter.
pub(crate) fn spread(mut line: Line, room: f64) -> Line {
    if room == 0. {
        return line;
    }
    let mut before = 0.;
    for run in &mut line.runs {
        run.x += before;
        for (index, glyph) in run.glyphs.iter_mut().enumerate() {
            glyph.x += (room * index as f64) as f32;
        }
        before += room * run.glyphs.len() as f64;
    }
    line.width += before;
    line
}

/// `text` on lines no wider than `width`, and whether each one ends its paragraph.
pub(crate) fn wrap(fonts: &Fonts, style: Style<'_>, text: &str, width: f64) -> Vec<(Line, bool)> {
    breaks(text, width, &|from, to| fonts.width(style, &text[from..to])).into_iter()
        .map(|(from, to, ends)| (fonts.line(style, &text[from..to]), ends)).collect()
}

/// Where the lines of `text` start and end that are no wider than `width`, and whether each one ends its paragraph.
/// `measure` tells how wide a part of the text is.
pub(crate) fn breaks(text: &str, width: f64, measure: &dyn Fn(usize, usize) -> f64) -> Vec<(usize, usize, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    for paragraph in text.split('\n') {
        let mut from = start;
        start += paragraph.len() + 1;
        let end = from + paragraph.trim_end_matches('\r').len();
        // Without the spaces at its end, which stand outside the line.
        let trimmed = |from: usize, to: usize| from + text[from..to].trim_end_matches(' ').len();
        while measure(from, trimmed(from, end)) > width {
            let rest = &text[from..end];
            // The last place to break that fits; without one the word itself is broken, but never before its first letter.
            let mut fits = 0;
            let mut before = '\0';
            for (at, character) in rest.char_indices().chain([(rest.len(), '\0')]) {
                let wide = |c: char| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}');
                let may = before == ' ' && character != ' ' || before == '-' && character != '\0' || wide(before) || wide(character) && at > 0;
                if may && at < rest.len() {
                    if measure(from, trimmed(from, from + at)) > width {
                        break;
                    }
                    fits = at;
                }
                before = character;
            }
            if fits == 0 {
                for (at, character) in rest.char_indices() {
                    let end = at + character.len_utf8();
                    if at > 0 && measure(from, from + end) > width {
                        break;
                    }
                    fits = end;
                }
            }
            if fits >= rest.len() {
                break;
            }
            out.push((from, trimmed(from, from + fits), false));
            from += fits;
        }
        out.push((from, end, true));
    }
    out
}

/// A number as its cell shows it: itself, a General number with fewer digits, or `#` marks. `room` is what the number
/// itself may take, `content` the cell's own space.
pub(crate) fn number(fonts: &Fonts, style: Style<'_>, text: &str, general: bool, room: f64, content: f64) -> Line {
    let whole = fonts.line(style, text);
    // The host's mark for a date that cannot be shown.
    if whole.width <= room && text != "#####" {
        return whole;
    }
    if general && let Some(shorter) = calc_skin::narrow_general(text, content, &|candidate| fonts.width(style, candidate)) {
        return fonts.line(style, &shorter);
    }
    let one = fonts.width(style, "#").max(1.);
    fonts.line(style, &"#".repeat((content / one).floor().clamp(1., 4096.) as usize))
}
