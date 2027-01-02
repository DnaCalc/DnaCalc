//! A form as plain data: what it shows now. The person's changes come back as [`Event`]s, and the
//! owner answers with the next [`Form`]. Places are in points from the form's upper left corner,
//! or from the upper left corner inside the group box that holds the control.

use std::sync::Arc;

/// A rectangle in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub title: String,
    pub width: f64,
    pub height: f64,
    /// In the order of the Tab key. A group box stands before what it holds.
    pub controls: Vec<Control>,
}

impl Form {
    /// The form folded to its [`Kind::Reference`] called `id`, as wide as before. Every other control stays, unseen.
    pub fn folded_to(&self, id: &str) -> Self {
        const EDGE: f64 = 4.5;
        let mut form = self.clone();
        for control in &mut form.controls {
            if control.id != id {
                control.shown = false;
            } else if let Kind::Reference { folded } = &mut control.kind {
                *folded = true;
                form.height = control.place.h + 2. * EDGE;
                control.parent = None;
                control.place = Place { x: EDGE, y: EDGE, w: form.width - 2. * EDGE, h: control.place.h };
            }
        }
        form
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// Its name in the form, unlike every other: `replace`, `type=linear`. No tab and no line end.
    pub id: String,
    pub kind: Kind,
    pub place: Place,
    /// The group box that holds it: `place` then counts from that box's upper left corner.
    pub parent: Option<String>,
    pub caption: String,
    /// The access key: the caption's first letter that matches it is underlined, or the one that `underlined` says.
    pub key: Option<char>,
    /// The place in the caption of the letter to underline, from 0.
    pub underlined: Option<usize>,
    pub tip: String,
    pub enabled: bool,
    pub shown: bool,
    /// Whether the Tab key stops at it, when it can take the focus at all.
    pub tab_stop: bool,
    pub bold: bool,
    /// The font of its text and the size in points, where it isn't the one of DNA Calc's own forms.
    pub font: Option<(Arc<str>, f64)>,
    /// Whether texts stand as in the dialogs of Windows: those of a box and of a list's rows start close to the edge, a
    /// check box and a choice have one line, and a text wider than its button loses only its end.
    pub close: bool,
    /// An SVG file as text, for a [`Kind::RibbonButton`] or in the place of a label's text. Its first `width` and `height` are its size in pixels, or it is
    /// drawn as if it were 32 by 32.
    pub picture: Option<Arc<str>>,
    /// The rows of a list, a drop-down or a tab strip, with one text for each column.
    pub items: Vec<Vec<String>>,
    /// A name for each row, which its page element has as its value. Without names it is the row's first text.
    pub names: Vec<String>,
    /// Attributes of the page element of each row, as `marks`. It can be shorter than the rows.
    pub row_marks: Vec<Vec<(String, String)>>,
    pub value: Value,
    /// Attributes of the page element that stands for the control, for screen readers and tests:
    /// `("data-field", "replace")`.
    pub marks: Vec<(String, String)>,
    /// The same for the arrow of a [`Kind::RibbonButton`] with [`Arrow::Split`], for the button of a
    /// [`Kind::Reference`], and for the button of a [`Kind::SheetTabs`] for a new sheet.
    pub arrow_marks: Vec<(String, String)>,
    /// The rows of a [`Kind::Menu`], or what stands in a [`Kind::Gallery`].
    pub menu: Vec<MenuRow>,
    /// The rows of a [`Kind::Tree`].
    pub tree: Vec<TreeRow>,
    /// The tabs of a [`Kind::SheetTabs`]. Its value is the active one.
    pub sheets: Vec<SheetTab>,
}

impl Control {
    pub fn new(id: impl Into<String>, kind: Kind, place: Place) -> Self {
        Self {
            id: id.into(),
            kind,
            place,
            parent: None,
            caption: String::new(),
            key: None,
            underlined: None,
            tip: String::new(),
            enabled: true,
            shown: true,
            tab_stop: true,
            bold: false,
            font: None,
            close: false,
            picture: None,
            items: Vec::new(),
            names: Vec::new(),
            row_marks: Vec::new(),
            value: Value::None,
            marks: Vec::new(),
            arrow_marks: Vec::new(),
            menu: Vec::new(),
            tree: Vec::new(),
            sheets: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Label { wrap: bool },
    /// A box with its caption in the upper line, around other controls. Without a caption nothing is drawn.
    Group,
    /// `most`: the longest text it takes, 0 for any.
    Text { lines: bool, secret: bool, locked: bool, most: u32 },
    /// Excel's RefEdit: a box for a reference that ends in a button, which is reported as [`Event::Unfolded`]. The
    /// owner folds the window then, points at cells and gives the box its text. `folded`: the button points back.
    Reference { folded: bool },
    Check,
    /// One of the options that share `group`: choosing one clears the others.
    Choice { group: String },
    /// `default` has the heavy outline. What Enter and Escape do is the owner's to say.
    Button { default: bool },
    Toggle,
    /// `columns`: their widths in points, empty for one column. `marks`: a check box before each row.
    List { columns: Vec<f64>, choose: Choose, marks: bool },
    /// A closed list that opens: one of its rows is the value.
    Drop,
    /// A text field with a list of texts to choose from.
    Combo,
    /// Colors to choose from, in `items`: a row with one text is a heading, a row with two is a color as
    /// `RRGGBB` and its name. `automatic` and `none` are the captions of the rows for the automatic color,
    /// which is shown as `automatic_color`, and for no color; `more` is that of a row that is reported as
    /// [`Event::Pressed`]. An empty caption leaves the row out. `drop`: a colored box that opens them.
    Palette { columns: u32, automatic: String, automatic_color: u32, none: String, more: String, drop: bool },
    /// Two arrows, up and down.
    Spin,
    /// A picture with its caption beside it, or below it when `large`. A click leaves the focus where it was.
    RibbonButton { large: bool, arrow: Arrow },
    /// A part of a ribbon around other controls: its caption at the bottom and a line at its right edge.
    RibbonGroup,
    Tabs,
    /// The rows of a menu, in [`Control::menu`]; [`crate::menu_size`] says how large it wants to be. Rows that
    /// do not fit scroll. Its value is the row that is marked at first. The owner opens the submenus, each a
    /// form of its own.
    Menu,
    /// Pictures to choose from, in lines of `columns`: the [`MenuRow::Picture`]s of [`Control::menu`], with its
    /// headings, lines and rows over the whole width between them. `width` and `height` are the room of one
    /// picture, in points. [`crate::gallery_size`] says how large it wants to be; a lower one scrolls.
    Gallery { columns: usize, width: f64, height: f64, captions: Captions },
    /// Rows that open and close, in [`Control::tree`], which scroll when they don't fit. `checks`: a check box
    /// before each.
    Tree { checks: bool },
    /// The tabs of a workbook's sheets, in [`Control::sheets`]. Ones that don't fit scroll. A click on one is the
    /// owner's, from its page element; the form only says where one was dropped. `add`: whether the button for a
    /// new sheet, which stands after the last, can be used, and `None` without one. `moves`: whether tabs can be
    /// dragged.
    SheetTabs { add: Option<bool>, moves: bool },
    /// A value on a line, as for a zoom. The middle of the line is `middle`, and both halves have their own scale.
    Slider { least: f64, middle: f64, most: f64 },
}

/// One tab of a [`Kind::SheetTabs`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetTab {
    /// Its name among the tabs, unlike every other. No tab and no line end.
    pub id: String,
    pub text: String,
    /// The color of the tab, as 0xRRGGBB, and whether its text is light on it.
    pub color: Option<(u32, bool)>,
    /// Whether it belongs to the group of selected sheets.
    pub selected: bool,
    /// Whether it belongs to the sheets of a reference that is being picked.
    pub in_span: bool,
    pub enabled: bool,
    /// It keeps its place without its text: the owner has a field there.
    pub vacant: bool,
    /// Short texts after its own, each with a color as 0xRRGGBB and the attributes of its page element.
    pub notes: Vec<(String, u32, Vec<(String, String)>)>,
    /// Attributes of the page element that stands for the tab.
    pub marks: Vec<(String, String)>,
}

/// Where the captions of a [`Kind::Gallery`]'s pictures stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Captions {
    /// Only its page element has it.
    #[default]
    None,
    /// In the middle of the picture.
    Over,
    Below,
}

/// One row of a [`Kind::Tree`]. It belongs to the last row before it with a lower `level`, from 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeRow {
    /// Its name in the tree, unlike every other. No tab and no line end.
    pub id: String,
    pub text: String,
    pub level: usize,
    /// A paler text at the right.
    pub detail: String,
    /// Whether it can be chosen.
    pub enabled: bool,
    /// Whether the rows below it show.
    pub open: bool,
    /// It is closed, and the rows below it aren't in the tree: they come once [`Event::Expanded`] says that it opened.
    pub more: bool,
    /// Its check box: `None` where only some of the rows below it are checked.
    pub checked: Option<bool>,
    /// Attributes of the page element that stands for the row.
    pub marks: Vec<(String, String)>,
}

/// How many rows of a [`Kind::List`] can be chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choose {
    #[default]
    One,
    /// Any number: a click takes a row or leaves it.
    Many,
    /// Any number: a click takes one row alone, with Ctrl one more, with Shift all up to it.
    Extended,
}

/// One row of a [`Kind::Menu`], or one thing in a [`Kind::Gallery`].
#[derive(Clone, Debug, PartialEq)]
pub enum MenuRow {
    Item(MenuItem),
    Heading(String),
    Line,
    /// A picture of a gallery. `checked` is the one in use now.
    Picture(MenuItem),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    /// Its name in the menu, unlike every other. No tab and no line end.
    pub id: String,
    pub caption: String,
    /// The access key: the caption's first letter that matches it is underlined.
    pub key: Option<char>,
    /// The text at the right, such as `Ctrl+C`.
    pub shortcut: String,
    /// The picture before the caption, as [`Control::picture`].
    pub picture: Option<Arc<str>>,
    pub enabled: bool,
    pub checked: bool,
    /// Whether it opens a submenu, and whether that is open now.
    pub submenu: Option<bool>,
    /// Attributes of the page element that stands for the row.
    pub marks: Vec<(String, String)>,
}

impl MenuItem {
    pub fn new(id: impl Into<String>, caption: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            caption: caption.into(),
            key: None,
            shortcut: String::new(),
            picture: None,
            enabled: true,
            checked: false,
            submenu: None,
            marks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    None,
    /// A text field and a [`Kind::Combo`]. Lines end with `\n`.
    Text(String),
    /// A check box, a toggle or an option. `None` is the grey mark.
    Flag(Option<bool>),
    /// The chosen rows of a list, a [`Kind::Drop`] or a tab strip, from 0.
    Rows(Vec<usize>),
    /// The choice of a [`Kind::Palette`].
    Color(Pick),
    /// How a [`Kind::RibbonButton`] looks.
    Face(Face),
    /// The value of a [`Kind::Slider`].
    Number(f64),
}

/// The arrow of a [`Kind::RibbonButton`], which asks for a menu with [`Event::Unfolded`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrow {
    #[default]
    None,
    /// The whole button asks for the menu.
    Whole,
    /// The arrow asks for the menu; the rest of the button is pressed.
    Split,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Face {
    /// Whether what it switches is on, for a button that switches something.
    pub on: Option<bool>,
    /// Whether its menu is open.
    pub open: bool,
    /// A color under the picture, as 0xRRGGBB.
    pub mark: Option<u32>,
}

/// What is chosen in a [`Kind::Palette`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    Nothing,
    Automatic,
    NoColor,
    /// One of the colors, from 0, without counting the headings.
    Color(usize),
}

/// What the person did.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A value changed. The form shows it already.
    Changed { id: String, value: Value },
    /// A button was pressed.
    Pressed { id: String },
    /// The arrow of a [`Kind::RibbonButton`] was pressed: the owner opens its menu. Or the button of a
    /// [`Kind::Reference`]: the owner folds the window or brings it back.
    Unfolded { id: String },
    /// An arrow of a [`Kind::Spin`] was pressed.
    Stepped { id: String, up: bool },
    /// A row of a list was double-clicked.
    Opened { id: String, row: usize },
    /// A row of a [`Kind::Menu`], a [`Kind::Gallery`] or a [`Kind::Tree`] was chosen: a menu or gallery is done.
    Chosen { id: String, row: String },
    /// The rows below a row of a [`Kind::Tree`] opened or closed. The form shows it already.
    Expanded { id: String, row: String, open: bool },
    /// The check box of a row of a [`Kind::Tree`] changed. The form shows it already.
    Checked { id: String, row: String, on: bool },
    /// A tab of a [`Kind::SheetTabs`] was dropped before another, or at the end; `copies`: Ctrl was down.
    Dropped { id: String, tab: String, before: Option<String>, copies: bool },
    /// A row wants its submenu, beside `top`, which counts in points from the menu's upper edge. `by_pointer`:
    /// the pointer rested on the row, so the submenu does not take the keys yet.
    Submenu { id: String, row: String, top: f64, by_pointer: bool },
    /// The mark went to another row while a submenu was open: it closes.
    SubmenuLeft { id: String },
    /// Escape, or the Left key, which goes back only from a submenu.
    LeftMenu { id: String, escape: bool },
}

impl Event {
    /// The name of the control it is about.
    pub fn id_mut(&mut self) -> &mut String {
        match self {
            Event::Changed { id, .. }
            | Event::Pressed { id }
            | Event::Unfolded { id }
            | Event::Stepped { id, .. }
            | Event::Opened { id, .. }
            | Event::Chosen { id, .. }
            | Event::Expanded { id, .. }
            | Event::Checked { id, .. }
            | Event::Dropped { id, .. }
            | Event::Submenu { id, .. }
            | Event::SubmenuLeft { id }
            | Event::LeftMenu { id, .. } => id,
        }
    }
}

/// Colors as 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub ground: u32,
    pub field: u32,
    pub ink: u32,
    pub pale_ink: u32,
    pub line: u32,
    pub accent: u32,
    pub ink_on_accent: u32,
    pub button: u32,
    pub pressed_button: u32,
    /// The radius of the corners of buttons and fields, in tenths of a point.
    pub corner: u32,
    /// The edges of a button, a pressed button, a field and a menu, each from its outer light to its outer shade; -1 for
    /// none (`OxUseLook` of CalcForms).
    pub edges: [i32; 16],
    /// The letters that text was measured with. Others make another form of it.
    pub letters: u32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            ground: 0xF4F7F8,
            field: 0xFFFFFF,
            ink: 0x17282E,
            pale_ink: 0x7A8F98,
            line: 0xB4C4CA,
            accent: 0x318995,
            ink_on_accent: 0xFFFFFF,
            button: 0xFFFFFF,
            pressed_button: 0xD5E7EA,
            corner: 22,
            edges: [-1; 16],
            letters: 0,
        }
    }
}

/// The size of all text in DNA Calc's own forms, in points.
pub const FONT_SIZE: f64 = 9.0;
pub(crate) const FONT: &str = "Segoe UI";
