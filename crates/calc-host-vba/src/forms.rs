//! The control names of a UserForm, read from the form's designer storage (`f` stream, MS-OFORMS
//! 2.2.10 `FormControl`, `FormSiteData`, `OleSiteConcreteControl`). The names are what the form's
//! code and every module that shows the form refer to (`TextBox1.Text`, `UserForm1.ListBox1`).
//! Site IDs and promotion flags connect nested designer storages to the form's members.
//! The reader supplies the binder with control names (dc-1jia7).
//!
//! Layout facts: CalcForms `ms_oforms_persistence_facts.v1.json` (MS-OFORMS revision 9.1): field
//! order, the `FormPropMask`, `FormFlags`, `SitePropMask` and `FormObjectDepthTypeCount` bit
//! layouts, `CountOfBytesWithCompressionFlag`.

use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

/// A form whose designer storage cannot be read says why; the caller declares no controls.
#[derive(Debug, PartialEq, Eq)]
pub struct FormReadError(pub String);

fn bad<T>(what: &str) -> Result<T, FormReadError> {
    Err(FormReadError(format!("form designer stream: {what}")))
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], FormReadError> {
        match self.at.checked_add(n).filter(|end| *end <= self.bytes.len()) {
            Some(end) => {
                let out = &self.bytes[self.at..end];
                self.at = end;
                Ok(out)
            }
            None => bad("ends inside a record"),
        }
    }
    fn u8(&mut self) -> Result<u8, FormReadError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, FormReadError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, FormReadError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn align(&mut self, to: usize, origin: usize) -> Result<(), FormReadError> {
        let rem = (self.at - origin) % to;
        if rem != 0 {
            self.take(to - rem)?;
        }
        Ok(())
    }
}

/// `FormPropMask` bits that say a stream follows the form's data blocks.
const FORM_MASK_MOUSE_ICON: u32 = 1 << 15;
const FORM_MASK_FONT: u32 = 1 << 20;
const FORM_MASK_PICTURE: u32 = 1 << 21;
/// `FormFlags` (the form's `BooleanProperties`): no class table is stored.
const FORM_FLAG_DONTSAVECLASSTABLE: u32 = 1 << 15;

/// `{AFC20920-DA4E-11CE-B943-00AA006887B4}`, the FormFont type `TextProps`, in file byte order.
const TEXT_PROPS_GUID: [u8; 16] =
    [0x20, 0x09, 0xC2, 0xAF, 0x4E, 0xDA, 0xCE, 0x11, 0xB9, 0x43, 0x00, 0xAA, 0x00, 0x68, 0x87, 0xB4];

const SITE_FLAG_STREAMED: u32 = 1 << 4;
const SITE_FLAG_PROMOTE_CONTROLS: u32 = 1 << 18;
/// The file format default of a site's `BitFlags`: fTabStop, fVisible, fStreamed, fAutoSize
/// (MS-OFORMS 2.5.4).
const SITE_FLAGS_DEFAULT: u32 = 0x33;

/// How one property of a DataBlock or ExtraDataBlock is stored (MS-OFORMS 2.1.1.2).
#[derive(Clone, Copy)]
enum Field {
    U8,
    U16,
    U32,
    /// A `CountOfBytesWithCompressionFlag` in the DataBlock; its `fmString` follows in the
    /// ExtraDataBlock in the order the extra fields list it.
    Str,
    /// An `fmSize` or `fmPosition`: two 4-byte integers in the ExtraDataBlock.
    Pair,
    /// The byte size of an array of `ArrayString` in the DataBlock; the array follows in the
    /// ExtraDataBlock (MS-OFORMS 2.4.14.1).
    Array,
}

/// The properties one block stored, by PropMask bit.
#[derive(Default)]
struct Block {
    numbers: std::collections::BTreeMap<u32, u32>,
    strings: std::collections::BTreeMap<u32, String>,
    pairs: std::collections::BTreeMap<u32, (i32, i32)>,
    arrays: std::collections::BTreeMap<u32, Vec<String>>,
}

impl Block {
    fn number(&self, bit: u32) -> Option<u32> {
        self.numbers.get(&bit).copied()
    }
    fn string(&self, bit: u32) -> String {
        self.strings.get(&bit).cloned().unwrap_or_default()
    }
}

/// Reads a DataBlock (`data`, aligned from `origin`) and an ExtraDataBlock (`extra`) for `mask`.
fn read_block(
    r: &mut Reader<'_>,
    origin: usize,
    mask: u64,
    data: &[(u32, Field)],
    extra: &[(u32, Field)],
    code_page: u16,
) -> Result<Block, FormReadError> {
    let present = |bit: u32| mask & (1u64 << bit) != 0;
    let mut block = Block::default();
    let mut lengths = std::collections::BTreeMap::new();
    for &(bit, field) in data {
        if !present(bit) {
            continue;
        }
        let value = match field {
            Field::U8 => u32::from(r.u8()?),
            Field::U16 => {
                r.align(2, origin)?;
                u32::from(r.u16()?)
            }
            Field::U32 | Field::Str | Field::Array => {
                r.align(4, origin)?;
                r.u32()?
            }
            Field::Pair => return bad("a size in a data block"),
        };
        if matches!(field, Field::Str | Field::Array) {
            lengths.insert(bit, value);
        } else {
            block.numbers.insert(bit, value);
        }
    }
    r.align(4, origin)?;
    for &(bit, field) in extra {
        if !present(bit) {
            continue;
        }
        match field {
            Field::Str => {
                let data = lengths.get(&bit).copied().unwrap_or(0);
                let length = (data & 0x7FFF_FFFF) as usize;
                let text = decode(r.take(length)?, data & 0x8000_0000 != 0, code_page);
                // An fmString is padded to 4 bytes; a record that ends with the string may stop
                // short of its padding.
                let pad = (4 - (r.at - origin) % 4) % 4;
                r.take(pad.min(r.bytes.len() - r.at))?;
                block.strings.insert(bit, text);
            }
            Field::Pair => {
                let (a, b) = (r.u32()? as i32, r.u32()? as i32);
                block.pairs.insert(bit, (a, b));
            }
            Field::Array => {
                let size = lengths.get(&bit).copied().unwrap_or(0) as usize;
                let mut items = Reader { bytes: r.take(size)?, at: 0 };
                let mut strings = Vec::new();
                while items.at + 4 <= items.bytes.len() {
                    let count = items.u32()?;
                    let compressed = count & 0x8000_0000 != 0;
                    let chars = (count & 0x7FFF_FFFF) as usize;
                    let text = decode(items.take(if compressed { chars } else { chars * 2 })?, compressed, code_page);
                    let pad = (4 - items.at % 4) % 4;
                    items.take(pad.min(items.bytes.len() - items.at))?;
                    strings.push(text);
                }
                block.arrays.insert(bit, strings);
            }
            _ => return bad("a number in an extra data block"),
        }
    }
    Ok(block)
}

/// A form's or a Frame's own properties, from its `FormControl` (MS-OFORMS 2.2.10).
struct FormProps {
    caption: String,
    displayed: Option<(i32, i32)>,
    back_color: Option<u32>,
    fore_color: Option<u32>,
    font: Option<calc_vba::forms::FontDesign>,
    picture: Option<Vec<u8>>,
    picture_fit: calc_vba::forms::PictureFit,
    border_style: Option<u8>,
    special_effect: Option<u8>,
}

struct ControlSite {
    name: String,
    id: Option<u32>,
    flags: u32,
    tab_index: i16,
    class: u16,
    object_size: u32,
    position: (i32, i32),
    tag: String,
    tip: String,
    control_source: String,
    row_source: String,
    depth: u8,
    promoted_children: Option<u32>,
}

/// Reads a `FormControl` stream: its own properties and its embedded controls in site order.
fn form_control(f: &[u8], code_page: u16) -> Result<(FormProps, Vec<ControlSite>), FormReadError> {
    let mut r = Reader { bytes: f, at: 0 };
    let (minor, major) = (r.u8()?, r.u8()?);
    if (minor, major) != (0, 4) {
        return bad("is not a FormControl (version 4.0)");
    }
    let cb_form = r.u16()? as usize;
    let mut form = Reader { bytes: r.take(cb_form)?, at: 0 };
    if form.bytes.len() < 4 {
        return bad("has no property mask");
    }
    let mask = form.u32()?;
    use Field::*;
    let block = read_block(
        &mut form,
        0,
        u64::from(mask),
        &[
            (1, U32), (2, U32), (3, U32), (6, U32), (7, U8), (8, U8), (9, U8), (13, U32),
            (15, U16), (16, U8), (17, U8), (18, U32), (19, Str), (20, U16), (21, U16), (22, U32),
            (23, U8), (25, U8), (26, U32), (27, U32),
        ],
        &[(10, Pair), (11, Pair), (12, Pair), (19, Str)],
        code_page,
    )?;
    let flags = block.number(6).unwrap_or(0);
    // StreamData: MouseIcon, Font and Picture, each present when its mask bit is set.
    if mask & FORM_MASK_MOUSE_ICON != 0 {
        picture(&mut r)?;
    }
    let mut font = None;
    if mask & FORM_MASK_FONT != 0 {
        let guid = r.take(16)?; // FontGUID: the type of FormFont that follows
        font = Some(if guid == TEXT_PROPS_GUID {
            text_props(&mut r, code_page)?.0
        } else {
            std_font(&mut r)?
        });
    }
    let picture = if mask & FORM_MASK_PICTURE != 0 { Some(picture(&mut r)?.to_vec()) } else { None };
    let props = FormProps {
        caption: block.string(19),
        displayed: block.pairs.get(&10).copied(),
        back_color: block.number(1),
        fore_color: block.number(2),
        font,
        picture,
        picture_fit: picture_fit(&block, u64::from(mask), [25, 23, 24]),
        border_style: block.number(7).map(|style| style as u8),
        special_effect: block.number(17).map(|effect| effect as u8),
    };
    // SiteData.
    if flags & FORM_FLAG_DONTSAVECLASSTABLE == 0 {
        let classes = r.u16()?;
        for _ in 0..classes {
            r.u16()?; // Version
            let cb = r.u16()? as usize;
            r.take(cb)?;
        }
    }
    let sites = r.u32()? as usize;
    let cb_sites = r.u32()? as usize;
    let start = r.at;
    if sites > cb_sites / 8 || cb_sites > f.len() - start {
        return bad("the site count or size exceeds the site data");
    }
    // SiteDepthsAndTypes: Depth, then TypeOrCount (7 bits; bit 7 says it is a count of consecutive
    // controls sharing the type, which follows).
    let mut depths = Vec::with_capacity(sites);
    while depths.len() < sites {
        let depth = r.u8()?;
        let type_or_count = r.u8()?;
        let count = if type_or_count & 0x80 != 0 {
            r.u8()?;
            (type_or_count & 0x7F) as usize
        } else {
            1
        };
        depths.extend(std::iter::repeat_n(depth, count));
    }
    if depths.len() != sites {
        return bad("site depths do not add up to the site count");
    }
    r.align(4, start)?;
    let mut controls = Vec::with_capacity(sites);
    for depth in depths {
        let mut site = control_site(&mut r, code_page)?;
        site.depth = depth;
        controls.push(site);
    }
    if r.at - start != cb_sites {
        return bad("sites do not fill the byte count the site data states");
    }
    Ok((props, controls))
}

/// Reads the embedded controls from the form's `f` stream in site order.
fn control_sites(f: &[u8], code_page: u16) -> Result<Vec<ControlSite>, FormReadError> {
    Ok(form_control(f, code_page)?.1)
}

/// The picture file in a `GuidAndPicture` (MS-OFORMS 2.4.8).
fn picture<'a>(r: &mut Reader<'a>) -> Result<&'a [u8], FormReadError> {
    r.take(16)?; // CLSID_StdPicture
    if r.u32()? != 0x0000_746C {
        return bad("has a picture without its preamble");
    }
    let size = r.u32()? as usize;
    r.take(size)
}

/// PictureSizeMode, PictureAlignment and PictureTiling, at these bits of a property mask.
fn picture_fit(block: &Block, mask: u64, [mode, alignment, tiling]: [u32; 3]) -> calc_vba::forms::PictureFit {
    let small = |bit| block.number(bit).map(|value| value as u8);
    calc_vba::forms::PictureFit { size_mode: small(mode), alignment: small(alignment), tiled: mask & (1 << tiling) != 0 }
}

/// A `StdFont` (MS-OFORMS 2.4.12).
fn std_font(r: &mut Reader<'_>) -> Result<calc_vba::forms::FontDesign, FormReadError> {
    r.u8()?; // Version
    r.u16()?; // sCharset
    let flags = r.u8()?;
    let weight = r.u16()?;
    let height = r.u32()?;
    let face = r.u8()? as usize;
    let name = r.take(face)?.iter().map(|b| char::from(*b)).collect();
    Ok(calc_vba::forms::FontDesign {
        name,
        size: height as f32 / 10_000.0,
        bold: weight >= 600,
        italic: flags & 2 != 0,
        underline: flags & 4 != 0,
        strikeout: flags & 8 != 0,
    })
}

/// A `TextProps` (MS-OFORMS 2.3.1): the font and the paragraph alignment.
fn text_props(r: &mut Reader<'_>, code_page: u16) -> Result<(calc_vba::forms::FontDesign, u8), FormReadError> {
    let (_minor, _major) = (r.u8()?, r.u8()?);
    let cb = r.u16()? as usize;
    let mut t = Reader { bytes: r.take(cb)?, at: 0 };
    let mask = t.u32()?;
    use Field::*;
    let block = read_block(
        &mut t,
        0,
        u64::from(mask),
        &[(0, Str), (1, U32), (2, U32), (4, U8), (5, U8), (6, U8), (7, U16)],
        &[(0, Str)],
        code_page,
    )?;
    let mut font = calc_vba::forms::FontDesign::default();
    if mask & 1 != 0 {
        font.name = block.string(0);
    }
    let effects = block.number(1).unwrap_or(0);
    font.bold = effects & 1 != 0 || block.number(7).is_some_and(|weight| weight >= 600);
    font.italic = effects & 2 != 0;
    font.underline = effects & 4 != 0;
    font.strikeout = effects & 8 != 0;
    // FontHeight is in twips (MS-OFORMS 2.5.27).
    font.size = block.number(2).unwrap_or(160) as f32 / 20.0;
    // PARAFORMAT_Alignment (1 left, 2 right, 3 centre) to fmTextAlign (1 left, 2 centre, 3 right).
    let align = match block.number(6).unwrap_or(1) {
        2 => 3,
        3 => 2,
        _ => 1,
    };
    Ok((font, align))
}

/// One `OleSiteConcreteControl` (MS-OFORMS 2.2.10.12).
fn control_site(r: &mut Reader<'_>, code_page: u16) -> Result<ControlSite, FormReadError> {
    r.u16()?; // Version
    let cb = r.u16()? as usize;
    let mut s = Reader { bytes: r.take(cb)?, at: 0 };
    let mask = s.u32()?;
    use Field::*;
    let block = read_block(
        &mut s,
        0,
        u64::from(mask),
        &[
            (0, Str), (1, Str), (2, U32), (3, U32), (4, U32), (5, U32), (6, U16), (7, U16),
            (9, U16), (11, Str), (12, Str), (13, Str), (14, Str),
        ],
        &[(0, Str), (1, Str), (8, Pair), (11, Str), (12, Str), (13, Str), (14, Str)],
        code_page,
    )?;
    let id = block.number(2);
    let flags = block.number(4).unwrap_or(SITE_FLAGS_DEFAULT);
    // MS-OFORMS 2.5.4.1 promotes members of Frame, MultiPage and Page to their parent.
    let promoted_children = id.filter(|_| {
        flags & (SITE_FLAG_PROMOTE_CONTROLS | SITE_FLAG_STREAMED) == SITE_FLAG_PROMOTE_CONTROLS
    });
    Ok(ControlSite {
        name: block.string(0),
        id,
        flags,
        tab_index: block.number(6).map_or(0, |index| index as u16 as i16),
        class: block.number(7).map_or(0x7FFF, |class| class as u16),
        object_size: block.number(5).unwrap_or(0),
        position: block.pairs.get(&8).copied().unwrap_or((0, 0)),
        tag: block.string(1),
        tip: block.string(11),
        control_source: block.string(13),
        row_source: block.string(14),
        depth: 0,
        promoted_children,
    })
}

/// Reads one streamed control's own properties (MS-OFORMS 2.2.1, 2.2.4, 2.2.5) into `control`.
fn embedded_control(
    bytes: &[u8],
    control: &mut calc_vba::forms::ControlDesign,
    code_page: u16,
) -> Result<(), FormReadError> {
    use calc_vba::forms::ControlKind as K;
    use Field::*;
    let mut r = Reader { bytes, at: 0 };
    let (_minor, _major) = (r.u8()?, r.u8()?);
    let cb = r.u16()? as usize;
    let mut c = Reader { bytes: r.take(cb)?, at: 0 };
    let morph = matches!(
        control.kind,
        K::TextBox | K::ListBox | K::ComboBox | K::CheckBox | K::OptionButton | K::ToggleButton
    );
    let mask = if morph {
        let low = c.u32()?;
        u64::from(low) | (u64::from(c.u32()?) << 32)
    } else {
        u64::from(c.u32()?)
    };
    let origin = 0;
    let (block, size, various, fore, back, caption, accelerator, pictures);
    match control.kind {
        K::CommandButton => {
            block = read_block(
                &mut c, origin, mask,
                &[(0, U32), (1, U32), (2, U32), (3, Str), (4, U32), (6, U8), (7, U16), (8, U16), (10, U16)],
                &[(3, Str), (5, Pair)],
                code_page,
            )?;
            (size, various, fore, back, caption, accelerator) = (5, 2, 0, 1, 3, 8);
            // The picture, then the mouse pointer's.
            pictures = [(7, true), (10, false)];
            control.picture_position = block.number(4);
            control.take_focus_on_click = mask & (1 << 9) == 0;
        }
        K::Label => {
            block = read_block(
                &mut c, origin, mask,
                &[
                    (0, U32), (1, U32), (2, U32), (3, Str), (4, U32), (6, U8), (7, U32), (8, U16),
                    (9, U16), (10, U16), (11, U16), (12, U16),
                ],
                &[(3, Str), (5, Pair)],
                code_page,
            )?;
            (size, various, fore, back, caption, accelerator) = (5, 2, 0, 1, 3, 11);
            pictures = [(10, true), (12, false)];
            control.picture_position = block.number(4);
            if let Some(style) = block.number(8) {
                control.border_style = style as u8;
            }
            if let Some(effect) = block.number(9) {
                control.special_effect = effect as u8;
            }
        }
        _ if morph => {
            block = read_block(
                &mut c, origin, mask,
                &[
                    (0, U32), (1, U32), (2, U32), (3, U32), (4, U8), (5, U8), (6, U8), (7, U8),
                    (9, U16), (10, U32), (11, U16), (12, U16), (13, U16), (14, U16), (15, U16),
                    (16, U8), (17, U8), (18, U8), (20, U8), (21, U8), (22, Str), (23, Str),
                    (24, U32), (25, U32), (26, U32), (27, U16), (28, U16), (29, U16), (32, Str),
                ],
                &[(8, Pair), (22, Str), (23, Str), (32, Str)],
                code_page,
            )?;
            (size, various, fore, back, caption, accelerator) = (8, 0, 2, 1, 23, 29);
            pictures = [(27, false), (28, true)];
            control.picture_position = block.number(24);
            control.list_width = block.number(10).map_or(0.0, |width| calc_vba::forms::himetric_to_points(width as i32));
            control.value = block.string(22);
            control.group_name = block.string(32);
            if let Some(kind) = block.number(6).and_then(|style| K::from_display_style(style as u8)) {
                control.kind = kind;
                control.drop_list = block.number(6) == Some(7);
            }
            if let Some(length) = block.number(3) {
                control.max_length = length;
            }
            if let Some(style) = block.number(4) {
                control.border_style = style as u8;
            }
            if let Some(effect) = block.number(26) {
                control.special_effect = effect as u8;
            }
            control.password_char = block
                .number(9)
                .and_then(|c| char::from_u32(c).filter(|c| *c != '\0'));
            if let Some(column) = block.number(11) {
                control.bound_column = column as u16;
            }
            if let Some(column) = block.number(12) {
                control.text_column = column as u16 as i16;
            }
            if let Some(count) = block.number(13) {
                control.column_count = count as u16 as i16;
            }
            if let Some(rows) = block.number(14) {
                control.list_rows = rows as u16;
            }
            if let Some(select) = block.number(21) {
                control.multi_select = select as u8;
            }
        }
        K::SpinButton => {
            block = read_block(
                &mut c, origin, mask,
                &[
                    (0, U32), (1, U32), (2, U32), (5, U32), (6, U32), (7, U32), (8, U32), (9, U32),
                    (10, U32), (11, U32), (12, U32), (13, U16), (14, U8),
                ],
                &[(3, Pair)],
                code_page,
            )?;
            // SpinButtonControl (MS-OFORMS 2.2.8): Min 0, Max 100 and Position 0 by default.
            control.min = block.number(5).map_or(0, |n| n as i32);
            control.max = block.number(6).map_or(100, |n| n as i32);
            control.value = block.number(7).map_or(0, |n| n as i32).to_string();
            control.small_change = block.number(10).map_or(1, |n| n as i32);
            control.orientation = block.number(11).map_or(-1, |n| n as i32);
            (size, various, fore, back, caption, accelerator) = (3, 2, 0, 1, u32::MAX, u32::MAX);
            pictures = [(13, false), (0, false)];
        }
        K::ScrollBar => {
            block = read_block(
                &mut c, origin, mask,
                &[
                    (0, U32), (1, U32), (2, U32), (4, U8), (5, U32), (6, U32), (7, U32), (9, U32),
                    (10, U32), (11, U32), (12, U32), (13, U32), (14, U16), (15, U32), (16, U16),
                ],
                &[(3, Pair)],
                code_page,
            )?;
            // ScrollBarControl (MS-OFORMS 2.2.7): Min 0, Max 32767, Position 0 by default.
            control.min = block.number(5).map_or(0, |n| n as i32);
            control.max = block.number(6).map_or(32767, |n| n as i32);
            control.value = block.number(7).map_or(0, |n| n as i32).to_string();
            control.small_change = block.number(11).map_or(1, |n| n as i32);
            control.large_change = block.number(12).map_or(1, |n| n as i32);
            control.orientation = block.number(13).map_or(-1, |n| n as i32);
            (size, various, fore, back, caption, accelerator) = (3, 2, 0, 1, u32::MAX, u32::MAX);
            pictures = [(16, false), (0, false)];
        }
        K::TabStrip => {
            block = tab_strip_block(&mut c, mask, code_page)?;
            tab_strip_pages(&block, control);
            (size, various, fore, back, caption, accelerator) = (4, 18, 2, 1, u32::MAX, u32::MAX);
            pictures = [(24, false), (0, false)];
        }
        K::Image => {
            // ImageControl (MS-OFORMS 2.2.3).
            block = read_block(
                &mut c, origin, mask,
                &[(3, U32), (4, U32), (5, U8), (6, U8), (7, U8), (8, U8), (10, U16), (11, U8), (13, U32), (14, U16)],
                &[(9, Pair)],
                code_page,
            )?;
            (size, various, fore, back, caption, accelerator) = (9, 13, u32::MAX, 4, u32::MAX, u32::MAX);
            pictures = [(10, true), (14, false)];
            control.picture_fit = picture_fit(&block, mask, [7, 11, 12]);
            if let Some(style) = block.number(5) {
                control.border_style = style as u8;
            }
            if let Some(effect) = block.number(8) {
                control.special_effect = effect as u8;
            }
        }
        // A Frame and a MultiPage have a storage of their own.
        _ => return Ok(()),
    }
    if let Some((width, height)) = block.pairs.get(&size) {
        control.width = calc_vba::forms::himetric_to_points(*width);
        control.height = calc_vba::forms::himetric_to_points(*height);
    }
    if let Some(color) = block.number(fore) {
        control.fore_color = color;
    }
    if let Some(color) = block.number(back) {
        control.back_color = color;
    }
    control.caption = block.string(caption);
    control.accelerator = block
        .number(accelerator)
        .and_then(char::from_u32)
        .filter(|c| *c != '\0');
    if let Some(bits) = block.number(various) {
        // VariousPropertiesBitfield (MS-OFORMS 2.5.96.1).
        control.various = Some(bits);
        control.enabled = bits & (1 << 1) != 0;
        control.locked = bits & (1 << 2) != 0;
        control.back_style_opaque = bits & (1 << 3) != 0;
        control.column_heads = bits & (1 << 10) != 0;
        control.word_wrap = bits & (1 << 23) != 0;
        control.auto_size = bits & (1 << 28) != 0;
        control.multi_line = bits & (1 << 31) != 0;
    }
    // StreamData pictures, then TextProps.
    for (_, shown) in pictures.into_iter().filter(|(bit, _)| *bit != 0 && mask & (1 << bit) != 0) {
        let file = picture(&mut r)?;
        if shown {
            control.picture = Some(file.to_vec());
        }
    }
    if r.at < bytes.len() {
        let (font, align) = text_props(&mut r, code_page)?;
        control.font = font;
        control.text_align = align;
    }
    if matches!(control.kind, K::ListBox | K::ComboBox) {
        // A `MorphDataColumnInfo` for each column up to the last one with a width of its own.
        for _ in 0..block.number(15).unwrap_or(0) {
            r.take(2)?; // Version
            let cb = r.u16()? as usize;
            let mut column = Reader { bytes: r.take(cb)?, at: 0 };
            let width = if column.u32()? & 1 != 0 { Some(column.u32()? as i32) } else { None };
            control
                .column_widths
                .push(width.filter(|width| *width >= 0).map(|width| f64::from(calc_vba::forms::himetric_to_points(width))));
        }
    }
    Ok(())
}

/// A TabStripControl's DataBlock and ExtraDataBlock (MS-OFORMS 2.2.9), the TabStrip control's own
/// and the one a MultiPage keeps for its page tabs in its `o` stream.
fn tab_strip_block(c: &mut Reader<'_>, mask: u64, code_page: u16) -> Result<Block, FormReadError> {
    use Field::*;
    read_block(
        c, 0, mask,
        &[
            (0, U32), (1, U32), (2, U32), (5, Array), (6, U8), (8, U32), (9, U32), (11, U32), (12, U32),
            (15, Array), (17, Array), (18, U32), (20, U32), (21, Array), (22, U32), (23, Array), (24, U16),
        ],
        &[(4, Pair), (5, Array), (15, Array), (17, Array), (21, Array), (23, Array)],
        code_page,
    )
}

/// The tabs a TabStripControl block names: captions (Items), tips, names and accelerators, and the
/// selected one (ListIndex, 0 by default).
fn tab_strip_pages(block: &Block, control: &mut calc_vba::forms::ControlDesign) {
    let list = |bit: u32| block.arrays.get(&bit).cloned().unwrap_or_default();
    let (items, tips, names, accelerators) = (list(5), list(15), list(17), list(23));
    let count = items.len().max(names.len());
    control.pages.resize(count, calc_vba::forms::PageDesign::default());
    for (at, page) in control.pages.iter_mut().enumerate() {
        page.caption = items.get(at).cloned().unwrap_or_default();
        page.tip = tips.get(at).cloned().unwrap_or_default();
        if page.name.is_empty() {
            page.name = names.get(at).cloned().unwrap_or_default();
        }
        page.accelerator = accelerators.get(at).and_then(|text| text.chars().next());
    }
    control.value = block.number(0).map_or(0, |n| n as i32).to_string();
}

/// The page IDs of a MultiPage, in page order, from its `x` stream: PageProperties for each page
/// and one more, then MultiPageProperties (MS-OFORMS 2.1.2.3, 2.2.6).
/// A MultiPage's tab captions from the TabStripControl in its `o` stream.
fn multi_page_tabs(o: &[u8], control: &mut calc_vba::forms::ControlDesign, code_page: u16) -> Result<(), FormReadError> {
    let mut r = Reader { bytes: o, at: 0 };
    let (_minor, _major) = (r.u8()?, r.u8()?);
    let cb = r.u16()? as usize;
    let mut c = Reader { bytes: r.take(cb)?, at: 0 };
    let mask = u64::from(c.u32()?);
    let block = tab_strip_block(&mut c, mask, code_page)?;
    tab_strip_pages(&block, control);
    Ok(())
}

fn page_ids(x: &[u8]) -> Result<Vec<u32>, FormReadError> {
    let mut r = Reader { bytes: x, at: 0 };
    let mut index = 0usize;
    loop {
        let (_minor, _major) = (r.u8()?, r.u8()?);
        let cb = r.u16()? as usize;
        let mut body = Reader { bytes: r.take(cb)?, at: 0 };
        let mask = body.u32()?;
        // The MultiPageProperties is the record after PageCount + 1 PageProperties.
        if mask & 0b10 != 0 {
            let count = body.u32()? as usize;
            if count + 1 == index {
                return (0..count).map(|_| r.u32()).collect();
            }
        }
        index += 1;
        if r.at >= x.len() {
            return bad("MultiPage page IDs");
        }
    }
}

fn decode(bytes: &[u8], compressed: bool, _code_page: u16) -> String {
    if compressed {
        // One byte a character. Control names are identifiers, so ASCII in practice; any other
        // byte is read as Latin-1 rather than guessed at.
        bytes.iter().map(|b| char::from(*b)).collect()
    } else {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    }
}

/// `source` of a form module with one `Public <name> As Object` line per control, after the
/// module's leading `Option` statements. The controls are members of the form class, which is
/// what `TextBox1.Text` inside the form and `UserForm1.TextBox1` outside it resolve to; their
/// classes are late bound, so a call on one compiles whatever its control type. A name that is
/// not a VBA identifier, or repeats an earlier control's, is left out.
pub fn declare_controls(source: &str, controls: &[String]) -> String {
    let declarations = control_declarations(controls);
    if declarations.is_empty() {
        return source.to_owned();
    }
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let leading = trimmed.is_empty()
            || trimmed.starts_with('\'')
            || trimmed.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("option "));
        if !leading {
            break;
        }
        at += line.len();
    }
    let mut out = String::with_capacity(source.len() + declarations.len());
    out.push_str(&source[..at]);
    if at > 0 && !source[..at].ends_with('\n') {
        out.push_str("\r\n");
    }
    out.push_str(&declarations);
    out.push_str(&source[at..]);
    out
}

/// The members a saved form adds to its class, appended after its code: each control as a
/// property that returns the live control from the form's `Controls`, and the handler that runs
/// the form's control event procedures (`NameBox_Change`) when DNA Calc raises
/// [`calc_vba::forms::CONTROL_EVENT`]. Excel's form class declares the controls `WithEvents`
/// (smc7 answers); CalcVBA's owning route cannot yet bind a WithEvents member typed by an MSForms
/// class, so the handlers are called by name (for-calcvba.md). `others` are designer members the
/// design does not type: late bound, unset.
pub fn declare_form(source: &str, design: &calc_vba::forms::FormDesign, others: &[String]) -> String {
    let source = event_parameter_types(source, design, &WIDENED);
    let (unloads, source) = unload_statements(&source, UNLOAD_STATEMENT, UNLOAD_CALL);
    let (declarations, mut members) = form_members(&source, design, others);
    if unloads > 0 {
        if members.is_empty() {
            members.push_str(GENERATED);
        }
        members.push_str(&format!(
            "Private Sub {UNLOAD_CALL}()\r\n    Dim dnaCalcForm As MSForms.UserForm\r\n    Set dnaCalcForm = Me\r\n    dnaCalcForm.{}\r\nEnd Sub\r\n",
            calc_vba::forms::UNLOAD_MEMBER
        ));
    }
    let mut out = declare_lines(&source, &declarations);
    out.push_str(&members);
    out
}

/// The parameter types of event procedures CalcVBA's owning route cannot carry yet, and the types
/// they are compiled as (for-calcvba.md item 5): `UserForm_QueryClose(Cancel As Integer, ...)`,
/// `X_MouseDown(ByVal Button As Integer, ..., ByVal X As Single, ...)`. The wider type holds every
/// value Excel passes; it is spelt in capitals so [`undeclare_form`] gives the VBE its own text.
const WIDENED: [(&str, &str); 2] = [("Integer", "LONG"), ("Single", "DOUBLE")];

/// `source` with each `from` type word in the parameter lists of the event procedures DNA Calc's
/// generated handler calls (`UserForm_QueryClose` and `<Control>_<Event>`) written as its `to`.
/// The form events CalcVBA delivers itself (`UserForm_MouseDown`) keep their declared types. `from` matches in any case
/// unless it is all capitals (the way back), and only after `As`.
fn event_parameter_types(source: &str, design: &calc_vba::forms::FormDesign, types: &[(&str, &str); 2]) -> String {
    let is_event = |name: &str| {
        name.rsplit_once('_').is_some_and(|(owner, event)| {
            is_identifier(event)
                && (owner.eq_ignore_ascii_case("UserForm") && event.eq_ignore_ascii_case("QueryClose")
                    || design.controls.iter().any(|control| control.name.eq_ignore_ascii_case(owner)))
        })
    };
    let matches = |word: &str, from: &str| {
        if from.bytes().all(|b| b.is_ascii_uppercase()) { word == from } else { word.eq_ignore_ascii_case(from) }
    };
    let mut out = String::with_capacity(source.len());
    // Inside an event procedure's parameter list, which may go on over ` _` continued lines.
    let mut inside = false;
    for line in source.split_inclusive('\n') {
        let mut from = 0;
        if !inside {
            let mut words = line.trim_start();
            for prefix in ["Private ", "Public ", "Friend ", "Static "] {
                if words.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix)) {
                    words = words[prefix.len()..].trim_start();
                }
            }
            let header = words.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("sub "))
                && words[4..].find('(').is_some_and(|open| is_event(words[4..4 + open].trim()));
            if header {
                inside = true;
                from = line.find('(').unwrap_or(0);
            }
        }
        if !inside {
            out.push_str(line);
            continue;
        }
        let end = line[from..].find(')').map(|at| from + at);
        let span = &line[from..end.unwrap_or(line.len())];
        out.push_str(&line[..from]);
        let mut previous_as = false;
        let mut at = 0;
        let bytes = span.as_bytes();
        while at < bytes.len() {
            if is_word_byte(bytes[at]) {
                let start = at;
                while at < bytes.len() && is_word_byte(bytes[at]) {
                    at += 1;
                }
                let word = &span[start..at];
                let replaced = previous_as.then(|| types.iter().find(|(from, _)| matches(word, from))).flatten();
                out.push_str(replaced.map_or(word, |(_, to)| to));
                previous_as = word.eq_ignore_ascii_case("as");
            } else {
                let other = span[at..].chars().next().unwrap_or(' ');
                out.push(other);
                at += other.len_utf8();
            }
        }
        out.push_str(&line[from + span.len()..]);
        inside = end.is_none() && line.trim_end().ends_with(" _");
    }
    out
}

/// `Unload Me` in a form's code, and the generated procedure that stands for it: the form unloads
/// itself as Excel's does (QueryClose, Terminate, controls back to their design).
const UNLOAD_STATEMENT: &str = "Unload Me";
const UNLOAD_CALL: &str = "DnaCalcUnloadMe";

/// `source` with each `from` statement outside strings and comments replaced by `to`, and how many.
/// Only whole words match, in any case and with any spaces between them.
fn unload_statements(source: &str, from: &str, to: &str) -> (usize, String) {
    let words: Vec<&str> = from.split(' ').collect();
    let mut count = 0;
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let bytes = line.as_bytes();
        let (mut at, mut copied, mut quoted) = (0, 0, false);
        while at < bytes.len() {
            match bytes[at] {
                b'"' => quoted = !quoted,
                b'\'' if !quoted => break,
                _ if !quoted && (at == 0 || !is_word_byte(bytes[at - 1])) => {
                    if let Some(end) = match_words(line, at, &words) {
                        out.push_str(&line[copied..at]);
                        out.push_str(to);
                        count += 1;
                        copied = end;
                        at = end;
                        continue;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        out.push_str(&line[copied..]);
    }
    (count, out)
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The end of `words` in `line` at `at`, separated by spaces or tabs and ending a word.
fn match_words(line: &str, mut at: usize, words: &[&str]) -> Option<usize> {
    let bytes = line.as_bytes();
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            let start = at;
            while at < bytes.len() && (bytes[at] == b' ' || bytes[at] == b'\t') {
                at += 1;
            }
            if at == start {
                return None;
            }
        }
        let end = at + word.len();
        if !line.get(at..end).is_some_and(|text| text.eq_ignore_ascii_case(word)) {
            return None;
        }
        at = end;
    }
    (at >= bytes.len() || !is_word_byte(bytes[at])).then_some(at)
}

/// `source` with what [`declare_form`] added taken out again: the form's code as the VBE shows it.
pub fn undeclare_form(source: &str, design: &calc_vba::forms::FormDesign, others: &[String]) -> String {
    let authored = source.rfind(GENERATED).map_or(source, |at| &source[..at]);
    let (_, authored) = unload_statements(authored, UNLOAD_CALL, UNLOAD_STATEMENT);
    let authored = event_parameter_types(&authored, design, &WIDENED.map(|(from, to)| (to, from)));
    let (declarations, _) = form_members(&authored, design, others);
    let mut out = authored.to_owned();
    if !declarations.is_empty()
        && let Some(at) = out.find(&declarations)
    {
        out.replace_range(at..at + declarations.len(), "");
    }
    out
}

/// The line that starts the members [`declare_form`] appends.
const GENERATED: &str = "\r\n' DNA Calc: the form's controls (dc-3ir9d)\r\n";

/// A control event procedure of a form's code: the control, the event and its parameters' types.
struct EventProcedure {
    control: String,
    event: String,
    parameters: Vec<Parameter>,
}

/// An event parameter's type as the generated handler holds it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Parameter {
    /// A scalar in a typed local, written back after the call (ByRef).
    Scalar(&'static str),
    /// An MSForms answer object (`ByVal Cancel As MSForms.ReturnBoolean`) the form reads afterwards.
    Answer(&'static str),
}

/// The scalar type a parameter declares (`Cancel As Integer`, `KeyAscii%`), or `None` for an
/// object or a type the generated handler cannot hold in a local.
fn scalar_parameter(text: &str) -> Option<Parameter> {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while let Some(first) = words.first() {
        if ["byval", "byref", "optional"].contains(&first.to_ascii_lowercase().as_str()) {
            words.remove(0);
        } else {
            break;
        }
    }
    const TYPES: [&str; 10] = ["Integer", "Long", "Single", "Double", "Boolean", "String", "Variant", "Byte", "Currency", "Date"];
    const ANSWERS: [&str; 2] = ["ReturnBoolean", "ReturnInteger"];
    match words.as_slice() {
        [name, as_, ty] if is_identifier(name) && as_.eq_ignore_ascii_case("as") && {
            let ty = ty.strip_prefix("MSForms.").unwrap_or(ty);
            ANSWERS.iter().any(|known| known.eq_ignore_ascii_case(ty))
        } =>
        {
            let ty = ty.strip_prefix("MSForms.").unwrap_or(ty);
            ANSWERS.iter().find(|known| known.eq_ignore_ascii_case(ty)).map(|known| Parameter::Answer(known))
        }
        [name] => Some(Parameter::Scalar(match name.chars().last()? {
            '%' => "Integer",
            '&' => "Long",
            '!' => "Single",
            '#' => "Double",
            '$' => "String",
            '@' => "Currency",
            _ if is_identifier(name) => "Variant",
            _ => return None,
        })),
        [name, as_, ty] if is_identifier(name) && as_.eq_ignore_ascii_case("as") => {
            let ty = ty.strip_prefix("VBA.").unwrap_or(ty);
            TYPES.iter().find(|known| known.eq_ignore_ascii_case(ty)).copied().map(Parameter::Scalar)
        }
        _ => None,
    }
}

/// The control event procedures of a form's code that the generated handler can call: those
/// whose parameters are all scalars or MSForms answer objects (`UserForm_QueryClose`,
/// `TextBox1_Exit(ByVal Cancel As MSForms.ReturnBoolean)`).
fn event_procedures(source: &str, controls: &[&str]) -> Vec<EventProcedure> {
    let mut found = Vec::new();
    let joined = source.replace(" _\r\n", " ").replace(" _\n", " ");
    for line in joined.lines() {
        let mut words = line.trim_start();
        for prefix in ["Private ", "Public ", "Friend "] {
            if words
                .get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
            {
                words = words[prefix.len()..].trim_start();
            }
        }
        if !words.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("sub ")) {
            continue;
        }
        let rest = words[4..].trim_start();
        let Some(open) = rest.find('(') else { continue };
        let Some(close) = rest[open..].find(')') else { continue };
        let (name, inside) = (rest[..open].trim_end(), rest[open + 1..open + close].trim());
        let Some((control, event)) = name.rsplit_once('_') else { continue };
        let parameters: Option<Vec<Parameter>> = if inside.is_empty() {
            Some(Vec::new())
        } else {
            inside.split(',').map(scalar_parameter).collect()
        };
        let Some(parameters) = parameters else { continue };
        let control = if control.eq_ignore_ascii_case("UserForm") && event.eq_ignore_ascii_case("QueryClose") {
            // QueryClose is not one of the form's events CalcVBA delivers (descriptor.rs).
            Some("UserForm")
        } else {
            controls.iter().find(|c| c.eq_ignore_ascii_case(control)).copied()
        };
        if let Some(control) = control
            && is_identifier(event)
        {
            found.push(EventProcedure { control: control.to_owned(), event: event.to_owned(), parameters });
        }
    }
    found
}

fn form_members(source: &str, design: &calc_vba::forms::FormDesign, others: &[String]) -> (String, String) {
    let mut seen = std::collections::BTreeSet::new();
    let mut declarations = String::new();
    let mut members = String::new();
    let mut names = Vec::new();
    for control in &design.controls {
        if !is_identifier(&control.name) || !seen.insert(control.name.to_lowercase()) {
            continue;
        }
        names.push(control.name.as_str());
        members.push_str(&format!(
            "Public Property Get {name}() As Object\r\n    Dim dnaCalcForm As MSForms.UserForm\r\n    Set dnaCalcForm = Me\r\n    Set {name} = dnaCalcForm.Controls.Item(\"{name}\")\r\nEnd Property\r\n",
            name = control.name
        ));
    }
    for name in others {
        if is_identifier(name) && seen.insert(name.to_lowercase()) {
            declarations.push_str(&control_declaration(name));
        }
    }
    let procedures = event_procedures(source, &names);
    if !procedures.is_empty() || !names.is_empty() {
        members.push_str(&format!(
            "Private Sub UserForm_{}()\r\n    Dim dnaCalcForm As MSForms.UserForm\r\n    Set dnaCalcForm = Me\r\n    Select Case dnaCalcForm.{}\r\n",
            calc_vba::forms::CONTROL_EVENT,
            calc_vba::forms::CONTROL_EVENT_NAME,
        ));
        for (at, EventProcedure { control, event, parameters }) in procedures.into_iter().enumerate() {
            members.push_str(&format!("    Case \"{}\"\r\n", format!("{control}_{event}").to_ascii_lowercase()));
            // Each argument goes through a local of its declared type, so ByRef writes come back.
            let local = |index: usize| format!("dnaCalc{at}a{index}");
            for (index, parameter) in parameters.iter().enumerate() {
                let (ty, set) = match parameter {
                    Parameter::Scalar(ty) => (ty.to_string(), ""),
                    Parameter::Answer(ty) => (format!("MSForms.{ty}"), "Set "),
                };
                members.push_str(&format!(
                    "        Dim {local} As {ty}\r\n        {set}{local} = dnaCalcForm.{argument}({index})\r\n",
                    local = local(index),
                    argument = calc_vba::forms::EVENT_ARGUMENT,
                ));
            }
            let call: Vec<String> = (0..parameters.len()).map(local).collect();
            members.push_str(&format!("        {control}_{event} {}\r\n", call.join(", ")));
            for (index, _) in parameters.iter().enumerate().filter(|(_, parameter)| matches!(parameter, Parameter::Scalar(_))) {
                members.push_str(&format!(
                    "        dnaCalcForm.{argument}({index}) = {local}\r\n",
                    local = local(index),
                    argument = calc_vba::forms::EVENT_ARGUMENT,
                ));
            }
        }
        // RowSource and ControlSource read and write their cells through the workbook's own Range.
        members.push_str(&format!(
            "    Case \"{read}\"\r\n        On Error Resume Next\r\n        dnaCalcForm.{argument}(1) = Application.Range(dnaCalcForm.{argument}(0)).Value\r\n        \
             dnaCalcForm.{argument}(2) = (Err.Number = 0)\r\n\
             \x20   Case \"{write}\"\r\n        On Error Resume Next\r\n        Application.Range(dnaCalcForm.{argument}(0)).Value = dnaCalcForm.{argument}(1)\r\n        \
             dnaCalcForm.{argument}(2) = (Err.Number = 0)\r\n",
            read = format!("userform_{}", calc_vba::forms::RANGE_READ).to_ascii_lowercase(),
            write = format!("userform_{}", calc_vba::forms::RANGE_WRITE).to_ascii_lowercase(),
            argument = calc_vba::forms::EVENT_ARGUMENT,
        ));
        members.push_str("    End Select\r\nEnd Sub\r\n");
    }
    if !members.is_empty() {
        members.insert_str(0, GENERATED);
    }
    (declarations, members)
}

/// `source` with `declarations` after its leading `Option` statements and comments.
fn declare_lines(source: &str, declarations: &str) -> String {
    if declarations.is_empty() {
        return source.to_owned();
    }
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        // A module's Attribute lines stay first: VB_PredeclaredId makes the default instance.
        let leading = trimmed.is_empty()
            || trimmed.starts_with('\'')
            || trimmed.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("option "))
            || trimmed.get(..10).is_some_and(|start| start.eq_ignore_ascii_case("attribute "));
        if !leading {
            break;
        }
        at += line.len();
    }
    let mut out = String::with_capacity(source.len() + declarations.len());
    out.push_str(&source[..at]);
    if at > 0 && !source[..at].ends_with('\n') {
        out.push_str("\r\n");
    }
    out.push_str(declarations);
    out.push_str(&source[at..]);
    out
}

/// One `Public <name> As Object` line per control [`declare_controls`] declares.
fn control_declarations(controls: &[String]) -> String {
    let mut seen = std::collections::BTreeSet::new();
    controls
        .iter()
        .filter(|name| is_identifier(name) && seen.insert(name.to_lowercase()))
        .map(|name| control_declaration(name))
        .collect()
}

fn control_declaration(name: &str) -> String {
    format!("Public {name} As Object{}\r\n", calc_vba::forms::DECLARED_LINE)
}

/// `source` with the declarations [`declare_controls`] put into it for `controls` taken out: the
/// form's own code, as the VBE shows it.
pub fn undeclare_controls(source: &str, controls: &[String]) -> String {
    let declarations = control_declarations(controls);
    match source
        .find(&declarations)
        .filter(|_| !declarations.is_empty())
    {
        Some(at) => {
            let mut out = source.to_owned();
            out.replace_range(at..at + declarations.len(), "");
            out
        }
        None => source.to_owned(),
    }
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(char::is_alphabetic)
        && chars.all(|c| c.is_alphanumeric() || c == '_')
        && name.chars().count() <= 255
}

fn designer_sites(
    compound: &mut cfb::CompoundFile<Cursor<&[u8]>>,
    storage: &Path,
    code_page: u16,
) -> Result<Vec<ControlSite>, FormReadError> {
    let path = storage.join("f");
    let mut bytes = Vec::new();
    compound
        .open_stream(&path)
        .and_then(|mut stream| stream.read_to_end(&mut bytes))
        .map_err(|error| FormReadError(format!("{}: {error}", path.display())))?;
    control_sites(&bytes, code_page)
}

fn read_stream(
    compound: &mut cfb::CompoundFile<Cursor<&[u8]>>,
    path: &Path,
) -> Result<Vec<u8>, FormReadError> {
    let mut bytes = Vec::new();
    compound
        .open_stream(path)
        .and_then(|mut stream| stream.read_to_end(&mut bytes))
        .map_err(|error| FormReadError(format!("{}: {error}", path.display())))?;
    Ok(bytes)
}

/// The child storage `i<ID>` of a parent control (MS-OFORMS 2.1.2.2.2), however it is padded.
fn child_storage(
    compound: &cfb::CompoundFile<Cursor<&[u8]>>,
    storage: &Path,
    id: u32,
) -> Option<PathBuf> {
    let mut matches = compound.read_storage(storage).ok()?.filter(|entry| {
        entry.is_storage()
            && entry
                .name()
                .strip_prefix(['i', 'I'])
                .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
                .and_then(|digits| digits.parse::<u32>().ok())
                == Some(id)
    });
    let found = matches.next()?.path().to_path_buf();
    matches.next().is_none().then_some(found)
}

/// Adds the controls of the parent control saved in `storage` to `out`, under `parent`.
fn add_controls(
    compound: &mut cfb::CompoundFile<Cursor<&[u8]>>,
    storage: &Path,
    parent: Option<usize>,
    out: &mut Vec<calc_vba::forms::ControlDesign>,
    code_page: u16,
    depth: usize,
) -> Result<FormProps, FormReadError> {
    use calc_vba::forms::{ControlDesign, ControlKind};
    let (props, sites) = form_control(&read_stream(compound, &storage.join("f"))?, code_page)?;
    // A parent with no streamed controls still has its (empty) `o` stream; a missing one only
    // loses the streamed controls' own properties.
    let objects = read_stream(compound, &storage.join("o")).unwrap_or_default();
    // A MultiPage's storage: its sites are its Pages (class 7), in the order of its `x` stream.
    let pages = parent
        .filter(|&parent| out[parent].kind == calc_vba::forms::ControlKind::MultiPage)
        .and_then(|_| read_stream(compound, &storage.join("x")).ok())
        .and_then(|x| page_ids(&x).ok());
    let mut at = 0usize;
    let mut page_sites = 0usize;
    for site in sites {
        if let (Some(ids), Some(parent)) = (&pages, parent)
            && site.class == 7
        {
            let page = site.id.and_then(|id| ids.iter().position(|page| *page == id)).unwrap_or(page_sites);
            page_sites += 1;
            if out[parent].pages.len() <= page {
                out[parent].pages.resize(page + 1, calc_vba::forms::PageDesign::default());
            }
            out[parent].pages[page].name = site.name.clone();
            if depth < 8
                && let Some(id) = site.id
                && let Some(child) = child_storage(compound, storage, id)
            {
                let first = out.len();
                // A page's controls are the MultiPage's, on that page.
                if add_controls(compound, &child, Some(parent), out, code_page, depth + 1).is_ok() {
                    for control in &mut out[first..] {
                        if control.parent == Some(parent) && control.page.is_none() {
                            control.page = Some(page);
                        }
                    }
                }
            }
            continue;
        }
        // A MultiPage's own tab strip is an unnamed TabStrip site of its storage (MS-OFORMS
        // 2.1.2.3): its tabs are the pages' captions, read with the MultiPage.
        if pages.is_some() && site.class == 18 && site.name.is_empty() {
            if site.flags & SITE_FLAG_STREAMED != 0 {
                at += site.object_size as usize;
            }
            continue;
        }
        // A MorphData site (15) is a TextBox until its DisplayStyle says otherwise.
        let kind = match site.class {
            15 => Some(ControlKind::TextBox),
            class => ControlKind::from_cache_index(class),
        };
        let streamed = site.flags & SITE_FLAG_STREAMED != 0;
        let bytes = if streamed {
            let size = site.object_size as usize;
            let bytes = objects.get(at..at + size);
            at += size;
            bytes
        } else {
            None
        };
        let Some(kind) = kind else {
            // A control outside the cached MSForms set (a class-table entry): named, not shown.
            continue;
        };
        let mut control = ControlDesign::new(&site.name, kind);
        control.parent = parent;
        control.left = calc_vba::forms::himetric_to_points(site.position.0);
        control.top = calc_vba::forms::himetric_to_points(site.position.1);
        control.tab_index = site.tab_index;
        control.tab_stop = site.flags & 1 != 0;
        control.visible = site.flags & (1 << 1) != 0;
        control.default = site.flags & (1 << 2) != 0;
        control.cancel = site.flags & (1 << 3) != 0;
        control.tag = site.tag;
        control.tip = site.tip;
        control.control_source = site.control_source;
        control.row_source = site.row_source;
        if let Some(bytes) = bytes {
            // A control whose own data cannot be read keeps the format defaults.
            let _ = embedded_control(bytes, &mut control, code_page);
        }
        let index = out.len();
        out.push(control);
        if !streamed
            && depth < 8
            && let Some(id) = site.id
            && let Some(child) = child_storage(compound, storage, id)
        {
            // A MultiPage keeps its page tabs in a TabStripControl in its own `o` stream.
            if kind == ControlKind::MultiPage
                && let Ok(o) = read_stream(compound, &child.join("o"))
            {
                // Unreadable tabs leave the pages their site names.
                let _ = multi_page_tabs(&o, &mut out[index], code_page);
            }
            // A Frame's own caption, size and colours are its FormControl's.
            if let Ok(frame) = add_controls(compound, &child, Some(index), out, code_page, depth + 1) {
                let control = &mut out[index];
                control.caption = frame.caption;
                control.picture = frame.picture;
                control.picture_fit = frame.picture_fit;
                control.border_style = frame.border_style.unwrap_or(control.border_style);
                control.special_effect = frame.special_effect.unwrap_or(control.special_effect);
                if let Some((width, height)) = frame.displayed {
                    control.width = calc_vba::forms::himetric_to_points(width);
                    control.height = calc_vba::forms::himetric_to_points(height);
                }
                if let Some(color) = frame.back_color {
                    control.back_color = color;
                }
                if let Some(color) = frame.fore_color {
                    control.fore_color = color;
                }
                if let Some(font) = frame.font {
                    control.font = font;
                }
            }
        }
    }
    Ok(props)
}

/// The value of the property `name` in the text of a form's VBFrame stream (MS-OVBA 2.3.5).
fn frame_property<'a>(frame: &'a str, name: &str) -> Option<&'a str> {
    let (_, value) = frame
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(property, _)| property.trim().eq_ignore_ascii_case(name))?;
    Some(value.trim())
}

/// `StartUpPosition =   1  'CenterOwner`. Excel leaves the line out for 0 (cvmem1 windows/place-0.frm).
fn start_up_position(frame: &str) -> Option<i16> {
    let Some(value) = frame_property(frame, "StartUpPosition") else {
        return Some(0);
    };
    value.split('\'').next()?.trim().parse().ok().filter(|value| (0..=3).contains(value))
}

/// `Caption =   "Say ""yes"""`: the title Excel gives the window. The designer's own stream mostly has none.
fn frame_caption(frame: &str) -> Option<String> {
    let value = frame_property(frame, "Caption")?.strip_prefix('"')?.strip_suffix('"')?;
    Some(value.replace("\"\"", "\""))
}

/// The saved form `module`: its own properties and every control the designer stored.
pub fn design_of(project: &[u8], module: &str, code_page: u16) -> Result<calc_vba::forms::FormDesign, FormReadError> {
    let mut compound = cfb::CompoundFile::open(Cursor::new(project))
        .map_err(|error| FormReadError(format!("project storage: {error}")))?;
    let mut controls = Vec::new();
    let props = add_controls(&mut compound, &PathBuf::from(format!("/{module}")), None, &mut controls, code_page, 0)?;
    let mut design = calc_vba::forms::FormDesign {
        caption: props.caption,
        controls,
        saved: Some(calc_vba::calcforms::read_saved(project, module)),
        ..Default::default()
    };
    if let Some((width, height)) = props.displayed {
        design.inside_width = calc_vba::forms::himetric_to_points(width);
        design.inside_height = calc_vba::forms::himetric_to_points(height);
    }
    if let Ok(frame) = read_stream(&mut compound, &PathBuf::from(format!("/{module}/\u{3}VBFrame"))) {
        let frame = calcvba_ovba::directory::decode(&frame, code_page)
            .map_err(|error| FormReadError(format!("the frame of {module}: {error}")))?;
        if let Some(position) = start_up_position(&frame) {
            design.start_up_position = position;
        }
        if let Some(caption) = frame_caption(&frame) {
            design.caption = caption;
        }
    }
    design.picture = props.picture;
    design.picture_fit = props.picture_fit;
    if let Some(color) = props.back_color {
        design.back_color = color;
    }
    if let Some(color) = props.fore_color {
        design.fore_color = color;
    }
    if let Some(font) = props.font {
        design.font = font;
    }
    Ok(design)
}

/// The designer members of `module`, including controls promoted through linked child storages.
pub fn controls_of(project: &[u8], module: &str, code_page: u16) -> Vec<String> {
    let Ok(mut compound) = cfb::CompoundFile::open(Cursor::new(project)) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut pending = vec![PathBuf::from(format!("/{module}"))];
    while let Some(storage) = pending.pop() {
        let Ok(sites) = designer_sites(&mut compound, &storage, code_page) else {
            continue;
        };
        let ids: Vec<_> = sites.iter().rev().filter_map(|site| site.promoted_children).collect();
        if !ids.is_empty() {
            let children: Vec<_> = compound
                .read_storage(&storage)
                .ok()
                .into_iter()
                .flatten()
                .filter(|entry| entry.is_storage())
                .filter_map(|entry| {
                    // Excel names its stored children i<site ID>, sometimes zero-padded.
                    let digits = entry.name().strip_prefix(['i', 'I'])?;
                    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                        return None;
                    }
                    Some((digits.parse::<u32>().ok()?, entry.path().to_path_buf()))
                })
                .collect();
            for id in ids {
                let mut matches = children.iter().filter(|(candidate, _)| *candidate == id);
                if let Some((_, child)) = matches.next() && matches.next().is_none() {
                    pending.push(child.clone());
                }
            }
        }
        names.extend(sites.into_iter().map(|site| site.name));
    }
    names
}

#[cfg(test)]
#[path = "../tests/support/form_stream.rs"]
mod form_stream;

#[cfg(test)]
mod tests {
    use super::*;
    use super::form_stream::{Font, form_stream as author, form_stream_with_site_data};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xki2a__form_event_scan_preserves_multibyte_vba_source() {
        let source = concat!(
            "Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\r\n",
            "    Rem éééé\r\n",
            "    'abé\r\n",
            "End Sub\r\n",
        );
        let design = calc_vba::forms::FormDesign::default();
        let declared = declare_form(source, &design, &[]);
        let compiled_source = source.replace(" As Integer", " As LONG");
        assert!(declared.starts_with(&compiled_source));
        assert!(declared.contains("Case \"userform_queryclose\""));
        assert_eq!(undeclare_form(&declared, &design, &[]), source);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_xki2a__form_declarations_accept_multibyte_non_option_source() {
        let source = "Rem éééé\r\n";
        let declared = declare_controls(source, &["CommandButton1".into()]);
        assert!(declared.starts_with("Public CommandButton1 As Object"));
        assert!(declared.ends_with(source));
    }

    fn control_names(f: &[u8], code_page: u16) -> Result<Vec<String>, FormReadError> {
        Ok(control_sites(f, code_page)?.into_iter().map(|site| site.name).collect())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn form_members_include_promoted_controls_from_linked_child_storages() {
        use std::io::Write;

        // The Frame promotes its children. The other container does not.
        let root = form_stream_with_site_data(&[
            ("Frame1", true, Some((6, 1 << 18))),
            ("Other1", true, Some((7, 0))),
        ], Font::None);
        let frame = form_stream_with_site_data(&[
            ("NestedCheck", true, None),
            ("NestedFrame", true, Some((8, 1 << 18))),
        ], Font::None);
        let inner = author(&[("NestedText", true)], Font::None);
        let private = author(&[("PrivateChild", true)], Font::None);
        let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        for (path, stream) in [
            ("/TestForm/f", root),
            ("/TestForm/i06/f", frame),
            ("/TestForm/i06/i8/f", inner),
            ("/TestForm/i07/f", private.clone()),
            ("/TestForm/i09/f", private),
        ] {
            compound.create_storage_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            compound.create_stream(path).unwrap().write_all(&stream).unwrap();
        }
        let project = compound.into_inner().into_inner();
        assert_eq!(
            controls_of(&project, "TestForm", 1252),
            ["Frame1", "Other1", "NestedCheck", "NestedFrame", "NestedText"],
        );
    }

    /// A form `f` stream with one site of class `class` at (`left`, `top`) HIMETRIC whose object
    /// takes `size` bytes of the `o` stream, and the form's caption and client size
    /// (MS-OFORMS 2.2.10, 2.2.10.12). Authored, not observed.
    fn designed_form(name: &str, class: u16, left: i32, top: i32, size: u32) -> Vec<u8> {
        let mut form = Vec::new();
        // FormPropMask: fScrollBars (9), fDisplayedSize (10), fCaption (19).
        form.extend(((1u32 << 9) | (1 << 10) | (1 << 19)).to_le_bytes());
        form.extend([2u8, 0, 0, 0]); // a vertical scroll bar
        form.extend((5u32 | 0x8000_0000).to_le_bytes()); // Caption "Order", compressed
        form.extend(9525i32.to_le_bytes()); // DisplayedSize: 270 x 180 pt
        form.extend(6350i32.to_le_bytes());
        form.extend(b"Order\0\0\0");
        let mut out = vec![0, 4];
        out.extend((form.len() as u16).to_le_bytes());
        out.extend(form);
        out.extend(0u16.to_le_bytes()); // no class table
        out.extend(1u32.to_le_bytes());
        let mut site = Vec::new();
        // SitePropMask: fName, fObjectStreamSize, fTabIndex, fClsidCacheIndex, fPosition.
        site.extend((1u32 | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8)).to_le_bytes());
        site.extend((name.len() as u32 | 0x8000_0000).to_le_bytes());
        site.extend(size.to_le_bytes());
        site.extend(3u16.to_le_bytes()); // TabIndex
        site.extend(class.to_le_bytes());
        site.extend(name.as_bytes());
        while site.len() % 4 != 0 {
            site.push(0);
        }
        site.extend(left.to_le_bytes());
        site.extend(top.to_le_bytes());
        let mut sites = vec![0u8, 1, 0, 0];
        sites.extend(0u16.to_le_bytes());
        sites.extend((site.len() as u16).to_le_bytes());
        sites.extend(site);
        out.extend((sites.len() as u32).to_le_bytes());
        out.extend(sites);
        out
    }

    /// A CommandButtonControl with a caption, an accelerator and a size (MS-OFORMS 2.2.1).
    fn command_button(caption: &str) -> Vec<u8> {
        let mut block = Vec::new();
        // fCaption (3), fSize (5), fAccelerator (8).
        block.extend(((1u32 << 3) | (1 << 5) | (1 << 8)).to_le_bytes());
        block.extend((caption.len() as u32 | 0x8000_0000).to_le_bytes());
        block.extend(u16::from(b'O').to_le_bytes());
        block.extend([0, 0]);
        block.extend(caption.as_bytes());
        while block.len() % 4 != 0 {
            block.push(0);
        }
        block.extend(2540i32.to_le_bytes()); // 72 x 24 pt
        block.extend(847i32.to_le_bytes());
        let mut out = vec![0, 2];
        out.extend((block.len() as u16).to_le_bytes());
        out.extend(block);
        out.extend([0, 2, 4, 0, 0, 0, 0, 0]); // TextProps with nothing but defaults
        out
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_saved_form_gives_its_caption_size_and_each_control_with_its_class_place_and_properties() {
        use std::io::Write;
        let button = command_button("OK");
        let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        compound.create_storage_all(Path::new("/OrderForm")).unwrap();
        compound
            .create_stream("/OrderForm/f")
            .unwrap()
            .write_all(&designed_form("OkButton", 17, 1270, 2540, button.len() as u32))
            .unwrap();
        compound.create_stream("/OrderForm/o").unwrap().write_all(&button).unwrap();
        compound
            .create_stream("/OrderForm/\u{3}VBFrame")
            .unwrap()
            .write_all(
                b"VERSION 5.00\r\nBegin {C62A69F0-16DC-11CE-9E98-00AA00574A4F} OrderForm \r\n   \
                  Caption         =   \"The \"\"new\"\" order \x96 1\"\r\n   StartUpPosition =   2  'CenterScreen\r\nEnd\r\n",
            )
            .unwrap();
        let project = compound.into_inner().into_inner();
        let design = design_of(&project, "OrderForm", 1252).unwrap();
        assert_eq!(design.start_up_position, 2);
        assert_eq!(design.caption, "The \"new\" order – 1");
        assert_eq!((design.inside_width, design.inside_height), (270.0, 180.0));
        let [control] = design.controls.as_slice() else { panic!("{design:?}") };
        assert_eq!(control.name, "OkButton");
        assert_eq!(control.kind, calc_vba::forms::ControlKind::CommandButton);
        assert_eq!((control.left, control.top), (36.0, 72.0));
        assert_eq!(control.width, 72.0);
        assert!((control.height - 24.0).abs() < 0.01, "{}", control.height);
        assert_eq!(control.caption, "OK");
        assert_eq!(control.accelerator, Some('O'));
        assert_eq!(control.tab_index, 3);
        assert!(control.visible && control.enabled && control.tab_stop);
        // CalcForms' reader finds the same form in the project's storage.
        let saved = design.saved.as_ref().unwrap().as_ref().unwrap();
        assert!(saved.properties.contains(&("ScrollBars", "2".into())), "{:?}", saved.properties);
        assert_eq!((saved.controls.len(), &*saved.controls[0].caption), (1, "OK"));
        // The form's code gains a property per control, and loses it again for the VBE.
        let code = "Option Explicit\r\nPrivate Sub OkButton_Click()\r\nEnd Sub\r\n\
                    Private Sub UserForm_QueryClose(Cancel As Integer, _\r\n CloseMode As Integer)\r\nEnd Sub\r\n\
                    Private Sub OkButton_KeyPress(ByVal KeyAscii As MSForms.ReturnInteger)\r\nEnd Sub\r\n";
        let declared = declare_form(code, &design, &[]);
        assert!(declared.contains("Public Property Get OkButton() As Object"), "{declared}");
        assert!(declared.contains("Case \"okbutton_click\""), "{declared}");
        // QueryClose's ByRef arguments go through typed locals and come back to the form.
        assert!(
            declared.contains(
                "    Case \"userform_queryclose\"\r\n        Dim dnaCalc1a0 As Long\r\n        \
                 dnaCalc1a0 = dnaCalcForm.DnaCalcEventArgument(0)\r\n"
            ) && declared.contains(
                "        UserForm_QueryClose dnaCalc1a0, dnaCalc1a1\r\n        dnaCalcForm.DnaCalcEventArgument(0) = dnaCalc1a0\r\n"
            ),
            "{declared}"
        );
        // An MSForms answer object goes through an object local; the form reads it afterwards.
        assert!(
            declared.contains(
                "    Case \"okbutton_keypress\"\r\n        Dim dnaCalc2a0 As MSForms.ReturnInteger\r\n        \
                 Set dnaCalc2a0 = dnaCalcForm.DnaCalcEventArgument(0)\r\n        OkButton_KeyPress dnaCalc2a0\r\n    Case"
            ),
            "{declared}"
        );
        assert_eq!(undeclare_form(&declared, &design, &[]), code);
        let code = "Private Sub OkButton_Click()\r\n    If x Then unload  me: MsgBox \"Unload Me\" ' Unload Me\r\nEnd Sub\r\n";
        let declared = declare_form(code, &design, &[]);
        assert!(
            declared.starts_with("Private Sub OkButton_Click()\r\n    If x Then DnaCalcUnloadMe: MsgBox \"Unload Me\" ' Unload Me\r\n"),
            "{declared}"
        );
        assert!(declared.contains("Private Sub DnaCalcUnloadMe()"), "{declared}");
        assert_eq!(undeclare_form(&declared, &design, &[]), code.replace("unload  me", "Unload Me"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn control_names_are_read_in_site_order_whatever_the_font_storage_or_string_encoding() {
        let names = [("TextBox1", true), ("Ünicode", false), ("lstInfo", true)];
        for font in [Font::None, Font::TextProps, Font::StdFont] {
            let got = control_names(&author(&names, font), 1252).unwrap();
            assert_eq!(got, ["TextBox1", "Ünicode", "lstInfo"]);
        }
        assert_eq!(control_names(&author(&[], Font::TextProps), 1252).unwrap(), Vec::<String>::new());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_stream_that_is_not_a_form_or_is_cut_short_is_refused_not_guessed() {
        let good = author(&[("TextBox1", true)], Font::TextProps);
        let mut wrong_version = good.clone();
        wrong_version[1] = 3;
        assert!(control_names(&wrong_version, 1252).is_err());
        for cut in [0, 3, 10, good.len() - 1] {
            assert!(control_names(&good[..cut], 1252).is_err(), "cut at {cut}");
        }
        // Sites that do not fill the byte count the site data states.
        let mut padded = good.clone();
        // The byte count precedes the depths (2 bytes + 2 padding) and the site (2 + 2 + 4 + 4 + name).
        let at = padded.len() - (4 + 12 + "TextBox1".len()) - 4;
        padded[at] = padded[at].wrapping_add(1);
        assert!(control_names(&padded, 1252).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn controls_are_declared_after_the_leading_option_statements_once_each() {
        let names: Vec<String> =
            ["TextBox1", "textbox1", "not valid", "1st", "lstInfo"].map(String::from).to_vec();
        assert_eq!(
            declare_controls("Option Explicit\r\n' note\r\nPrivate Sub A()\r\nEnd Sub\r\n", &names),
            "Option Explicit\r\n' note\r\nPublic TextBox1 As Object ' DNA Calc: a control of the form\r\nPublic lstInfo As Object ' DNA Calc: a control of the form\r\nPrivate Sub A()\r\nEnd Sub\r\n"
        );
        assert_eq!(declare_controls("Sub A()\nEnd Sub", &names[4..]), "Public lstInfo As Object ' DNA Calc: a control of the form\r\nSub A()\nEnd Sub");
        assert_eq!(declare_controls("Option Explicit", &names[4..]), "Option Explicit\r\nPublic lstInfo As Object ' DNA Calc: a control of the form\r\n");
        assert_eq!(declare_controls("Sub A()\nEnd Sub", &[]), "Sub A()\nEnd Sub");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_declared_controls_are_taken_out_of_an_edited_form_again() {
        let names: Vec<String> = ["TextBox1", "lstInfo"].map(String::from).to_vec();
        for source in [
            "Option Explicit\r\n' note\r\nPrivate Sub A()\r\nEnd Sub\r\n",
            "Sub A()\nEnd Sub",
            "Option Explicit\nSub A()\nEnd Sub\n",
        ] {
            let edited = declare_controls(source, &names).replace("Sub A()", "Sub B()");
            assert_eq!(
                undeclare_controls(&edited, &names),
                source.replace("Sub A()", "Sub B()")
            );
        }
        assert_eq!(
            undeclare_controls("Sub A()\nEnd Sub", &[]),
            "Sub A()\nEnd Sub"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn event_procedures_take_wider_parameter_types_and_the_vbe_gets_its_own_back() {
        let mut design = calc_vba::forms::FormDesign::default();
        design.controls.push(calc_vba::forms::ControlDesign::new("List1", calc_vba::forms::ControlKind::ListBox));
        let source = "Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\r\n\
                      Dim n As Integer\r\nEnd Sub\r\n\
                      Private Sub List1_MouseDown(ByVal Button As Integer, ByVal Shift As Integer, _\r\n\
                      ByVal X As Single, ByVal Y As Single)\r\nEnd Sub\r\n\
                      Private Sub Helper(n As Integer, Optional label As String = \"\u{e9}\")\r\nEnd Sub\r\n";
        let declared = declare_form(source, &design, &[]);
        let authored = &declared[..declared.find(GENERATED).unwrap()];
        assert_eq!(
            authored,
            "Private Sub UserForm_QueryClose(Cancel As LONG, CloseMode As LONG)\r\n\
             Dim n As Integer\r\nEnd Sub\r\n\
             Private Sub List1_MouseDown(ByVal Button As LONG, ByVal Shift As LONG, _\r\n\
             ByVal X As DOUBLE, ByVal Y As DOUBLE)\r\nEnd Sub\r\n\
             Private Sub Helper(n As Integer, Optional label As String = \"\u{e9}\")\r\nEnd Sub\r\n"
        );
        assert!(declared.contains("Dim dnaCalc0a0 As Long\r\n"), "{declared}");
        assert_eq!(undeclare_form(&declared, &design, &[]), source);
    }
}
