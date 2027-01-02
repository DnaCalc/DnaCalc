//! Characters drawn by Windows itself, for the worksheet's painter (dc-bh2hz).
//!
//! Excel draws its cells with Windows' classic text drawing (GDI with ClearType). The same call gives the same pixels:
//! all 37 texts cut from Excel's pictures agree exactly, where a font file drawn by our own code comes only near them.
//! A character is drawn black on white and read back as the seven steps of its smoothing.
//!
//! Windows gives Arial for a family it doesn't have and says nothing, so the family is looked for first ([`found`]): in
//! Windows, then in what Office downloaded for itself, then among the faces that stand in for it (dc-wzvrp).

use crate::fonts::{self, Brought};
use calc_glyphs::{Blend, Glyph, Line, Set, Wanted};
use std::collections::BTreeSet;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{LPARAM, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, AddFontResourceExW, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject, ETO_OPAQUE, EnumFontFamiliesExW, ExtTextOutW, FR_PRIVATE, GdiFlush,
    GetCharWidth32W, GetOutlineTextMetricsW, GetTextExtentPoint32W, HBITMAP, HDC, HFONT, LOGFONTW, OUT_DEFAULT_PRECIS,
    OUTLINETEXTMETRICW, SelectObject, TEXTMETRICW, SetBkColor, SetTextAlign, SetTextColor, TA_BASELINE, TA_LEFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETFONTSMOOTHING, SPI_GETFONTSMOOTHINGCONTRAST, SPI_GETFONTSMOOTHINGTYPE, SystemParametersInfoW,
};

/// What the program knows of faces that a computer may not have. This package knows Windows only, so it is told.
pub struct StandIns {
    /// The families to draw this one in where it isn't installed, at so many pixels: first choice first, each with its height.
    pub families: fn(&str, u16) -> Vec<(String, u16)>,
    /// The whole pixels that Excel moves on after a character of this family, where that is known. The last says that
    /// the face is neither bold nor italic.
    pub advance: fn(&str, char, f64, bool) -> Option<f64>,
}

/// Whether this computer smooths text in colour (ClearType), and its contrast in thousandths.
fn smoothing() -> (bool, u16) {
    let read = |what| {
        let mut value = 0u32;
        // SAFETY: each of these questions writes one 32-bit number to the pointer.
        unsafe { SystemParametersInfoW(what, 0, (&raw mut value).cast(), 0) };
        value
    };
    let contrast = read(SPI_GETFONTSMOOTHINGCONTRAST);
    (read(SPI_GETFONTSMOOTHING) != 0 && read(SPI_GETFONTSMOOTHINGTYPE) == 2,
        if (1000..=2200).contains(&contrast) { contrast as u16 } else { 1200 })
}

/// Whether Windows has the family, by any of its names.
fn here(family: &str) -> bool {
    unsafe extern "system" fn one(_: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, seen: LPARAM) -> i32 {
        // SAFETY: `seen` is the address of the flag below, which outlives the question.
        unsafe { *(seen as *mut bool) = true };
        0
    }
    let mut seen = false;
    // SAFETY: the structure is plain numbers, for which zeros are valid. Its name ends with a zero, because one is left.
    unsafe {
        let mut asked: LOGFONTW = std::mem::zeroed();
        asked.lfCharSet = DEFAULT_CHARSET;
        // A longer name than this is none that Windows has.
        let units: Vec<u16> = family.encode_utf16().collect();
        if units.is_empty() || units.len() >= asked.lfFaceName.len() {
            return false;
        }
        asked.lfFaceName[..units.len()].copy_from_slice(&units);
        let dc = CreateCompatibleDC(null_mut());
        EnumFontFamiliesExW(dc, &asked, Some(one), (&raw mut seen) as LPARAM, 0);
        DeleteDC(dc);
    }
    seen
}

/// Whether the family can be drawn in, once the files that Office downloaded or that came with the program are loaded. They
/// are loaded for this process only and stay as long as it runs.
fn loaded(family: &str, brought: &Brought) -> bool {
    static TRIED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if here(family) {
        return true;
    }
    let mut tried = TRIED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !tried.insert(family.to_lowercase()) {
        return here(family);
    }
    let files = fonts::office(family);
    for file in &files {
        let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the path ends with a zero.
        unsafe { AddFontResourceExW(path.as_ptr(), FR_PRIVATE, null()) };
    }
    let brought = brought.iter().filter(|(name, _)| files.is_empty() && name.eq_ignore_ascii_case(family));
    for file in brought.flat_map(|(_, files)| *files) {
        let fonts = 0u32;
        // SAFETY: the bytes are part of the program, and Windows copies them.
        unsafe { AddFontMemResourceEx(file.as_ptr().cast(), file.len() as u32, null(), &fonts) };
    }
    here(family)
}

/// The face to draw in: its family and height, and whether it stands in for the one asked for.
fn found(wanted: &Wanted, brought: &Brought, stand_ins: &StandIns) -> (Wanted, bool) {
    if !wanted.stand_in && loaded(&wanted.family, brought) {
        return (wanted.clone(), false);
    }
    match (stand_ins.families)(&wanted.family, wanted.pixels).into_iter().find(|(family, _)| loaded(family, brought)) {
        Some((family, pixels)) => (Wanted { family, pixels, ..wanted.clone() }, true),
        None => (wanted.clone(), false),
    }
}

/// A picture in memory that Windows draws on, and the font selected for it.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    bits: *mut u32,
    width: usize,
    height: usize,
}

impl Canvas {
    fn new(width: usize, height: usize, wanted: &Wanted, quality: u32) -> Option<Self> {
        let name: Vec<u16> = wanted.family.encode_utf16().chain([0]).collect();
        // SAFETY: the bitmap's pixels live as long as `bitmap`, which `drop` deletes. `name` ends with a zero.
        unsafe {
            let mut canvas = Self { dc: CreateCompatibleDC(null_mut()), bitmap: null_mut(), font: null_mut(), bits: null_mut(), width, height };
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width as i32;
            info.bmiHeader.biHeight = -(height as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            canvas.bitmap = CreateDIBSection(canvas.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            canvas.bits = bits.cast();
            canvas.font = CreateFontW(
                -i32::from(wanted.pixels), 0, 0, 0, if wanted.bold { 700 } else { 400 }, wanted.italic.into(), 0, 0,
                DEFAULT_CHARSET.into(), OUT_DEFAULT_PRECIS.into(), CLIP_DEFAULT_PRECIS.into(), quality, 0, name.as_ptr(),
            );
            if canvas.dc.is_null() || canvas.bits.is_null() || canvas.font.is_null() {
                return None;
            }
            SelectObject(canvas.dc, canvas.bitmap);
            SelectObject(canvas.dc, canvas.font);
            SetTextAlign(canvas.dc, TA_BASELINE | TA_LEFT);
            SetTextColor(canvas.dc, 0);
            SetBkColor(canvas.dc, 0x00ff_ffff);
            Some(canvas)
        }
    }

    fn advance(&self, text: &[u16]) -> i32 {
        let (mut width, mut size) = (0, SIZE { cx: 0, cy: 0 });
        // SAFETY: both questions write one number or size. A character of another font (Windows takes one that has it)
        // is measured as text, for which the first question would answer with this font's own blank.
        unsafe {
            match text {
                [unit] if *unit < 0x250 => { GetCharWidth32W(self.dc, (*unit).into(), (*unit).into(), &mut width); }
                _ => {
                    GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut size);
                    width = size.cx;
                }
            }
        }
        width
    }

    fn glyph(&self, character: char, steps: &[u8; 7]) -> Glyph {
        let mut units = [0; 2];
        let text = &*character.encode_utf16(&mut units);
        let (x, y) = (self.width as i32 / 3, self.height as i32 * 2 / 3);
        let everything = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: self.width as i32, bottom: self.height as i32 };
        // SAFETY: `bits` points at width * height pixels, and GdiFlush ends the drawing before they are read.
        let pixels = unsafe {
            ExtTextOutW(self.dc, x, y, ETO_OPAQUE, &everything, text.as_ptr(), text.len() as u32, null());
            GdiFlush();
            std::slice::from_raw_parts(self.bits, self.width * self.height)
        };
        let step = |value: u8| (0..7).min_by_key(|&step| steps[usize::from(step)].abs_diff(value)).unwrap_or(0);
        let levels: Vec<[u8; 3]> = pixels.iter().map(|pixel| {
            let [_, red, green, blue] = pixel.to_be_bytes();
            [red, green, blue].map(|value| if value == 255 { 0 } else { step(value) })
        }).collect();
        Glyph::trimmed(-x, -y, self.width, &levels, self.advance(text))
    }

    /// Where the font wants its underline and its strikethrough.
    fn lines(&self, pixels: u16) -> (Line, Line) {
        // SAFETY: the structure is plain numbers and offsets, for which zeros are valid, and its size is given.
        let (metrics, found) = unsafe {
            let mut metrics: OUTLINETEXTMETRICW = std::mem::zeroed();
            metrics.otmSize = size_of::<OUTLINETEXTMETRICW>() as u32;
            let found = GetOutlineTextMetricsW(self.dc, metrics.otmSize, &mut metrics);
            (metrics, found)
        };
        if found == 0 {
            let part = |of: i32| (i32::from(pixels) / of) as i16;
            return (Line { top: part(9), thick: 1 }, Line { top: -part(4), thick: 1 });
        }
        (
            Line { top: -metrics.otmsUnderscorePosition as i16, thick: metrics.otmsUnderscoreSize.max(1) as u16 },
            Line { top: -metrics.otmsStrikeoutPosition as i16, thick: metrics.otmsStrikeoutSize.max(1) as u16 },
        )
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: all three were made by this canvas, and nothing else holds them.
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.font);
            DeleteObject(self.bitmap);
        }
    }
}

/// The characters asked for, as Excel would show them on this computer. `brought` are the fonts that the program has with it.
pub fn draw(asked: &Wanted, brought: &Brought, stand_ins: &StandIns) -> Option<Set> {
    let (colour, contrast) = smoothing();
    let (wanted, stands_in) = found(asked, brought, stand_ins);
    let wanted = &wanted;
    let em = usize::from(wanted.pixels);
    let canvas = Canvas::new(em * 5 + 24, em * 4 + 24, wanted, if colour { CLEARTYPE_QUALITY } else { ANTIALIASED_QUALITY }.into())?;
    let blend = Blend::new(f64::from(contrast) / 1000.);
    let steps = std::array::from_fn(|step| blend.mix(0, 255, step as u8));
    let (underline, strike) = canvas.lines(wanted.pixels);
    let mut set = Set { contrast, underline, strike, glyphs: wanted.characters.iter().map(|&c| (c, canvas.glyph(c, &steps))).collect() };
    if stands_in {
        for (&c, glyph) in &mut set.glyphs {
            if let Some(known) = (stand_ins.advance)(&asked.family, c, f64::from(asked.pixels), !asked.bold && !asked.italic) {
                glyph.advance = known as i16;
            }
        }
    }
    Some(set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::CellFace;

    const STAND_INS: StandIns = StandIns {
        families: |family, pixels| CellFace { name: family.into(), size: 11. }.stand_ins(pixels),
        advance: |family, c, pixels, plain| CellFace { name: family.into(), size: 11. }.known_advance(c, pixels, plain),
    };

    /// Native-only: asks Windows. Arial is on every Windows computer.
    #[test]
    fn dc_bh2hz_windows_draws_the_characters_asked_for() {
        let wanted = Wanted { family: "Arial".into(), pixels: 13, bold: false, italic: false, characters: vec!['1', ' ', 'l'], stand_in: false };
        let set = draw(&wanted, &[], &STAND_INS).unwrap();
        assert_eq!(set.glyphs[&' '].width, 0);
        assert_eq!(set.glyphs[&'1'].advance, 7);
        // Its outline is 1466 of 2048 units high, 9.3 pixels here. Which whole number that becomes is for Windows to say.
        assert!((9..=10).contains(&set.glyphs[&'1'].height), "{} pixels high", set.glyphs[&'1'].height);
        assert!(set.glyphs[&'l'].advance < 7);
        assert!(set.underline.top > 0 && set.strike.top < 0, "underline at {}, strikethrough at {}", set.underline.top, set.strike.top);
    }

    /// Native-only: asks Windows, which has Arial for every family it doesn't have.
    #[test]
    fn dc_wzvrp_a_font_that_is_not_installed_is_drawn_in_the_one_that_stands_in_for_it() {
        const MORROW: [&[u8]; 1] = [include_bytes!("../../../crates/calc-chart-render/fonts/MorrowSansNarrow-Regular.ttf")];
        const BROUGHT: [(&str, &[&[u8]]); 1] = [("Morrow Sans Narrow", &MORROW)];
        let wanted = |family: &str, stand_in| Wanted { family: family.into(), pixels: 15, bold: false, italic: false, characters: vec!['1', 'a', '/'], stand_in };
        let shapes = |set: &Set| set.glyphs.values().map(|glyph| (glyph.width, glyph.levels.clone())).collect::<Vec<_>>();
        let aptos = draw(&wanted("Aptos Narrow", true), &BROUGHT, &STAND_INS).unwrap();
        let arial = draw(&wanted("Arial", false), &BROUGHT, &STAND_INS).unwrap();
        let morrow = draw(&wanted("Morrow Sans Narrow", false), &BROUGHT, &STAND_INS).unwrap();
        assert_eq!(shapes(&aptos), shapes(&morrow));
        assert_ne!(shapes(&aptos), shapes(&arial));
        // Excel's own steps in Aptos Narrow 11.
        assert_eq!(['1', 'a', '/'].map(|c| aptos.glyphs[&c].advance), [7, 8, 5]);
        assert!(!here("No Such Font At All"));
        assert_ne!(shapes(&draw(&wanted("No Such Font At All", false), &BROUGHT, &STAND_INS).unwrap()), shapes(&arial));
    }
}
