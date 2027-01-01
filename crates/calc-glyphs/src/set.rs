//! The characters of one face at one height, and how they travel.

use std::collections::BTreeMap;

/// One character's smoothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyph {
    /// The left edge from the pen and the top edge from the baseline, downwards, in pixels.
    pub left: i16,
    pub top: i16,
    pub width: u16,
    pub height: u16,
    /// How far the pen moves.
    pub advance: i16,
    /// How many of 6 samples are covered, for red, green and blue, by rows.
    pub levels: Vec<[u8; 3]>,
}

impl Glyph {
    /// Cuts away the empty rows and columns around the ink.
    pub fn trimmed(left: i32, top: i32, width: usize, levels: &[[u8; 3]], advance: i32) -> Self {
        let height = levels.len() / width.max(1);
        let ink = |x: usize, y: usize| levels[y * width + x] != [0; 3];
        let rows = || (0..height).filter(|&y| (0..width).any(|x| ink(x, y)));
        let columns = || (0..width).filter(|&x| (0..height).any(|y| ink(x, y)));
        let edges = (rows().next(), rows().next_back(), columns().next(), columns().next_back());
        let advance = advance as i16;
        let (Some(top_row), Some(bottom_row), Some(first), Some(last)) = edges else {
            return Self { advance, ..Self::default() };
        };
        Self {
            left: (left + first as i32) as i16,
            top: (top + top_row as i32) as i16,
            width: (last - first + 1) as u16,
            height: (bottom_row - top_row + 1) as u16,
            advance,
            levels: (top_row..=bottom_row).flat_map(|y| levels[y * width + first..=y * width + last].iter().copied()).collect(),
        }
    }
}

/// An underline or a strikethrough: its top edge from the baseline, downwards, and its thickness.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    pub top: i16,
    pub thick: u16,
}

/// Characters of one face, height and style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    /// The contrast the machine smooths with, in thousandths ([`super::Blend::new`]).
    pub contrast: u16,
    pub underline: Line,
    pub strike: Line,
    pub glyphs: BTreeMap<char, Glyph>,
}

/// Which characters are asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub family: String,
    /// The height of an em.
    pub pixels: u16,
    pub bold: bool,
    pub italic: bool,
    pub characters: Vec<char>,
    /// Draw them in the face that stands in for the family, also where the family is installed.
    pub stand_in: bool,
}

impl Wanted {
    /// The most characters one question asks for, and the tallest.
    pub const MOST: usize = 512;
    pub const TALLEST: u16 = 600;

    /// As the query of an address: `face=43.61&size=15&style=1&of=41.42`, with every character by its number.
    pub fn query(&self) -> String {
        let numbers = |list: &mut dyn Iterator<Item = char>| list.map(|c| format!("{:x}", u32::from(c))).collect::<Vec<_>>().join(".");
        let stand_in = if self.stand_in { "&own=1" } else { "" };
        format!("face={}&size={}&style={}{stand_in}&of={}", numbers(&mut self.family.chars()), self.pixels,
            u8::from(self.bold) + 2 * u8::from(self.italic), numbers(&mut self.characters.iter().copied()))
    }

    /// Reads [`Self::query`]. The page that asks is ours, but its workbook names the face.
    pub fn parse(query: &str) -> Option<Self> {
        let field = |name: &str| query.split('&').find_map(|field| field.strip_prefix(name)?.strip_prefix('='));
        let characters = |name: &str| -> Option<Vec<char>> {
            field(name)?.split('.').filter(|c| !c.is_empty()).map(|c| char::from_u32(u32::from_str_radix(c, 16).ok()?)).collect()
        };
        let family: String = characters("face")?.into_iter().collect();
        let style: u8 = field("style")?.parse().ok().filter(|style| *style < 4)?;
        let pixels = field("size")?.parse().ok().filter(|size| (1..=Self::TALLEST).contains(size))?;
        let characters = characters("of")?;
        (characters.len() <= Self::MOST && family.chars().count() < 64 && !family.chars().any(char::is_control))
            .then_some(Self { family, pixels, bold: style & 1 != 0, italic: style & 2 != 0, characters, stand_in: field("own") == Some("1") })
    }
}

/// Whether a character is drawn the same whatever stands beside it, so that a sheet can set it by itself. The scripts
/// that join, reorder or stack their letters, and pictures such as emoji, are left to whoever shapes text.
pub fn draws_alone(c: char) -> bool {
    matches!(c, ' '..='~' | '\u{a0}'..='\u{ac}' | '\u{ae}'..='\u{2ff}' | '\u{370}'..='\u{482}' | '\u{48a}'..='\u{58f}'
        | '\u{1e00}'..='\u{200a}' | '\u{2010}'..='\u{2027}' | '\u{202f}'..='\u{205f}' | '\u{2070}'..='\u{20cf}'
        | '\u{2100}'..='\u{23ff}' | '\u{2500}'..='\u{25ff}' | '\u{3000}'..='\u{3029}' | '\u{3030}'..='\u{3098}'
        | '\u{309b}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}' | '\u{ff01}'..='\u{ff9d}')
}

/// The most pixels a character is wide or high: as many as the page keeps its characters in.
pub(crate) const MOST: u16 = 2048;

const MARK: [u8; 4] = *b"dcg1";

impl Set {
    pub fn write(&self) -> Vec<u8> {
        let mut out = MARK.to_vec();
        let two = |out: &mut Vec<u8>, values: &[u16]| values.iter().for_each(|v| out.extend(v.to_le_bytes()));
        two(&mut out, &[self.contrast, self.underline.top as u16, self.underline.thick, self.strike.top as u16, self.strike.thick]);
        for (&c, glyph) in &self.glyphs {
            out.extend(u32::from(c).to_le_bytes());
            two(&mut out, &[glyph.left as u16, glyph.top as u16, glyph.width, glyph.height, glyph.advance as u16]);
            out.extend(glyph.levels.as_flattened());
        }
        out
    }

    /// `None` for bytes that are not a whole set.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(&MARK)?;
        let mut take = |n: usize| {
            let (taken, after) = rest.split_at_checked(n)?;
            rest = after;
            Some(taken)
        };
        fn two<const N: usize>(bytes: &[u8]) -> [u16; N] {
            std::array::from_fn(|i| u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]))
        }
        let [contrast, under, under_thick, strike, strike_thick] = two(take(10)?);
        let mut set = Self {
            contrast,
            underline: Line { top: under as i16, thick: under_thick },
            strike: Line { top: strike as i16, thick: strike_thick },
            glyphs: BTreeMap::new(),
        };
        while let Some(number) = take(4) {
            let c = char::from_u32(u32::from_le_bytes(number.try_into().ok()?))?;
            let [left, top, width, height, advance] = two(take(10)?);
            if width.max(height) > MOST {
                return None;
            }
            let levels = take(usize::from(width) * usize::from(height) * 3)?;
            let levels = levels.chunks_exact(3).map(|p| [p[0].min(6), p[1].min(6), p[2].min(6)]).collect();
            set.glyphs.insert(c, Glyph { left: left as i16, top: top as i16, width, height, advance: advance as i16, levels });
        }
        rest.is_empty().then_some(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_a_set_and_its_question_arrive_as_they_were_sent() {
        let ink = [[0; 3], [1, 2, 3], [0; 3], [0; 3], [0, 0, 6], [0; 3]];
        let glyph = Glyph::trimmed(-1, -9, 3, &ink, 7);
        assert_eq!((glyph.left, glyph.top, glyph.width, glyph.height), (0, -9, 1, 2));
        let blank = Glyph::trimmed(0, 0, 3, &[[0; 3]; 6], 4);
        assert_eq!(blank, Glyph { advance: 4, ..Glyph::default() });
        let set = Set { contrast: 1200, underline: Line { top: 2, thick: 1 }, strike: Line { top: -4, thick: 1 },
            glyphs: [('é', glyph), (' ', blank)].into() };
        let bytes = set.write();
        assert_eq!(Set::read(&bytes), Some(set));
        assert_eq!(Set::read(&bytes[..bytes.len() - 1]), None);
        assert_eq!(Set::read(b"<html>"), None);
        // As wide and high as four bytes cannot count.
        let mut huge = bytes[..14].to_vec();
        huge.extend(u32::from('A').to_le_bytes());
        huge.extend([0u16, 0, 40960, 34953, 0].iter().flat_map(|v| v.to_le_bytes()));
        assert_eq!(Set::read(&huge), None);

        let wanted = Wanted { family: "Yu Göthic & Co".into(), pixels: 15, bold: true, italic: false, characters: vec!['A', '€'], stand_in: false };
        let other = Wanted { stand_in: true, ..wanted.clone() };
        assert_eq!([&wanted, &other].map(|wanted| Wanted::parse(&wanted.query())), [Some(wanted.clone()), Some(other.clone())]);
        assert_eq!(Wanted::parse("face=41&size=0&style=0&of=41"), None);
        assert_eq!(Wanted::parse("face=0&size=9&style=0&of=41"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_only_characters_that_stand_alone_are_set_by_themselves() {
        assert!("Total 1,234.50 €ßЖλ–中한ア".chars().all(draws_alone));
        assert!("\u{301}\u{200d}ابकไ😀\u{ad}\t".chars().all(|c| !draws_alone(c)));
    }
}
