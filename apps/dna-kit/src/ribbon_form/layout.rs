//! Where the controls of a ribbon tab stand, in points. It knows no page: the widths of texts come from the
//! caller, so the steps by which a tab gives way in a narrow window are computed and never drawn first.
//!
//! A group is three lines high with its name below them. In a low window every group is one line without names.

use dna_forms::Place;
use dna_skin_runtime::nodes::{CommandNode, NodeKind, NodeLine};

pub const LINE: f64 = 18.;
/// The controls of a group: three lines.
pub const CONTENT: f64 = 3. * LINE;
const NAME: f64 = 15.;
/// A group with its name.
pub const HEIGHT: f64 = CONTENT + NAME;
/// The room beside the controls of a group.
const EDGE: f64 = 4.;
const CORNER: f64 = 12.;
/// What `CalcFormsExtra.RibbonButton` adds to its caption, by its `BestWidth`.
const PAD: f64 = 3.;
const SMALL_PICTURE: f64 = 12.;
const LARGE_PICTURE: f64 = 24.;
const ARROW: f64 = 11.25;
const SECOND_LINE_ARROW: f64 = 9.;

/// Puts the name before a box on the line of the box's own text.
const NAME_TOP: f64 = 2.25;

/// How a node is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// The picture above a caption of one or two lines.
    Large { caption: String },
    /// The picture, with the caption beside it unless it is empty.
    Small { caption: String },
    /// A box to type in or to choose from.
    Field,
    /// What a box is for, before it.
    Name { text: String },
    /// A line between controls.
    Line,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The node's id.
    pub id: String,
    pub shape: Shape,
    pub place: Place,
}

/// The controls of one group from its own left edge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub width: f64,
    pub parts: Vec<Part>,
}

/// A part of a ribbon group: controls side by side on one line or on several.
#[derive(Debug, PartialEq)]
struct Block<'a> {
    form: BlockForm,
    lines: Vec<Vec<&'a CommandNode>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockForm {
    Tall,
    Three,
    Two,
    Corner,
    /// Controls that name no line.
    Plain,
}

/// Divides a group's controls into its blocks, in their order. A control whose line lies above the line before
/// it begins the next block, so three times three small buttons are three columns.
fn blocks_of(nodes: &[CommandNode]) -> Vec<Block<'_>> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut last = 0;
    for node in nodes {
        let (form, line) = match node.line {
            None => (BlockForm::Plain, 0),
            Some(NodeLine::Tall) => (BlockForm::Tall, 0),
            Some(NodeLine::Corner) => (BlockForm::Corner, 0),
            Some(NodeLine::FirstOfThree) => (BlockForm::Three, 0),
            Some(NodeLine::SecondOfThree) => (BlockForm::Three, 1),
            Some(NodeLine::ThirdOfThree) => (BlockForm::Three, 2),
            Some(NodeLine::FirstOfTwo) => (BlockForm::Two, 0),
            Some(NodeLine::SecondOfTwo) => (BlockForm::Two, 1),
        };
        match blocks.last_mut() {
            Some(block) if block.form == form && form != BlockForm::Tall && line == last => {
                block.lines.last_mut().expect("a block has a line").push(node);
            }
            Some(block) if block.form == form && line > last => block.lines.push(vec![node]),
            _ => blocks.push(Block { form, lines: vec![vec![node]] }),
        }
        last = line;
    }
    blocks
}

/// The name a ribbon's button shows: without the dots that say a dialog follows, which only a menu shows.
fn face(label: &str) -> &str {
    label.trim_end_matches("...")
}

/// The name of a large button in two lines, divided where the longer one is shortest. A name of one word has one.
pub fn two_lines(label: &str) -> String {
    let size = |text: &str| text.chars().count();
    label
        .match_indices(' ')
        .map(|(at, _)| (&label[..at], &label[at + 1..]))
        .min_by_key(|(first, second)| size(first).max(size(second)))
        .map_or_else(|| label.to_owned(), |(first, second)| format!("{first}\n{second}"))
}

/// A menu's button that shows only an arrow with a line over it.
pub fn is_arrow(node: &CommandNode) -> bool {
    node.kind == NodeKind::Menu && node.icon.as_deref() == Some("toolbar-menu")
}

fn is_field(node: &CommandNode) -> bool {
    matches!(node.kind, NodeKind::Combo | NodeKind::List)
}

/// A box for names is wider than one for numbers.
fn is_wide(node: &CommandNode) -> bool {
    let names = |text: &str| text.chars().count() > 5;
    let words = |text: &str| names(text) || text.chars().count() > 3 && text.chars().all(char::is_alphabetic);
    node.choices.iter().any(|choice| words(&choice.label)) || node.choices.is_empty() && names(&node.label)
}

/// A button's width by what it shows, as `CalcFormsExtra.RibbonButton` draws it.
pub fn large_width(caption: &str, arrow: bool, size: &dyn Fn(&str) -> f64) -> f64 {
    let (first, second) = caption.split_once('\n').unwrap_or((caption, ""));
    let mut second = if second.is_empty() { 0. } else { size(second) };
    if arrow && second > 0. {
        second += SECOND_LINE_ARROW;
    }
    size(first).max(second).max(LARGE_PICTURE) + 2. * PAD
}

/// The same for a group's button in a low window, which is a small one.
pub fn low_width(caption: &str, size: &dyn Fn(&str) -> f64) -> f64 {
    SMALL_PICTURE + size(caption) + ARROW + 2. * PAD
}

fn small_width(node: &CommandNode, caption: &str, size: &dyn Fn(&str) -> f64) -> f64 {
    let mut width = if node.icon.is_some() { SMALL_PICTURE } else { 0. };
    if !caption.is_empty() {
        width += size(caption) + PAD;
    }
    if node.opens() && !is_arrow(node) {
        width += ARROW - PAD;
    }
    width + 2. * PAD
}

/// What gives way in a group ([`dna_skin_runtime::ribbon::fit`]).
#[derive(Clone, Copy, Debug, Default)]
struct Form {
    /// Large buttons become small ones, three to a column.
    stack: bool,
    /// Captions go where a picture stands for them. With `stack`, those of the large buttons go too.
    bare: bool,
    /// Boxes get narrower.
    slim: bool,
}

struct Pen<'a> {
    form: Form,
    size: &'a dyn Fn(&str) -> f64,
    parts: Vec<Part>,
}

impl Pen<'_> {
    fn put(&mut self, id: &str, shape: Shape, x: f64, y: f64, w: f64, h: f64) {
        self.parts.push(Part { id: id.to_owned(), shape, place: Place { x, y, w, h } });
    }

    /// Draws a node on a line of its own height and gives where the next one begins.
    fn small(&mut self, node: &CommandNode, x: f64, y: f64, named: bool) -> f64 {
        if node.kind == NodeKind::Separator {
            self.put(&node.id, Shape::Line, x + 1.5, y, 1.5, LINE);
            return x + 4.5;
        }
        if is_field(node) {
            let mut x = x;
            if named {
                let width = (self.size)(&node.label).max(32.);
                self.put(&node.id, Shape::Name { text: node.label.clone() }, x + PAD, y + NAME_TOP, width + 1., LINE - 3.5);
                x += width + 3. * PAD;
            }
            let width = match (is_wide(node), self.form.slim) {
                (true, false) => 114.,
                (true, true) => 75.,
                // Room for "100%".
                (false, false) => 54.,
                (false, true) => 46.,
            };
            self.put(&node.id, Shape::Field, x + 1., y, width - 2., LINE - 1.5);
            return x + width;
        }
        let tick = node.icon.as_deref() == Some("check-box");
        let large = node.line == Some(NodeLine::Tall);
        let corner = node.line == Some(NodeLine::Corner);
        let bare = corner || node.icon.is_some() && !tick && if large { self.form.stack && self.form.bare } else { self.form.bare || !node.captioned };
        let caption = if bare { "" } else { face(&node.label) };
        let width = if corner { SMALL_PICTURE + 2. * PAD } else { small_width(node, caption, self.size) };
        self.put(&node.id, Shape::Small { caption: caption.to_owned() }, x, y, width, LINE);
        x + width
    }

    fn large(&mut self, node: &CommandNode, x: f64) -> f64 {
        if is_field(node) || node.kind == NodeKind::Separator {
            return self.small(node, x, LINE, false);
        }
        let caption = two_lines(face(&node.label));
        let width = large_width(&caption, node.opens(), self.size);
        self.put(&node.id, Shape::Large { caption }, x, 0., width, CONTENT);
        x + width
    }
}

/// Lays out one group. `form` names what gives way, `low` is a window without room for three lines.
pub fn group(name: &str, nodes: &[CommandNode], form: &str, low: bool, size: &dyn Fn(&str) -> f64) -> Laid {
    let has = |word: &str| form.split(' ').any(|each| each == word);
    let form = Form { stack: has("stack"), bare: has("bare"), slim: has("slim") };
    let mut pen = Pen { form, size, parts: Vec::new() };
    let mut x = EDGE;
    if low {
        for node in nodes {
            x = pen.small(node, x, 1.5, false);
        }
        return Laid { width: x + EDGE, parts: pen.parts };
    }
    let mut corner = None;
    // The column of small buttons that the large ones make: how many it holds and how far it reaches.
    let mut column: Option<(usize, f64)> = None;
    for block in blocks_of(nodes) {
        if block.form == BlockForm::Corner {
            corner = Some(block.lines[0][0]);
            continue;
        }
        if form.stack && block.form == BlockForm::Tall {
            let (held, reach) = match column {
                Some((held, reach)) if held < 3 => (held, reach),
                Some((_, reach)) => {
                    x = reach;
                    (0, x)
                }
                None => (0, x),
            };
            let end = pen.small(block.lines[0][0], x, held as f64 * LINE, false);
            column = Some((held + 1, reach.max(end)));
            continue;
        }
        if let Some((_, reach)) = column.take() {
            x = reach;
        }
        x = match block.form {
            BlockForm::Tall => pen.large(block.lines[0][0], x),
            _ => {
                let (first, step) = match block.form {
                    BlockForm::Two => (6., LINE + 6.),
                    BlockForm::Plain => (LINE, 0.),
                    _ => (0., LINE),
                };
                let mut reach = x;
                for (at, line) in block.lines.iter().enumerate() {
                    let y = first + step * at as f64;
                    // Boxes under each other, such as Width, Height and Scale, say what they are.
                    let end = line.iter().fold(x, |x, node| pen.small(node, x, y, block.form == BlockForm::Three));
                    reach = reach.max(end);
                }
                reach
            }
        };
    }
    if let Some((_, reach)) = column {
        x = reach;
    }
    let beside = if corner.is_some() { 2. * CORNER } else { 0. };
    let width = (x + EDGE).max(size(name) + beside + 2. * EDGE);
    if let Some(node) = corner {
        pen.put(&node.id, Shape::Small { caption: String::new() }, width - CORNER - 2., HEIGHT - CORNER - 1.5, CORNER, CORNER);
    }
    Laid { width, parts: pen.parts }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    /// Letters of 5 points.
    fn size(text: &str) -> f64 {
        text.chars().count() as f64 * 5.
    }

    fn node(id: &str, kind: NodeKind, label: &str, line: Option<NodeLine>) -> CommandNode {
        let field = matches!(kind, NodeKind::Combo | NodeKind::List);
        CommandNode { line, icon: (!field).then(|| "cut".into()), ..CommandNode::of(id, kind, label) }
    }

    fn font() -> Vec<CommandNode> {
        use NodeLine::*;
        vec![
            node("tall", NodeKind::Menu, "Conditional Formatting", Some(Tall)),
            node("also", NodeKind::Button, "Paste", Some(Tall)),
            node("font", NodeKind::Combo, "Font name", Some(FirstOfTwo)),
            node("size", NodeKind::Combo, "Size", Some(FirstOfTwo)),
            node("bold", NodeKind::Toggle, "Bold", Some(SecondOfTwo)),
            node("fill", NodeKind::Split, "Fill Color", Some(SecondOfTwo)),
            CommandNode { captioned: true, ..node("wrap", NodeKind::Toggle, "Wrap the Cell Text", Some(FirstOfThree)) },
            node("width", NodeKind::Combo, "Width", Some(SecondOfThree)),
            node("dialog", NodeKind::Button, "Font Settings...", Some(Corner)),
        ]
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_control_has_its_own_room_in_every_form() {
        let nodes = font();
        for low in [false, true] {
            for form in ["", "bare", "stack", "slim", "bare stack", "bare slim", "stack slim", "bare stack slim"] {
                let laid = group("Font", &nodes, form, low, &size);
                let height = if low { LINE + 3. } else { HEIGHT };
                for (at, one) in laid.parts.iter().enumerate() {
                    let Place { x, y, w, h } = one.place;
                    assert!(x >= 0. && y >= 0. && x + w <= laid.width && y + h <= height, "{form} {low}: {one:?} in {}", laid.width);
                    for other in &laid.parts[at + 1..] {
                        let b = other.place;
                        assert!(x + w <= b.x || b.x + b.w <= x || y + h <= b.y || b.y + b.h <= y, "{form} {low}: {one:?} and {other:?}");
                    }
                }
                for node in &nodes {
                    let drawn = laid.parts.iter().filter(|part| part.id == node.id && !matches!(part.shape, Shape::Name { .. })).count();
                    assert_eq!(drawn, 1, "{form} {low}: {}", node.id);
                }
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__a_group_stands_in_blocks_of_one_two_or_three_lines() {
        use NodeLine::{Corner, FirstOfThree, FirstOfTwo, SecondOfThree, SecondOfTwo, Tall, ThirdOfThree};
        let named = |lines: &[Option<NodeLine>]| {
            let nodes: Vec<_> = lines.iter().enumerate().map(|(index, line)| node(&index.to_string(), NodeKind::Button, "x", *line)).collect();
            blocks_of(&nodes)
                .iter()
                .map(|block| {
                    let ids = |line: &Vec<&CommandNode>| line.iter().map(|node| node.id.clone()).collect::<String>();
                    format!("{:?} {}", block.form, block.lines.iter().map(ids).collect::<Vec<_>>().join("/"))
                })
                .collect::<Vec<_>>()
        };
        // The clipboard group: a tall button, a column of three and the corner.
        assert_eq!(named(&[Some(Tall), Some(FirstOfThree), Some(SecondOfThree), Some(ThirdOfThree), Some(Corner)]), ["Tall 0", "Three 1/2/3", "Corner 4"]);
        // A toolbar of two lines, and the next one beside it.
        assert_eq!(named(&[Some(FirstOfTwo), Some(FirstOfTwo), Some(SecondOfTwo), Some(FirstOfTwo)]), ["Two 01/2", "Two 3"]);
        // Tall buttons each have their own block; a second column begins where the lines go up again.
        assert_eq!(named(&[Some(Tall), Some(Tall), Some(FirstOfThree), Some(SecondOfThree), Some(FirstOfThree)]), ["Tall 0", "Tall 1", "Three 2/3", "Three 4"]);
        // A group of a view's own that names no lines is one line.
        assert_eq!(named(&[None, None]), ["Plain 01"]);
        assert_eq!(named(&[]), [""; 0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xsjc1__a_large_buttons_name_stands_in_two_lines() {
        assert_eq!(two_lines("Conditional Formatting"), "Conditional\nFormatting");
        assert_eq!(two_lines("Sort & Filter"), "Sort &\nFilter");
        assert_eq!(two_lines("Page Break Preview"), "Page Break\nPreview");
        assert_eq!(two_lines("Paste"), "Paste");
        assert_eq!((face("Selection Pane..."), face("Paste")), ("Selection Pane", "Paste"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_group_gives_way_as_its_form_says() {
        let nodes = font();
        let shape = |form: &str, low: bool, id: &str| {
            group("Font", &nodes, form, low, &size).parts.into_iter().rfind(|part| part.id == id).unwrap()
        };
        assert_eq!(shape("", false, "tall").shape, Shape::Large { caption: "Conditional\nFormatting".into() });
        // The arrow stands after the second line: 11 letters against 10 and the arrow.
        assert_eq!(shape("", false, "tall").place.w, 65.);
        assert_eq!(shape("stack", false, "tall").shape, Shape::Small { caption: "Conditional Formatting".into() });
        assert_eq!(shape("stack", false, "also").place.y, LINE);
        assert_eq!(shape("bare stack", false, "tall").shape, Shape::Small { caption: String::new() });
        assert_eq!(shape("bare", false, "tall").shape, shape("", false, "tall").shape);
        assert_eq!(shape("", false, "wrap").shape, Shape::Small { caption: "Wrap the Cell Text".into() });
        assert_eq!(shape("bare", false, "wrap").shape, Shape::Small { caption: String::new() });
        assert!(shape("slim", false, "font").place.w < shape("", false, "font").place.w);
        let width = |form: &str| group("Font", &nodes, form, false, &size).width;
        assert!(width("stack") > width("bare stack") && width("") > width("bare") && width("") > width("slim"));
        // The dialog's button stands beside the group's name.
        assert!(shape("", false, "dialog").place.y > CONTENT);
        // A group with a long name is as wide as the name.
        assert_eq!(group("A name of thirty letters or so", &nodes[1..2], "", false, &size).width, 158.);
    }
}
