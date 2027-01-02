//! The font and the edges that an Omarchy theme gives the desktop's own menus and buttons, for DNA Calc's.
//!
//! They stand in `shell.toml` beside the theme's `colors.toml` (omacom/omarchy, docs/theming.md). Omarchy writes that file
//! for every theme, and what a theme says nothing about has the template's plain values. Those are not a wish of the
//! theme, so DNA Calc keeps its own look there.
use dna_strand::{Edge, Edges, Rgb, contrast_ratio};
use std::{collections::BTreeMap, path::Path};

/// Larger fonts are left out.
const MOST_BYTES: u64 = 8 << 20;

/// What `shell.toml` says, by section and key.
pub struct Shell<'a>(BTreeMap<(&'a str, String), &'a str>);

/// The font of the desktop's menus. `data` is the font's file, unless the font is an installed one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    pub family: String,
    pub data: Option<Vec<u8>>,
}

impl<'a> Shell<'a> {
    pub fn read(text: &'a str) -> Self {
        let mut section = "";
        let mut members = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|line| line.split(']').next()) {
                section = name.trim();
            } else if let Some((key, value)) = super::desktop_look::member(line) {
                members.insert((section, key.replace('_', "-")), value);
            }
        }
        Self(members)
    }

    fn get(&self, section: &str, key: &str) -> Option<&'a str> {
        self.0.iter().find(|((of, name), _)| *of == section && name == key).map(|(_, value)| *value)
    }

    /// The ground of the desktop's menus and panels.
    pub fn panel(&self) -> Option<Rgb> {
        self.get("popups", "background").and_then(color)
    }

    /// The edges, on a theme with this background and foreground.
    pub fn edges(&self, background: Rgb, foreground: Rgb) -> Edges {
        // They were chosen for the ground of the menus. Where that is light and the window dark, they belong to another look.
        if self.panel().is_some_and(|panel| contrast_ratio(panel, foreground) < 4.5) {
            return Edges::default();
        }
        // The template's line has the color of the text, which no theme that draws its own would leave so pale.
        let plain = self.get("controls", "normal-border").and_then(color) == Some(foreground)
            && self.get("controls", "normal-border-alpha") == Some("0.4");
        let ground = self.panel().unwrap_or(background);
        let control = |name: &str| if plain { None } else { self.edge("controls", name, "normal-border-width", ground) };
        Edges {
            button: control("normal-border"),
            pressed: control("pressed-border").or_else(|| control("selected-border")),
            field: control("field-border"),
            popup: self.edge("popups", "border", "border-width", ground),
        }
    }

    fn edge(&self, section: &str, name: &str, other_width: &str, ground: Rgb) -> Option<Edge> {
        let text = self.get(section, name)?;
        let width = self.get(section, &format!("{name}-width")).or_else(|| self.get(section, other_width));
        let width: f64 = width.and_then(|width| width.split_whitespace().next()).map_or(Some(1.0), |width| width.parse().ok())?;
        if width <= 0.0 {
            return None;
        }
        let two = width >= 2.0;
        if let Some(inside) = text.strip_prefix("bevel(").and_then(|text| text.strip_suffix(')')) {
            let colors: Vec<Rgb> = inside.split_whitespace().map(color).collect::<Option<_>>()?;
            return match colors[..] {
                [light, shade] => Some(Edge { outer: [light, shade], inner: two.then_some([light, shade]) }),
                [light, pale, dim, shade] => Some(Edge { outer: [light, shade], inner: two.then_some([pale, dim]) }),
                _ => None,
            };
        }
        // Of several colors that run into each other, the first. A name stands for another setting: the template's.
        let line = color(text.split_whitespace().next()?)?;
        let strength = self.get(section, &format!("{name}-alpha")).and_then(|alpha| alpha.parse::<f64>().ok()).unwrap_or(1.0).clamp(0.0, 1.0);
        let part = |of: fn(Rgb) -> u8| (f64::from(of(ground)) + (f64::from(of(line)) - f64::from(of(ground))) * strength).round() as u8;
        let line = [Rgb { r: part(|color| color.r), g: part(|color| color.g), b: part(|color| color.b) }; 2];
        Some(Edge { outer: line, inner: two.then_some(line) })
    }

    /// The font, from `theme`'s own folder where it brings one.
    pub fn font(&self, theme: &Path) -> Option<Font> {
        let family = self.get("font", "family")?.trim();
        if !is_family(family) {
            return None;
        }
        let data = match self.get("font", "file") {
            // A name without a folder, as Omarchy asks.
            Some(file) if file.contains(['/', '\\']) || file.starts_with('.') => return None,
            Some(file) => {
                let path = theme.join("fonts").join(file);
                if std::fs::metadata(&path).ok()?.len() > MOST_BYTES {
                    return None;
                }
                Some(one_of_a_collection(std::fs::read(path).ok()?, family)?)
            }
            None => None,
        };
        Some(Font { family: family.to_owned(), data })
    }
}

/// Whether a font's name is one that can become a part of a stylesheet.
pub(crate) fn is_family(name: &str) -> bool {
    let plain = |letter: char| letter.is_alphanumeric() || " .+-_".contains(letter);
    !name.is_empty() && name.chars().count() <= 100 && name.chars().all(plain)
}

pub(crate) fn color(text: &str) -> Option<Rgb> {
    let inside = ["rgb(", "rgba("].into_iter().find_map(|start| text.strip_prefix(start)?.strip_suffix(')'));
    let digits = inside.or_else(|| text.strip_prefix('#'))?;
    let digits = digits.get(..6).filter(|_| matches!(digits.len(), 6 | 8))?;
    super::desktop_look::hex(&format!("#{digits}"))
}

/// A page opens one font, and a `.ttc` file holds several: the one of this family out of it. Any other file as it is.
fn one_of_a_collection(file: Vec<u8>, family: &str) -> Option<Vec<u8>> {
    if !file.starts_with(b"ttcf") {
        return Some(file);
    }
    let short = |at: usize| Some(u16::from_be_bytes(file.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize);
    let long = |at: usize| Some(u32::from_be_bytes(file.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    // The tables of the font that begins at `at`: where each one's entry stands, where it is and how long.
    let tables = |at: usize| (0..short(at + 4)?).map(|table| {
        let entry = at + 12 + table * 16;
        Some((entry, long(entry + 8)?, long(entry + 12)?))
    }).collect::<Option<Vec<_>>>();
    let is_called = |tables: &[(usize, usize, usize)]| {
        let (_, names, _) = tables.iter().find(|table| file.get(table.0..table.0 + 4) == Some(b"name"))?;
        let words = names + short(names + 4)?;
        (0..short(names + 2)?).map(|record| names + 6 + record * 12).find(|&record| {
            let word = || {
                // The family's name for Windows, in UTF-16.
                (short(record)? == 3 && short(record + 6)? == 1).then_some(())?;
                let start = words + short(record + 10)?;
                let word = file.get(start..start + short(record + 8)?)?;
                let letters: Vec<u16> = word.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
                String::from_utf16(&letters).ok()
            };
            word().is_some_and(|word| word.eq_ignore_ascii_case(family))
        })
    };
    let (at, tables) = (0..long(8)?.min(64)).find_map(|font| {
        let at = long(12 + font * 4)?;
        let tables = tables(at)?;
        is_called(&tables).map(|_| (at, tables))
    })?;
    let mut one = file.get(at..at + 12)?.to_vec();
    let mut data = Vec::new();
    for &(entry, from, length) in &tables {
        one.extend(file.get(entry..entry + 8)?);
        one.extend(((12 + tables.len() * 16 + data.len()) as u32).to_be_bytes());
        one.extend((length as u32).to_be_bytes());
        data.extend(file.get(from..from.checked_add(length)?)?);
        data.resize(data.len().next_multiple_of(4), 0);
        // Tables may stand over each other in a file made to do harm.
        if data.len() as u64 > MOST_BYTES {
            return None;
        }
    }
    one.extend(data);
    Some(one)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(text: &str) -> Rgb {
        color(text).unwrap()
    }

    #[test]
    fn a_raised_button_and_a_sunken_field_are_read() {
        let text = "[popups]\nbackground = \"#c0c0c0\"\nborder = \"#101010\"\nborder-width = 1\n[controls]\nnormal_border = \"bevel(#ffffff #dfdfdf #808080 #000000)\"\n\
            normal_border_width = 2\nselected-border = \"bevel(#000000 #ffffff)\"\nselected-border-width = 1\nfield-border = \"rgba(7f9db9ff) #000000 90deg\"\n";
        let edges = Shell::read(text).edges(rgb("#ffffff"), rgb("#000000"));
        assert_eq!(edges.button, Some(Edge { outer: [rgb("#ffffff"), rgb("#000000")], inner: Some([rgb("#dfdfdf"), rgb("#808080")]) }));
        assert_eq!(edges.pressed, Some(Edge { outer: [rgb("#000000"), rgb("#ffffff")], inner: None }));
        assert_eq!(edges.field.unwrap().outer, [rgb("#7f9db9"); 2]);
        assert_eq!(edges.popup, Some(Edge { outer: [rgb("#101010"); 2], inner: None }));
        // White text does not belong on those menus, nor do their edges around it.
        assert_eq!(Shell::read(text).edges(rgb("#101010"), rgb("#ffffff")), Edges::default());
    }

    #[test]
    fn what_omarchy_writes_for_every_theme_is_no_wish_of_the_theme() {
        let text = "[controls]\nnormal-color = \"#a9b1d6\"\nnormal-border = \"#a9b1d6\"\nnormal-border-width = 1\nnormal-border-alpha = 0.4\n\
            selected-border = \"#a9b1d6\"\n[font]\nbase-size = 12\n[popups]\nbackground = \"#1a1b26\"\nborder = \"hyprland.active-border\"\n";
        let shell = Shell::read(text);
        assert_eq!(shell.edges(rgb("#1a1b26"), rgb("#a9b1d6")), Edges::default());
        assert_eq!(shell.font(Path::new("/nowhere")), None);
    }

    #[test]
    fn a_font_comes_from_the_themes_folder_alone() {
        let font = |text: &str| Shell::read(text).font(Path::new("/nowhere"));
        assert_eq!(font("[font]\nfamily = \"Liberation Sans\"").unwrap(), Font { family: "Liberation Sans".into(), data: None });
        assert_eq!(font("[font]\nfamily = \"A\\\"; } body { x: y\""), None);
        assert_eq!(font("[font]\nfamily = \"Chicago\"\nfile = \"../../secret\""), None);
        assert_eq!(font("[font]\nfamily = \"Chicago\"\nfile = \"missing.ttf\""), None);
    }

    /// A collection with two fonts of one table each: the names.
    #[test]
    fn a_font_is_taken_out_of_a_collection() {
        let names = |family: &str| {
            let word: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
            let numbers = [0, 1, 18, 3, 1, 0x409, 1, word.len() as u16, 0];
            [numbers.iter().flat_map(|number| number.to_be_bytes()).collect(), word].concat()
        };
        let (first, second) = (names("Small 64"), names("Small 80"));
        let mut file = b"ttcf\0\x01\0\0\0\0\0\x02\0\0\0\x14\0\0\0\x30".to_vec();
        for (at, length) in [(76, first.len()), (76 + first.len(), second.len())] {
            file.extend(b"\0\x01\0\0\0\x01\0\0\0\0\0\0name\0\0\0\0");
            file.extend((at as u32).to_be_bytes());
            file.extend((length as u32).to_be_bytes());
        }
        file.extend([first, second.clone()].concat());
        let one = one_of_a_collection(file.clone(), "Small 80").unwrap();
        assert_eq!(&one[..6], b"\0\x01\0\0\0\x01");
        assert_eq!(&one[28..28 + second.len()], second);
        assert_eq!(one_of_a_collection(file.clone(), "Small 81"), None);
        assert_eq!(one_of_a_collection(file[..90].to_vec(), "Small 80"), None);
        assert_eq!(one_of_a_collection(b"plain".to_vec(), "any"), Some(b"plain".to_vec()));
    }
}
