//! What a UserForm's designer saved: the form and its controls as the VBE laid them out.
//!
//! The reader of the binary designer storage (MS-OFORMS) lives with the project reader; this is
//! the portable model the runtime and every presenter share. Sizes are in points.

/// One MSForms control type, as the site's `ClsidCacheIndex` or a MorphData `DisplayStyle` names
/// it (MS-OFORMS 2.4.5, 2.5.20.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Label,
    TextBox,
    CommandButton,
    CheckBox,
    OptionButton,
    ToggleButton,
    ComboBox,
    ListBox,
    Frame,
    MultiPage,
    TabStrip,
    ScrollBar,
    SpinButton,
    Image,
}

impl ControlKind {
    /// The MSForms coclass that types the control's member of the form class.
    pub fn class(self) -> &'static str {
        match self {
            Self::Label => "Label",
            Self::TextBox => "TextBox",
            Self::CommandButton => "CommandButton",
            Self::CheckBox => "CheckBox",
            Self::OptionButton => "OptionButton",
            Self::ToggleButton => "ToggleButton",
            Self::ComboBox => "ComboBox",
            Self::ListBox => "ListBox",
            Self::Frame => "Frame",
            Self::MultiPage => "MultiPage",
            Self::TabStrip => "TabStrip",
            Self::ScrollBar => "ScrollBar",
            Self::SpinButton => "SpinButton",
            Self::Image => "Image",
        }
    }

    /// The type a cached `ClsidCacheIndex` names (MS-OFORMS 2.4.5). MorphData (15) needs its
    /// `DisplayStyle`; [`Self::from_display_style`] reads that.
    pub fn from_cache_index(index: u16) -> Option<Self> {
        Some(match index {
            12 => Self::Image,
            14 => Self::Frame,
            16 => Self::SpinButton,
            17 => Self::CommandButton,
            18 => Self::TabStrip,
            21 => Self::Label,
            23 => Self::TextBox,
            24 => Self::ListBox,
            25 => Self::ComboBox,
            26 => Self::CheckBox,
            27 => Self::OptionButton,
            28 => Self::ToggleButton,
            47 => Self::ScrollBar,
            57 => Self::MultiPage,
            _ => return None,
        })
    }

    /// The MorphData control a `DisplayStyle` makes (MS-OFORMS 2.5.20.1).
    pub fn from_display_style(style: u8) -> Option<Self> {
        Some(match style {
            1 => Self::TextBox,
            2 => Self::ListBox,
            3 | 7 => Self::ComboBox,
            4 => Self::CheckBox,
            5 => Self::OptionButton,
            6 => Self::ToggleButton,
            _ => return None,
        })
    }

    /// Whether the control holds a list (AddItem, List, ListIndex).
    pub fn has_list(self) -> bool {
        matches!(self, Self::ListBox | Self::ComboBox)
    }

    /// Whether the control's Value is a check state.
    pub fn is_check(self) -> bool {
        matches!(self, Self::CheckBox | Self::OptionButton | Self::ToggleButton)
    }
}

/// A font as the designer saved it (MS-OFORMS 2.3 `TextProps`, or a `StdFont`).
#[derive(Clone, Debug, PartialEq)]
pub struct FontDesign {
    pub name: String,
    /// Points.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
}

impl Default for FontDesign {
    /// The file format default: an 8-point font (FontHeight 160 twips, MS-OFORMS 2.5.27). The face
    /// is the one the VBE gives a new form.
    fn default() -> Self {
        Self {
            name: "Tahoma".into(),
            size: 8.0,
            bold: false,
            italic: false,
            underline: false,
            strikeout: false,
        }
    }
}

/// The saved PictureSizeMode, PictureAlignment and PictureTiling of an Image, a Frame or a form.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PictureFit {
    pub size_mode: Option<u8>,
    pub alignment: Option<u8>,
    pub tiled: bool,
}

/// One saved control.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlDesign {
    pub name: String,
    pub kind: ControlKind,
    /// The index of the containing Frame in the form's control list, if any.
    pub parent: Option<usize>,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub caption: String,
    /// The saved Value as text (TextBox text, "1"/"0" for a check, a list's selected text).
    pub value: String,
    pub tag: String,
    pub tip: String,
    pub control_source: String,
    pub row_source: String,
    pub group_name: String,
    pub tab_index: i16,
    pub tab_stop: bool,
    pub visible: bool,
    pub enabled: bool,
    pub locked: bool,
    pub default: bool,
    pub cancel: bool,
    pub word_wrap: bool,
    pub multi_line: bool,
    pub auto_size: bool,
    pub accelerator: Option<char>,
    pub password_char: Option<char>,
    pub max_length: u32,
    /// OLE_COLOR values (MS-OFORMS 2.4.9): a system colour has its high bit set.
    pub back_color: u32,
    pub fore_color: u32,
    /// fmBackStyle: false is transparent.
    pub back_style_opaque: bool,
    pub special_effect: u8,
    pub border_style: u8,
    /// fmTextAlign: 1 left, 2 centre, 3 right.
    pub text_align: u8,
    pub column_count: i16,
    pub bound_column: u16,
    pub text_column: i16,
    pub list_rows: u16,
    pub multi_select: u8,
    /// A ComboBox whose text part only takes list items (fmStyleDropDownList).
    pub drop_list: bool,
    pub column_heads: bool,
    /// The saved `VariousPropertyBits` (MS-OFORMS 2.5.96.1), if any differ from the default.
    pub various: Option<u32>,
    /// Points of each column with a width of its own.
    pub column_widths: Vec<Option<f64>>,
    pub list_width: f32,
    pub take_focus_on_click: bool,
    /// The picture file that the control shows.
    pub picture: Option<Vec<u8>>,
    /// The saved `PicturePosition` (MS-OFORMS 2.4.6).
    pub picture_position: Option<u32>,
    pub picture_fit: PictureFit,
    pub font: FontDesign,
    /// For a ScrollBar or SpinButton.
    pub min: i32,
    pub max: i32,
    pub small_change: i32,
    pub large_change: i32,
    /// A ScrollBar's or SpinButton's orientation: -1 automatic (by shape), 0 vertical, 1
    /// horizontal (`fmOrientation`).
    pub orientation: i32,
    /// A MultiPage's pages or a TabStrip's tabs, in order.
    pub pages: Vec<PageDesign>,
    /// For a control on a MultiPage (its `parent`), the page it is on.
    pub page: Option<usize>,
}

/// One page of a MultiPage or tab of a TabStrip (MS-OFORMS 2.2.6, 2.2.9).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageDesign {
    pub name: String,
    pub caption: String,
    pub tip: String,
    pub accelerator: Option<char>,
}

impl ControlDesign {
    /// A control of `kind` with the file format defaults (MS-OFORMS 2.5).
    pub fn new(name: &str, kind: ControlKind) -> Self {
        let morph = matches!(
            kind,
            ControlKind::TextBox
                | ControlKind::ListBox
                | ControlKind::ComboBox
                | ControlKind::CheckBox
                | ControlKind::OptionButton
                | ControlKind::ToggleButton
        );
        Self {
            name: name.into(),
            kind,
            parent: None,
            left: 0.0,
            top: 0.0,
            width: 72.0,
            height: 18.0,
            caption: String::new(),
            value: String::new(),
            tag: String::new(),
            tip: String::new(),
            control_source: String::new(),
            row_source: String::new(),
            group_name: String::new(),
            tab_index: 0,
            tab_stop: true,
            visible: true,
            enabled: true,
            locked: false,
            default: false,
            cancel: false,
            word_wrap: matches!(kind, ControlKind::Label) || morph,
            multi_line: false,
            auto_size: false,
            accelerator: None,
            password_char: None,
            max_length: 0,
            back_color: if morph { 0x8000_0005 } else { 0x8000_000F },
            fore_color: if morph { 0x8000_0008 } else { 0x8000_0012 },
            back_style_opaque: true,
            special_effect: if morph && kind != ControlKind::ToggleButton { 2 } else { 0 },
            border_style: 0,
            text_align: 1,
            column_count: 1,
            bound_column: 1,
            text_column: -1,
            list_rows: 8,
            multi_select: 0,
            drop_list: false,
            column_heads: false,
            various: None,
            column_widths: Vec::new(),
            list_width: 0.0,
            take_focus_on_click: true,
            picture: None,
            picture_position: None,
            picture_fit: PictureFit::default(),
            font: FontDesign::default(),
            min: 0,
            max: 32767,
            small_change: 1,
            large_change: 1,
            orientation: -1,
            pages: Vec::new(),
            page: None,
        }
    }
}

/// A saved form.
#[derive(Clone, Debug, PartialEq)]
pub struct FormDesign {
    pub caption: String,
    /// The client area (the form's InsideWidth and InsideHeight), points.
    pub inside_width: f32,
    pub inside_height: f32,
    /// Where Show puts the form: 0 Manual, 1 CenterOwner, 2 CenterScreen, 3 Windows Default.
    pub start_up_position: i16,
    pub back_color: u32,
    pub fore_color: u32,
    pub picture: Option<Vec<u8>>,
    pub picture_fit: PictureFit,
    pub font: FontDesign,
    /// Controls in site order; a Frame's children follow the frame.
    pub controls: Vec<ControlDesign>,
    /// The same form as CalcForms read it from the file, with every property that CalcForms has,
    /// or why it could not. Nothing for a form that no file holds.
    pub saved: Option<Result<std::sync::Arc<calcforms_calcvba_adapter::office::SavedForm>, String>>,
}

impl Default for FormDesign {
    fn default() -> Self {
        // Excel 20625 reports Width 240 and InsideWidth 228 for a new form (smc7 answers).
        Self {
            caption: String::new(),
            inside_width: 228.0,
            inside_height: 0.0,
            // Excel 20625 reports 1 for a new form (frm1 defaults-loaded).
            start_up_position: 1,
            back_color: 0x8000_000F,
            fore_color: 0x8000_0012,
            picture: None,
            picture_fit: PictureFit::default(),
            font: FontDesign::default(),
            controls: Vec::new(),
            saved: None,
        }
    }
}

/// HIMETRIC (hundredths of a millimetre, MS-OFORMS 2.4.1) to points.
pub fn himetric_to_points(value: i32) -> f32 {
    (value as f64 * 72.0 / 2540.0) as f32
}

/// An OLE_COLOR as CSS: system colours resolve to the Windows defaults DNA Calc paints with.
pub fn css_color(color: u32) -> String {
    let rgb = if color & 0x8000_0000 != 0 {
        system_color(color & 0xFF)
    } else {
        color & 0x00FF_FFFF
    };
    // OLE_COLOR keeps red in the low byte.
    let (r, g, b) = (rgb & 0xFF, (rgb >> 8) & 0xFF, (rgb >> 16) & 0xFF);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The classic Windows system palette in BGR order, by `GetSysColor` index.
fn system_color(index: u32) -> u32 {
    match index {
        0x05 => 0xFFFFFF,                 // COLOR_WINDOW
        0x08 | 0x12 | 0x07 => 0x000000,   // COLOR_WINDOWTEXT, COLOR_BTNTEXT, COLOR_MENUTEXT
        0x0F | 0x04 | 0x16 => 0xF0F0F0,   // COLOR_BTNFACE, COLOR_MENU, COLOR_3DLIGHT
        0x10 => 0xA0A0A0,                 // COLOR_BTNSHADOW
        0x11 => 0x6D6D6D,                 // COLOR_GRAYTEXT
        0x0D => 0xD77800,                 // COLOR_HIGHLIGHT
        0x0E => 0xFFFFFF,                 // COLOR_HIGHLIGHTTEXT
        0x06 => 0x646464,                 // COLOR_WINDOWFRAME
        0x14 => 0xFFFFFF,                 // COLOR_BTNHIGHLIGHT
        0x15 => 0x696969,                 // COLOR_3DDKSHADOW
        0x18 => 0xE1FFFF,                 // COLOR_INFOBK
        0x17 => 0x000000,                 // COLOR_INFOTEXT
        0x01 | 0x02 => 0xD1B499,          // COLOR_BACKGROUND, COLOR_ACTIVECAPTION
        0x09 => 0x000000,                 // COLOR_CAPTIONTEXT
        0x0C => 0xABABAB,                 // COLOR_APPWORKSPACE
        _ => 0xF0F0F0,
    }
}
