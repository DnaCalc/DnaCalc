//! Where everything of a dialog stands, in points, for a frame that draws its own controls. It reads the dialog's
//! description and knows nothing of a page.
//!
//! The sizes and gaps are those that Microsoft recommends for Windows dialogs ("Layout", Windows Win32 design basics,
//! recommended sizing and spacing), which are given in dialog units: a unit across is a quarter of the font's average
//! character, a unit down an eighth of its height. The font is Segoe UI, 9 points, so a unit is 1.75 by 1.875 pixels
//! of 96 to the inch.

use super::frame::STANDARD_COLORS;
use super::model::{Choice, Field, FieldId, Flow, Kind, Spec, caption};

const ACROSS: f32 = 1.75 * 0.75;
const DOWN: f32 = 1.875 * 0.75;

const MARGIN: (f32, f32) = (7. * ACROSS, 7. * DOWN);
/// Between controls that belong together, and between those that do not.
const GAP: (f32, f32) = (4. * ACROSS, 4. * DOWN);
const APART: f32 = 7. * DOWN;
/// Between a label and the control it names, beside or above it.
const LABEL: (f32, f32) = (3. * ACROSS, 3. * DOWN);
const BUTTON: (f32, f32) = (50. * ACROSS, 14. * DOWN);
const BOX: f32 = 12. * DOWN;
const CHECK: f32 = 11. * DOWN;
const LINE: f32 = 8. * DOWN;
/// A line of text that goes on over several: what Segoe UI needs, which is more than a [`LINE`].
const TEXT_LINE: f32 = 12.;
const TAB: f32 = 14. * DOWN;
/// A check box or an option button with the space before its text.
const MARK: f32 = 12. * ACROSS;
/// The arrow of a drop-down, the arrows of a spin box and a list's scroll bar.
const ARROW: f32 = 12. * ACROSS;
/// The space on both sides of the text in a box, together.
const INSET: f32 = 6. * ACROSS;
/// How many colors stand side by side in an open palette.
pub(super) const PALETTE_COLUMNS: usize = 10;
/// Above the controls of a group box and at its other edges.
const GROUP: (f32, f32) = (11. * DOWN, 6. * ACROSS);

/// A longer label goes above its control, and a longer text goes on over several lines.
const WIDEST_LABEL: f32 = 120.;
const WIDEST: f32 = 330.;
const NARROWEST: f32 = 190.;
/// Taller content goes into a further column, between groups.
const TALLEST: f32 = 330.;

/// The sizes that only the page knows, in points.
#[derive(Clone, Copy)]
pub struct Sizes<'a> {
    /// The width of one line of text in the dialog's font.
    pub text: &'a dyn Fn(&str) -> f32,
    /// The room of a field that the page draws itself, with its label, instead of the frame. A field of its
    /// family's own drawing is always one of these.
    pub own: &'a dyn Fn(FieldId) -> Option<(f32, f32)>,
    /// What a note says that has no words of its own ([`Kind::Note`]).
    pub said: &'a dyn Fn(FieldId) -> Option<String>,
}

/// The room of a note at the right of its box.
const REMARK: f32 = 130.;

/// The room of a part that nothing says the size of.
const PART: (f32, f32) = (220., 3. * BOX);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }
}

/// What stands at a place. A field's value, and whether it can be used, are the dialog's to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A group box with its caption in the top edge.
    Group,
    Label,
    Check,
    /// One button of a set, with the choice it stands for.
    Option(String),
    /// An edit box, also for a password. Its height says whether it holds several lines.
    Edit,
    Spin,
    DropDown,
    List,
    /// The list that is always open under the edit box of a combo.
    ComboList,
    Button,
    Toggle,
    /// A box in the chosen color that opens the colors.
    Color,
    /// The colors to choose from, always open.
    Palette,
    Note,
    /// Room that the frame leaves free, for a field that the page draws.
    Own,
    Tab(usize),
    Accept,
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// None for the frame's own parts and for group boxes.
    pub field: Option<FieldId>,
    pub part: Part,
    pub at: Rect,
    /// The text to draw, line by line, without its access-key mark.
    pub lines: Vec<String>,
    /// The letter of the first line that is underlined.
    pub mark: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The inside of the window, below its title.
    pub width: f32,
    pub height: f32,
    /// The tab strip; empty when there is one tab.
    pub tabs: Vec<Placed>,
    /// Where the open tab's controls stand.
    pub panel: Rect,
    /// The controls of each tab, in the order the Tab key visits them.
    pub panels: Vec<Vec<Placed>>,
    /// Where a waiting line or a refused entry's reason shows.
    pub message: Rect,
    /// OK and Cancel, or the one Close button.
    pub buttons: Vec<Placed>,
}

/// Which letter of a caption is its access key.
pub(super) fn marked(label: &str) -> (String, Option<usize>) {
    let (text, key) = caption(label);
    // `&&` is an ampersand; the first other mark names the key.
    let mut at = 0;
    let mut letters = label.chars();
    let mark = key.and_then(|_| loop {
        match letters.next()? {
            '&' => match letters.next()? {
                '&' => at += 1,
                _ => return Some(at),
            },
            _ => at += 1,
        }
    });
    (text, mark)
}

/// How high a label or a note of `lines` lines is.
fn text_height(lines: usize) -> f32 {
    // The first line stands a little below the label's edge, and a page may draw the last one a pixel lower.
    if lines < 2 { LINE } else { lines as f32 * TEXT_LINE + 1.5 }
}

/// `text` in lines no wider than `width`. A word that is wider has a line of its own.
fn wrapped(text: &str, width: f32, sizes: Sizes<'_>) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if line.is_empty() || (sizes.text)(&longer) <= width {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            }
        }
        lines.push(line);
    }
    lines
}

fn plain(field: FieldId, part: Part, at: Rect) -> Placed {
    Placed { field: Some(field), part, at, lines: Vec::new(), mark: None }
}

fn titled(field: Option<FieldId>, part: Part, at: Rect, label: &str) -> Placed {
    let (text, mark) = marked(label);
    Placed { field, part, at, lines: vec![text], mark }
}

fn widest(choices: &[Choice], sizes: Sizes<'_>) -> f32 {
    choices.iter().map(|choice| (sizes.text)(&caption(&choice.label).0)).fold(0., f32::max)
}

fn part(field: &Field, sizes: Sizes<'_>) -> Option<(f32, f32)> {
    (sizes.own)(field.id).or(matches!(field.kind, Kind::Own(_)).then_some(PART))
}

/// Whether a label stands before the control. Lists, long texts and sets of options have it above.
fn beside(field: &Field, sizes: Sizes<'_>) -> bool {
    part(field, sizes).is_none() && matches!(field.kind, Kind::Edit { .. } | Kind::Password { .. } | Kind::Spin { .. } | Kind::DropDown(_) | Kind::Color { .. })
}

/// The room of a palette with so many colors under each heading and so many rows with a caption, as CalcForms'
/// ColorPalette lays them out.
fn palette_size(sections: &[usize], rows: usize) -> (f32, f32) {
    const PITCH: f32 = 15.75;
    const EDGE: f32 = 4.5;
    let colors: f32 = sections.iter().map(|count| 15. + count.div_ceil(PALETTE_COLUMNS) as f32 * PITCH).sum();
    (PALETTE_COLUMNS as f32 * PITCH - 3. + 2. * EDGE, colors + rows as f32 * 18. + 2. * EDGE)
}

/// How wide a control wants to be, without a label beside it.
fn natural(field: &Field, sizes: Sizes<'_>) -> f32 {
    if let Some((width, _)) = part(field, sizes) {
        return width;
    }
    let text = (sizes.text)(&caption(field.label).0);
    match &field.kind {
        Kind::Check => MARK + text,
        Kind::Options(choices) => MARK + widest(choices, sizes),
        Kind::DropDown(choices) => (widest(choices, sizes) + 2. * INSET + ARROW).clamp(60., 220.),
        Kind::Color { automatic } => {
            ((sizes.text)(automatic) + 2. * INSET + ARROW).max(90.)
        }
        Kind::List(choices, _) => (widest(choices, sizes) + 2. * INSET + ARROW).clamp(120., 280.),
        Kind::Combo(choices) => (widest(choices, sizes) + 2. * INSET + ARROW).clamp(80., 220.),
        Kind::Edit { max_length } | Kind::Password { max_length } if *max_length <= 6 => 40.,
        Kind::Edit { .. } | Kind::Password { .. } => 140.,
        Kind::Multiline { .. } | Kind::Own(_) => PART.0,
        Kind::Spin { .. } => 48.,
        Kind::Palette { .. } => palette_size(&[], 0).0,
        Kind::Button | Kind::Toggle => BUTTON.0.max(text + 2. * INSET),
        Kind::Note => text.min(WIDEST),
    }
}

/// How wide the labels before the controls of a run are. A label too long for that goes above its control.
fn label_width(fields: &[&Field], sizes: Sizes<'_>) -> f32 {
    fields.iter().filter(|field| beside(field, sizes)).map(|field| (sizes.text)(&caption(field.label).0))
        .filter(|width| *width <= WIDEST_LABEL).fold(0., f32::max)
}

struct Group<'a> {
    caption: &'static str,
    /// It starts a new column of groups.
    beside: bool,
    /// Side by side; nearly always one.
    columns: Vec<Vec<&'a Field>>,
}

fn groups<'a>(fields: &'a [Field], shown: &dyn Fn(FieldId) -> bool) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    // A field that is not shown leaves its place at the top of a column to the next one of its group.
    let mut left = None;
    for field in fields {
        if !shown(field.id) {
            left = (field.flow == Flow::Beside).then_some(field.group).or(left);
            continue;
        }
        let taken = left.take() == Some(field.group);
        let beside = taken || field.flow == Flow::Beside;
        match groups.last_mut() {
            Some(group) if group.caption == field.group && field.flow != Flow::Below => {
                if beside {
                    group.columns.push(Vec::new());
                }
                group.columns.last_mut().expect("a group has a column").push(field);
            }
            _ => groups.push(Group { caption: field.group, beside, columns: vec![vec![field]] }),
        }
    }
    groups
}

fn natural_column(fields: &[&Field], sizes: Sizes<'_>) -> f32 {
    let labels = label_width(fields, sizes);
    fields.iter().map(|field| {
        let own = natural(field, sizes);
        if field.flow == Flow::After {
            return labels + LABEL.0 + 140. + GAP.0 + REMARK;
        }
        // Its family has placed what is in it: it is as wide as it is.
        if part(field, sizes).is_some() {
            return own;
        }
        let own = own.min(WIDEST);
        let label = (sizes.text)(&caption(field.label).0);
        if !beside(field, sizes) {
            // Their label stands above them; the other kinds have their text in their own width.
            let above = matches!(field.kind, Kind::Options(_) | Kind::List(..) | Kind::Combo(_) | Kind::Multiline { .. } | Kind::Palette { .. });
            if above { own.max(label.min(WIDEST)) } else { own }
        } else if label <= WIDEST_LABEL && labels > 0. {
            labels + LABEL.0 + own
        } else {
            own.max(label.min(WIDEST))
        }
    }).fold(0., f32::max)
}

fn natural_group(group: &Group<'_>, sizes: Sizes<'_>) -> f32 {
    let edges = if group.caption.is_empty() { 0. } else { 2. * GROUP.1 };
    let columns = group.columns.iter().map(|column| natural_column(column, sizes) + GAP.0).sum::<f32>() - GAP.0;
    columns.max((sizes.text)(group.caption) + INSET) + edges
}

/// Places one field across `width` from `(x, y)` down and returns where it ends.
fn place(field: &Field, x: f32, mut y: f32, width: f32, labels: f32, sizes: Sizes<'_>, out: &mut Vec<Placed>) -> f32 {
    let id = field.id;
    if let Some((_, height)) = part(field, sizes) {
        if !field.label.is_empty() {
            out.push(titled(Some(id), Part::Label, Rect::new(x, y, width, LINE), field.label));
            y += LINE + LABEL.1;
        }
        out.push(plain(id, Part::Own, Rect::new(x, y, width, height)));
        return y + height;
    }
    let label = caption(field.label).0;
    let own = natural(field, sizes).min(width);
    let above = |y: &mut f32, out: &mut Vec<Placed>| {
        if !label.is_empty() {
            out.push(titled(Some(id), Part::Label, Rect::new(x, *y, width, LINE), field.label));
            *y += LINE + LABEL.1;
        }
    };
    match &field.kind {
        Kind::Check => {
            out.push(titled(Some(id), Part::Check, Rect::new(x, y, own, CHECK), field.label));
            y + CHECK
        }
        Kind::Options(choices) => {
            above(&mut y, out);
            for (at, choice) in choices.iter().enumerate() {
                y += if at == 0 { 0. } else { GAP.1 };
                let wide = (MARK + (sizes.text)(&caption(&choice.label).0)).min(width);
                out.push(titled(Some(id), Part::Option(choice.value.clone()), Rect::new(x, y, wide, CHECK), &choice.label));
                y += CHECK;
            }
            y
        }
        Kind::Edit { .. } | Kind::Password { .. } | Kind::Spin { .. } | Kind::DropDown(_) | Kind::Color { .. } => {
            let (mut left, mut wide) = (x, width);
            if !label.is_empty() && (sizes.text)(&label) <= WIDEST_LABEL {
                let at = Rect::new(x, y + (BOX - LINE) / 2., (sizes.text)(&label), LINE);
                out.push(titled(Some(id), Part::Label, at, field.label));
                left += labels + LABEL.0;
                wide -= labels + LABEL.0;
            } else if !label.is_empty() {
                let lines = wrapped(&label, width, sizes);
                let high = text_height(lines.len());
                let mark = marked(field.label).1;
                out.push(Placed { lines, mark, ..plain(id, Part::Label, Rect::new(x, y, width, high)) });
                y += high + LABEL.1;
            }
            match &field.kind {
                // An edit box fills the line, except one for a few characters.
                Kind::Edit { max_length } | Kind::Password { max_length } if *max_length > 6 => {
                    out.push(plain(id, Part::Edit, Rect::new(left, y, wide, BOX)));
                }
                Kind::Edit { .. } | Kind::Password { .. } => out.push(plain(id, Part::Edit, Rect::new(left, y, own.min(wide), BOX))),
                Kind::Spin { .. } => out.push(plain(id, Part::Spin, Rect::new(left, y, own.min(wide), BOX))),
                Kind::Color { .. } => out.push(plain(id, Part::Color, Rect::new(left, y, own.min(wide), BOX))),
                _ => out.push(plain(id, Part::DropDown, Rect::new(left, y, own.min(wide), BOX))),
            }
            y + BOX
        }
        Kind::List(_, rows) => {
            above(&mut y, out);
            let high = dna_forms::list_height(usize::from(*rows)) as f32;
            out.push(plain(id, Part::List, Rect::new(x, y, width, high)));
            y + high
        }
        Kind::Combo(_) => {
            above(&mut y, out);
            out.push(plain(id, Part::Edit, Rect::new(x, y, own, BOX)));
            let high = dna_forms::list_height(6) as f32;
            out.push(plain(id, Part::ComboList, Rect::new(x, y + BOX, own, high)));
            y + BOX + high
        }
        Kind::Multiline { .. } => {
            above(&mut y, out);
            let high = 5. * LINE + 4. * DOWN;
            out.push(plain(id, Part::Edit, Rect::new(x, y, width, high)));
            y + high
        }
        Kind::Palette { none, theme } => {
            above(&mut y, out);
            // Room for one color from outside the palette, under a heading of its own.
            let (own, high) = palette_size(&[theme.len(), STANDARD_COLORS.len() - 2, 1], usize::from(!none.is_empty()) + 1);
            out.push(plain(id, Part::Palette, Rect::new(x, y, own, high)));
            y + high
        }
        Kind::Note => {
            let own = field.label.trim().is_empty().then(|| (sizes.said)(id).unwrap_or_default());
            let lines = wrapped(own.as_deref().unwrap_or(field.label), width, sizes);
            let high = text_height(lines.len().max(field.label.lines().count()));
            out.push(Placed { lines, ..plain(id, Part::Note, Rect::new(x, y, width, high)) });
            y + high
        }
        // It had its place above.
        Kind::Own(_) => y,
        Kind::Button | Kind::Toggle => {
            let part = if field.kind == Kind::Button { Part::Button } else { Part::Toggle };
            out.push(titled(Some(id), part, Rect::new(x, y, own, BUTTON.1), field.label));
            y + BUTTON.1
        }
    }
}

/// Places a note at the right end of the box before it.
fn remark(field: &Field, sizes: Sizes<'_>, out: &mut Vec<Placed>) {
    let Some(of) = out.iter_mut().rfind(|one| one.part == Part::Edit) else { return };
    let right = of.at.right();
    of.at.width -= REMARK + GAP.0;
    let at = Rect::new(right - REMARK, of.at.y + (BOX - LINE) / 2., REMARK, LINE);
    let mut text = (sizes.said)(field.id).unwrap_or_default().replace(['\r', '\n'], " ");
    if (sizes.text)(&text) > REMARK {
        // Text this long is never seen whole, and measuring it letter by letter takes its time.
        text = text.chars().take(80).collect();
        while (sizes.text)(&text) + (sizes.text)("…") > REMARK && text.pop().is_some() {}
        text.push('…');
    }
    out.push(Placed { lines: vec![text], ..plain(field.id, Part::Note, at) });
}

/// Places a column's fields under each other, buttons that follow one another side by side where there is room.
fn column(fields: &[&Field], x: f32, mut y: f32, width: f32, sizes: Sizes<'_>, out: &mut Vec<Placed>) -> f32 {
    let labels = label_width(fields, sizes);
    let pressed = |field: &Field| matches!(field.kind, Kind::Button | Kind::Toggle);
    let (mut row, mut first) = (None::<f32>, true);
    for field in fields {
        if field.flow == Flow::After {
            remark(field, sizes, out);
            continue;
        }
        let own = natural(field, sizes);
        if let Some(right) = row.filter(|right| pressed(field) && right + GAP.0 + own <= x + width) {
            place(field, right + GAP.0, y - BUTTON.1, own, labels, sizes, out);
            row = Some(right + GAP.0 + own);
            continue;
        }
        y += if first { 0. } else { GAP.1 };
        first = false;
        y = place(field, x, y, width, labels, sizes, out);
        row = pressed(field).then_some(x + own);
    }
    y
}

/// Places a group with its columns and returns where it ends.
fn stack(group: &Group<'_>, x: f32, top: f32, width: f32, sizes: Sizes<'_>, out: &mut Vec<Placed>) -> f32 {
    let boxed = !group.caption.is_empty();
    let slot = out.len();
    let (mut left, inner, from) = if boxed { (x + GROUP.1, width - 2. * GROUP.1, top + GROUP.0) } else { (x, width, top) };
    let mut y = from;
    for fields in &group.columns {
        // One column fills the room; several are each as wide as they need.
        let wide = if group.columns.len() == 1 { inner } else { natural_column(fields, sizes) };
        y = y.max(column(fields, left, from, wide, sizes, out));
        left += wide + GAP.0;
    }
    if boxed {
        y += GROUP.1;
        let at = Rect::new(x, top, width, y - top);
        out.insert(slot, Placed { field: None, part: Part::Group, at, lines: vec![group.caption.to_owned()], mark: None });
    }
    y
}

/// The controls of one tab from its corner, and the room they take.
fn panel(fields: &[Field], narrowest: f32, shown: &dyn Fn(FieldId) -> bool, sizes: Sizes<'_>) -> (Vec<Placed>, f32, f32) {
    let groups = groups(fields, shown);
    let heights: Vec<f32> = groups.iter().map(|group| stack(group, 0., 0., natural_group(group, sizes), sizes, &mut Vec::new())).collect();
    // The groups fill one column after the other.
    let mut columns: Vec<Vec<usize>> = vec![Vec::new()];
    let mut high = 0.;
    for (at, height) in heights.iter().enumerate() {
        if high > 0. && (groups[at].beside || high + APART + height > TALLEST) {
            columns.push(Vec::new());
            high = 0.;
        }
        high += if high > 0. { APART + height } else { *height };
        columns.last_mut().expect("there is a column").push(at);
    }
    let (mut out, mut x, mut bottom) = (Vec::new(), 0., 0_f32);
    let single = columns.len() == 1;
    for column in &columns {
        let mut width = column.iter().map(|at| natural_group(&groups[*at], sizes)).fold(0., f32::max);
        if single {
            width = width.max(narrowest);
        }
        let mut y = 0.;
        for (place, at) in column.iter().enumerate() {
            y += if place == 0 { 0. } else { APART };
            y = stack(&groups[*at], x, y, width, sizes, &mut out);
        }
        bottom = bottom.max(y);
        x += width + APART;
    }
    (out, (x - APART).max(0.), bottom)
}

fn moved(placed: &mut [Placed], x: f32, y: f32) {
    for one in placed {
        one.at.x += x;
        one.at.y += y;
    }
}

/// Lays the dialog out. A field that is not shown takes no room. Every tab has the room of the largest.
pub fn layout(spec: &Spec, shown: &dyn Fn(FieldId) -> bool, sizes: Sizes<'_>) -> Layout {
    let tabbed = spec.tabs.len() > 1;
    let mut tabs = Vec::new();
    let mut strip = MARGIN.0;
    if tabbed {
        for (at, tab) in spec.tabs.iter().enumerate() {
            let width = (sizes.text)(tab.label) + 2. * INSET;
            tabs.push(titled(None, Part::Tab(at), Rect::new(strip, MARGIN.1, width, TAB), tab.label));
            strip += width;
        }
    }
    // An acknowledgement and a window without OK have one button.
    let acknowledged = spec.accept == "OK" && matches!(&spec.tabs[..], [tab] if matches!(&tab.fields[..], [Field { kind: Kind::Note, .. }]));
    let mut captions = Vec::new();
    if !spec.accept.is_empty() {
        captions.push((Part::Accept, spec.accept));
    }
    if !acknowledged {
        captions.push((Part::Cancel, match spec.accept {
            "" => "Close",
            // The other answer to whether a report goes.
            "Submit" => "Don't send",
            _ => "Cancel",
        }));
    }
    let wide = |text: &str| BUTTON.0.max((sizes.text)(&caption(text).0) + 2. * INSET);
    let footer = captions.iter().map(|(_, text)| wide(text) + GAP.0).sum::<f32>() - GAP.0;
    let inset = if tabbed { (MARGIN.0, MARGIN.1) } else { (0., 0.) };
    let narrowest = NARROWEST.max(footer).max(strip - MARGIN.0 - 2. * inset.0).max((sizes.text)(spec.title));
    let mut panels: Vec<_> = spec.tabs.iter().map(|tab| panel(&tab.fields, narrowest, shown, sizes)).collect();
    let width = panels.iter().map(|(_, width, _)| *width).fold(narrowest, f32::max);
    let height = panels.iter().map(|(.., height)| *height).fold(0., f32::max);
    // A tab of one column is as wide as the widest tab, so its boxes end where the others' do.
    for (at, tab) in spec.tabs.iter().enumerate() {
        if panels[at].1 < width {
            panels[at] = panel(&tab.fields, width, shown, sizes);
        }
    }
    let top = MARGIN.1 + if tabbed { TAB } else { 0. };
    let area = Rect::new(MARGIN.0, top, width + 2. * inset.0, height + 2. * inset.1);
    let panels = panels.into_iter().map(|(mut placed, ..)| {
        moved(&mut placed, area.x + inset.0, area.y + inset.1);
        placed
    }).collect();
    let message = Rect::new(MARGIN.0, area.bottom() + GAP.1, area.width, text_height(2));
    let y = message.bottom() + GAP.1;
    let mut x = area.right() - footer;
    let buttons = captions.into_iter().map(|(part, text)| {
        let at = Rect::new(x, y, wide(text), BUTTON.1);
        x += at.width + GAP.0;
        titled(None, part, at, text)
    }).collect();
    Layout { width: area.right() + MARGIN.0, height: y + BUTTON.1 + MARGIN.1, tabs, panel: area, panels, message, buttons }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::model::Tab;
    use super::*;

    /// Every letter is five points wide.
    pub(crate) const SIZES: Sizes<'static> = Sizes { text: &five, own: &|_| None, said: &|_| None };

    fn five(text: &str) -> f32 {
        text.chars().count() as f32 * 5.
    }

    fn one(fields: Vec<Field>) -> Spec {
        Spec { id: "test", title: "Test", tabs: vec![Tab { id: "test", label: "Test", fields }], accept: "OK" }
    }

    fn all(_: FieldId) -> bool {
        true
    }

    pub(crate) fn overlap(a: Rect, b: Rect) -> bool {
        a.x + 0.01 < b.right() && b.x + 0.01 < a.right() && a.y + 0.01 < b.bottom() && b.y + 0.01 < a.bottom()
    }

    /// Everything is inside the window, and no control lies over another.
    pub(crate) fn sound(name: &str, layout: &Layout) {
        for placed in &layout.panels {
            let controls: Vec<_> = placed.iter().filter(|one| one.part != Part::Group).collect();
            for (at, one) in controls.iter().enumerate() {
                assert!(one.at.x >= layout.panel.x - 0.01 && one.at.right() <= layout.panel.right() + 0.01, "{name}: {one:?} in {:?}", layout.panel);
                assert!(one.at.y >= layout.panel.y - 0.01 && one.at.bottom() <= layout.panel.bottom() + 0.01, "{name}: {one:?} in {:?}", layout.panel);
                for other in &controls[at + 1..] {
                    assert!(!overlap(one.at, other.at), "{name}: {one:?} over {other:?}");
                }
            }
        }
        for button in &layout.buttons {
            assert!(button.at.x >= 0. && button.at.right() <= layout.width && button.at.bottom() <= layout.height, "{name}: {button:?}");
        }
    }

    #[test]
    fn dc_sei2d__labels_stand_in_a_column_before_their_boxes_and_a_hidden_field_takes_no_room() {
        let spec = one(vec![
            Field::new("name", "&Name:", Kind::Edit { max_length: 255 }),
            Field::new("extra", "", Kind::Check),
            Field::new("place", "Lo&cation:", Kind::Edit { max_length: 255 }),
        ]);
        let shown = layout(&spec, &|id| id != "extra", SIZES);
        sound("test", &shown);
        let [name, name_box, place, place_box] = &shown.panels[0][..] else { panic!("{:?}", shown.panels) };
        assert_eq!((name.lines[0].as_str(), name.mark), ("Name:", Some(0)));
        assert_eq!((place.lines[0].as_str(), place.mark), ("Location:", Some(2)));
        assert_eq!(name_box.at.x, place_box.at.x);
        assert_eq!(name_box.at.x, name.at.x + five("Location:") + LABEL.0);
        assert_eq!(place_box.at.y - name_box.at.bottom(), GAP.1);
        assert_eq!(name_box.at.right(), shown.panel.right());
        assert!(layout(&spec, &all, SIZES).height > shown.height);
    }

    #[test]
    fn dc_sei2d__a_long_text_wraps_and_one_button_answers_a_message() {
        let text = "This workbook holds something that cannot be saved in the form that was chosen, so it stays as it is on the disk.";
        let shown = layout(&one(vec![Field::new("note", text, Kind::Note)]), &all, SIZES);
        sound("note", &shown);
        assert_eq!(shown.panels[0][0].lines.join(" "), text);
        assert!(shown.panels[0][0].lines.iter().all(|line| five(line) <= WIDEST));
        assert_eq!(shown.buttons.iter().map(|button| button.lines[0].as_str()).collect::<Vec<_>>(), ["OK"]);
    }

    #[test]
    fn a_note_without_words_of_its_own_says_the_text_of_its_field() {
        let spec = one(vec![Field::new("about", "\n\n\n", Kind::Note), Field::new("name", "Name", Kind::Edit { max_length: 255 })]);
        let high = |said: &'static str| {
            let shown = layout(&spec, &all, Sizes { said: &|_| Some(said.into()), ..SIZES });
            assert_eq!(shown.panels[0][0].lines.join(" "), said);
            shown.height
        };
        // It keeps the room of its empty lines, so a longer text moves nothing.
        assert_eq!(high("Adds."), high("Adds two numbers, and says what they are together."));
    }

    #[test]
    fn dc_sei2d__every_tab_has_the_room_of_the_largest_and_tall_content_goes_into_columns() {
        let group = |name: &'static str| {
            ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].map(move |_| Field::new("check", "A check box", Kind::Check).in_group(name))
        };
        let fields: Vec<_> = ["One", "Two", "Three"].into_iter().flat_map(group).collect();
        let spec = Spec {
            tabs: vec![
                Tab { id: "one", label: "One", fields: vec![Field::new("name", "Name", Kind::Edit { max_length: 255 })] },
                Tab { id: "two", label: "Two", fields },
            ],
            ..one(Vec::new())
        };
        let shown = layout(&spec, &all, SIZES);
        sound("tabs", &shown);
        assert_eq!(shown.tabs.len(), 2);
        assert_eq!(shown.tabs[1].at.x, shown.tabs[0].at.right());
        let boxes: Vec<_> = shown.panels[1].iter().filter(|one| one.part == Part::Group).map(|one| one.at).collect();
        assert_eq!(boxes.len(), 3);
        assert!(boxes[1].y == boxes[0].y && boxes[1].x > boxes[0].right() || boxes[2].x > boxes[0].right(), "{boxes:?}");
    }

    static TABLE: super::super::model::Own = super::super::model::Own::drawn(|_| Default::default());

    #[test]
    fn dc_sei2d__a_part_that_the_family_places_has_the_room_it_asks_for() {
        let spec = one(vec![
            Field::new("table", "", Kind::Own(&TABLE)),
            Field::new("color", "Color:", Kind::Color { automatic: "Automatic" }),
            Field::new("name", "Name:", Kind::Edit { max_length: 255 }),
        ]);
        let own = |id: FieldId| match id {
            "table" => Some((260., 150.)),
            _ => None,
        };
        let shown = layout(&spec, &all, Sizes { own: &own, ..SIZES });
        sound("parts", &shown);
        let parts: Vec<_> = shown.panels[0].iter().filter(|one| one.part == Part::Own).map(|one| (one.at.width, one.at.height)).collect();
        assert_eq!(parts, [(260., 150.)]);
    }

    #[test]
    fn dc_sei2d__fields_can_stand_in_columns_with_more_under_all_of_them() {
        let list = || Kind::List(Choice::plain(&["One", "Two"]), 8);
        let spec = one(vec![
            Field::new("all", "All:", list()),
            Field::new("add", "Add", Kind::Button).beside(),
            Field::new("remove", "Remove", Kind::Button),
            Field::new("chosen", "Chosen:", list()).beside(),
            Field::new("show", "Show it", Kind::Check).below(),
        ]);
        let shown = layout(&spec, &all, SIZES);
        sound("columns", &shown);
        let at = |id, part| shown.panels[0].iter().find(|one| one.field == Some(id) && one.part == part).expect("it is placed").at;
        let (first, second) = (at("all", Part::List), at("chosen", Part::List));
        assert!(first.y == second.y && at("add", Part::Button).x > first.right() && second.x > at("add", Part::Button).right());
        assert!(at("remove", Part::Button).y > at("add", Part::Button).y);
        assert!(at("show", Part::Check).y > second.bottom());
    }

    #[test]
    fn dc_sei2d__a_group_can_stand_beside_the_one_before_it() {
        let check = |id, group| Field::new(id, "Check it", Kind::Check).in_group(group);
        let spec = one(vec![check("a", "One"), check("b", "Two").beside(), check("c", "Two"), check("d", "Three")]);
        for hidden in ["", "b"] {
            let shown = layout(&spec, &|id| id != hidden, SIZES);
            sound("groups", &shown);
            let boxes: Vec<_> = shown.panels[0].iter().filter(|one| one.part == Part::Group).map(|one| one.at).collect();
            assert!(boxes[1].x > boxes[0].right() && boxes[1].y == boxes[0].y && boxes[2].y > boxes[1].bottom(), "{boxes:?}");
        }
    }
}
