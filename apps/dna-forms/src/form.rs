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

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// Its name in the form, unlike every other: `replace`, `type=linear`. No tab and no line end.
    pub id: String,
    pub kind: Kind,
    pub place: Place,
    /// The group box that holds it: `place` then counts from that box's upper left corner.
    pub parent: Option<String>,
    pub caption: String,
    /// The access key: the caption's first letter that matches it is underlined.
    pub key: Option<char>,
    pub tip: String,
    pub enabled: bool,
    pub shown: bool,
    /// Whether the Tab key stops at it, when it can take the focus at all.
    pub tab_stop: bool,
    pub bold: bool,
    /// An SVG file as text, for a [`Kind::RibbonButton`].
    pub picture: Option<Arc<str>>,
    /// The rows of a list, a drop-down or a tab strip, with one text for each column.
    pub items: Vec<Vec<String>>,
    /// A name for each row, which its page element has as its value. Without names it is the row's first text.
    pub names: Vec<String>,
    pub value: Value,
    /// Attributes of the page element that stands for the control, for screen readers and tests:
    /// `("data-field", "replace")`.
    pub marks: Vec<(String, String)>,
    /// The same for the arrow of a [`Kind::RibbonButton`] with [`Arrow::Split`].
    pub arrow_marks: Vec<(String, String)>,
    /// The rows of a [`Kind::Menu`].
    pub menu: Vec<MenuRow>,
    /// The rows of a [`Kind::Tree`].
    pub tree: Vec<TreeRow>,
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
            tip: String::new(),
            enabled: true,
            shown: true,
            tab_stop: true,
            bold: false,
            picture: None,
            items: Vec::new(),
            names: Vec::new(),
            value: Value::None,
            marks: Vec::new(),
            arrow_marks: Vec::new(),
            menu: Vec::new(),
            tree: Vec::new(),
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
    Check,
    /// One of the options that share `group`: choosing one clears the others.
    Choice { group: String },
    /// `default` has the heavy outline. What Enter and Escape do is the owner's to say.
    Button { default: bool },
    Toggle,
    /// `columns`: their widths in points, empty for one column. `many`: any number of rows can be
    /// chosen. `marks`: a check box before each row.
    List { columns: Vec<f64>, many: bool, marks: bool },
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
    /// Nothing is drawn here: the owner's own page elements stand in this place. One that is not shown stays in
    /// the page and is only invisible.
    Hole,
    /// The rows of a menu, in [`Control::menu`]; [`crate::menu_size`] says how large it wants to be. Rows that
    /// do not fit scroll. Its value is the row that is marked at first. The owner opens the submenus, each a
    /// form of its own.
    Menu,
    /// Rows under rows that open and close, in [`Control::tree`], each with a check box. Its value is the marked row.
    Tree,
}

/// One row of a [`Kind::Tree`].
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    /// The value of its page element.
    pub name: String,
    pub text: String,
    /// 0 for the outermost rows. A row belongs to the last row before it with a lower level.
    pub level: usize,
    pub open: bool,
    /// `None` where only some of the rows below it are checked. That is the owner's to say.
    pub checked: Option<bool>,
    /// Attributes of the page element that stands for the row.
    pub marks: Vec<(String, String)>,
}

/// One row of a [`Kind::Menu`].
#[derive(Clone, Debug, PartialEq)]
pub enum MenuRow {
    Item(MenuItem),
    Heading(String),
    Line,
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
    /// The arrow of a [`Kind::RibbonButton`] was pressed: the owner opens its menu.
    Unfolded { id: String },
    /// An arrow of a [`Kind::Spin`] was pressed.
    Stepped { id: String, up: bool },
    /// A row of a list was double-clicked.
    Opened { id: String, row: usize },
    /// Tab, or Shift+Tab, moved the focus to this hole: the owner takes the page's focus into it. The
    /// owner gives it back with [`crate::Handle::focus_beside`].
    EnteredHole { id: String, forwards: bool },
    /// A row of a [`Kind::Menu`] was chosen: the menu is done.
    Chosen { id: String, row: String },
    /// A row wants its submenu, beside `top`, which counts in points from the menu's upper edge. `by_pointer`:
    /// the pointer rested on the row, so the submenu does not take the keys yet.
    Submenu { id: String, row: String, top: f64, by_pointer: bool },
    /// The mark went to another row while a submenu was open: it closes.
    SubmenuLeft { id: String },
    /// The check box of a [`Kind::Tree`]'s row was changed.
    Checked { id: String, row: usize, on: bool },
    /// A row of a [`Kind::Tree`] was opened or closed.
    Expanded { id: String, row: usize, open: bool },
    /// Escape, or the Left key, which goes back only from a submenu.
    LeftMenu { id: String, escape: bool },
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
        }
    }
}

/// The size of all text in DNA Calc's own forms, in points.
pub const FONT_SIZE: f64 = 9.0;
pub(crate) const FONT: &str = "Segoe UI";
