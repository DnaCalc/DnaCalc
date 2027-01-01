//! A cell in characters: its text in the width of its column, and its colors in the terminal's.

use calc_skin::{HorizontalAlignment, Provenance, RawValue, SparklineKind, WorkbookCell, narrow_general};
use ratatui::style::{Color, Modifier, Style};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Whose colors the cells have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colors {
    /// The nearest of the terminal's own 16, so that the sheet follows its theme.
    #[default]
    Terminal,
    /// The workbook's, for a terminal with 24-bit color.
    Workbook,
}

/// Where a cell's text stands in its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Center,
    Right,
}

/// A cell's text for a column of some width.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub text: String,
    pub side: Side,
    /// It may run on over empty neighbours.
    pub runs_on: bool,
}

/// What `cell` shows in `width` characters. A number that does not fit is shortened where its format is General, and
/// is number signs otherwise, as in Excel.
pub(crate) fn shown(cell: &WorkbookCell, width: u16) -> Shown {
    let width = usize::from(width);
    // One character stays free, so that two full columns don't run together.
    let room = width.saturating_sub(1).max(1);
    let mark = cell.mark.as_deref();
    if let Some(sparkline) = mark.and_then(|mark| mark.sparkline.as_deref()).filter(|_| cell.text.is_empty()) {
        return Shown { text: small_chart(sparkline, room), side: Side::Left, runs_on: false };
    }
    if let Some(ticked) = mark.and_then(|mark| mark.checkbox) {
        return Shown { text: if ticked { "[x]" } else { "[ ]" }.into(), side: Side::Center, runs_on: false };
    }
    if mark.is_some_and(|mark| mark.hides_text) {
        return Shown { text: String::new(), side: Side::Left, runs_on: false };
    }
    if cell.text.is_empty() && matches!(cell.shown.provenance, Provenance::Refused { .. }) {
        // It is not blank: DNA Calc has no value for it. The status line says why.
        let text = if room >= 7 { "refused" } else { "?" };
        return Shown { text: text.into(), side: Side::Center, runs_on: false };
    }
    let number = matches!(cell.shown.value, RawValue::Number { .. });
    let side = match cell.alignment.horizontal {
        HorizontalAlignment::Left | HorizontalAlignment::Fill | HorizontalAlignment::Justify => Side::Left,
        HorizontalAlignment::Right => Side::Right,
        HorizontalAlignment::Center | HorizontalAlignment::CenterAcrossSelection | HorizontalAlignment::Distributed => Side::Center,
        HorizontalAlignment::General => match cell.shown.value {
            RawValue::Number { .. } => Side::Right,
            RawValue::Logical(_) | RawValue::Error(_) => Side::Center,
            _ => Side::Left,
        },
    };
    let mut text: String = cell.text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if number && !cell.showable_formula_shown() {
        // Touching the next column is better than showing no number.
        if text.width() > width {
            let narrower = cell.general_number.then(|| narrow_general(&text, room as f64, &|text| text.width() as f64)).flatten();
            text = narrower.unwrap_or_else(|| "#".repeat(room));
        }
        return Shown { text, side, runs_on: false };
    }
    let indent = usize::from(cell.alignment.indent);
    match side {
        Side::Left => text.insert_str(0, &" ".repeat(indent)),
        Side::Right => text.push_str(&" ".repeat(indent)),
        Side::Center => {}
    }
    let plain = matches!(cell.shown.value, RawValue::Text(_) | RawValue::Blank | RawValue::Other { .. });
    Shown { text, side, runs_on: plain && !cell.wrap_text && cell.alignment.horizontal != HorizontalAlignment::Fill }
}

trait ShowsFormula {
    fn showable_formula_shown(&self) -> bool;
}

impl ShowsFormula for WorkbookCell {
    /// In Show Formulas the text of a number's cell is its formula, which is cut off like any text.
    fn showable_formula_shown(&self) -> bool {
        self.showable_formula && self.text.starts_with('=')
    }
}

/// `text` cut to `width` characters, a wide one never in half.
pub(crate) fn cut(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (at, c) in text.char_indices() {
        used += c.width().unwrap_or(0);
        if used > width {
            return &text[..at];
        }
    }
    text
}

fn small_chart(sparkline: &calc_skin::Sparkline, room: usize) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    // More points than characters: every character shows the last of its share.
    let count = sparkline.values.len();
    let shown = count.min(room);
    let span = sparkline.max - sparkline.min;
    (0..shown).map(|place| {
        let Some(value) = sparkline.values[(place + 1) * count / shown - 1] else { return ' ' };
        if sparkline.kind == SparklineKind::WinLoss {
            return if value > 0. { '▀' } else if value < 0. { '▄' } else { ' ' };
        }
        let part = if span > 0. { ((value - sparkline.min) / span).clamp(0., 1.) } else { 0.5 };
        BARS[(part * 7.).round() as usize]
    }).collect()
}

/// The colors and the font of a cell. A style that is empty leaves the terminal's own.
pub(crate) fn style(cell: &WorkbookCell, colors: Colors) -> Style {
    let mut style = Style::new();
    let font = &cell.font_effects;
    for (on, modifier) in [
        (font.bold, Modifier::BOLD),
        (font.italic, Modifier::ITALIC),
        (font.underline.is_some_and(|line| line != calc_skin::UnderlineStyle::None) || cell.hyperlink.is_some(), Modifier::UNDERLINED),
        (font.strikethrough, Modifier::CROSSED_OUT),
    ] {
        if on {
            style = style.add_modifier(modifier);
        }
    }
    let fill = cell.conditional_fill.or(cell.solid_fill);
    if colors == Colors::Workbook {
        let exact = |[r, g, b]: [u8; 3]| Color::Rgb(r, g, b);
        if let Some(fill) = fill {
            style = style.bg(exact(fill)).fg(exact(cell.font_color.unwrap_or([0; 3])));
        } else if let Some(font) = cell.font_color.filter(|font| hue(*font).is_some()) {
            style = style.fg(exact(font));
        }
        return style;
    }
    if let Some(ground) = fill.and_then(ground) {
        // Reversed, the text has the color of the terminal's own background. A theme makes its colors readable on
        // that, so the text is readable on them, whatever the workbook's font color.
        return style.patch(ground);
    }
    match cell.font_color.and_then(hue) {
        Some(color) => style.fg(color),
        None => style,
    }
}

fn light([r, g, b]: [u8; 3]) -> f64 {
    (f64::from(r.max(g).max(b)) + f64::from(r.min(g).min(b))) / 510.
}

/// Black outside the 16 colors that a theme changes.
const BLACK: Color = Color::Indexed(16);

/// The ground nearest to a fill: one of the terminal's colors, or a dim one for the grays. White is no fill.
fn ground(color: [u8; 3]) -> Option<Style> {
    let ground = Style::new().add_modifier(Modifier::REVERSED);
    match hue(color) {
        // Yellow is the one that a light theme does not keep readable under its own light background: exact black is
        // readable on every theme's.
        Some(Color::Yellow) => Some(ground.fg(Color::Yellow).bg(BLACK)),
        Some(hue) => Some(ground.fg(hue)),
        None => (light(color) <= 0.97).then(|| ground.add_modifier(Modifier::DIM)),
    }
}

/// Which of the terminal's six colors this one is. None for black, white and the grays.
fn hue([r, g, b]: [u8; 3]) -> Option<Color> {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let spread = most - least;
    // Office's palest fills have a spread of about 20.
    if spread < 16. {
        return None;
    }
    let angle = if most == r {
        60. * ((g - b) / spread).rem_euclid(6.)
    } else if most == g {
        60. * ((b - r) / spread + 2.)
    } else {
        60. * ((r - g) / spread + 4.)
    };
    Some(match angle {
        20.0..70. => Color::Yellow,
        70.0..165. => Color::Green,
        165.0..200. => Color::Cyan,
        200.0..265. => Color::Blue,
        265.0..335. => Color::Magenta,
        _ => Color::Red,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn office_colors_become_the_terminals_and_grays_stay_grays() {
        assert_eq!(ground([0xff, 0xff, 0xff]), None);
        assert_eq!(ground([0xff, 0xf2, 0xcc]), Some(Style::new().fg(Color::Yellow).bg(BLACK).reversed()));
        assert_eq!(ground([0xdd, 0xeb, 0xf7]), Some(Style::new().fg(Color::Blue).reversed()));
        assert_eq!(ground([0xe2, 0xef, 0xda]), Some(Style::new().fg(Color::Green).reversed()));
        assert_eq!(ground([0xc0, 0x00, 0x00]), Some(Style::new().fg(Color::Red).reversed()));
        assert_eq!(ground([0xd9, 0xd9, 0xd9]), Some(Style::new().reversed().dim()));
        assert_eq!(hue([0, 0, 0]), None);
        assert_eq!(hue([0x70, 0x30, 0xa0]), Some(Color::Magenta));
    }

    #[test]
    fn text_is_cut_between_characters() {
        assert_eq!(cut("日本語", 3), "日");
        assert_eq!(cut("abc", 3), "abc");
    }
}
