//! The pictures of headers and footers, which the text of a section shows where it says `&G`.
use crate::PictureMedia;

/// The names Excel gives the pictures in the sheet's drawing: left, center and right, of the header and the footer.
/// Pages with texts of their own add `EVEN` or `FIRST`.
pub const HEADER_PICTURE_PLACES: [&str; 6] = ["LH", "CH", "RH", "LF", "CF", "RF"];

/// Whether `name` is the place of a header or footer picture.
pub fn is_header_picture_place(name: &str) -> bool {
    let place = name.strip_suffix("EVEN").or_else(|| name.strip_suffix("FIRST")).unwrap_or(name);
    HEADER_PICTURE_PLACES.contains(&place)
}

/// The place of the picture in `section` (0 left, 1 center, 2 right) of a header or footer of the `odd`, `even` or
/// `first` pages.
pub fn header_picture_place(pages: &str, footer: bool, section: usize) -> String {
    let suffix = match pages {
        "even" => "EVEN",
        "first" => "FIRST",
        _ => "",
    };
    format!("{}{suffix}", HEADER_PICTURE_PLACES[usize::from(footer) * 3 + section.min(2)])
}

/// One, in the fractions of VML (`65536f`).
pub const VML_ONE: i64 = 65_536;

/// The picture of one section of a header or footer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HeaderPicture {
    pub image: PictureMedia,
    /// The name of the file it came from, without the folder (`o:title`).
    pub title: String,
    /// The file a macro named, which no file format keeps.
    pub file: Option<String>,
    /// Its size on paper, in EMU.
    pub width: i64,
    pub height: i64,
    /// What is cut from the left, top, right and bottom, as shares of the image in 65,536ths.
    pub crop: [i64; 4],
    /// Contrast and brightness, `gain` and `blacklevel`, in 65,536ths: an unchanged image has `65536` and `0`.
    pub gain: i64,
    pub black_level: i64,
    pub grayscale: bool,
    /// Black and white only.
    pub bilevel: bool,
    /// Whether a new width changes the height too.
    pub keeps_shape: bool,
}

impl HeaderPicture {
    /// A picture with nothing done to it.
    pub fn new(image: PictureMedia, title: String, width: i64, height: i64) -> Self {
        Self {
            image, title, file: None, width, height, crop: [0; 4], gain: VML_ONE, black_level: 0, grayscale: false, bilevel: false,
            keeps_shape: true,
        }
    }

    /// The image cut and colored as it prints, `width` by `height`, as an SVG document. `None` when the bytes are not held.
    pub fn svg(&self, width: f64, height: f64, data_url: &str) -> Option<String> {
        if self.image.bytes.is_empty() || !(width > 0. && height > 0.) {
            return None;
        }
        let share = |part: i64| part as f64 / VML_ONE as f64;
        let [left, top, right, bottom] = self.crop.map(share);
        let (wide, high) = ((1. - left - right).max(0.001), (1. - top - bottom).max(0.001));
        let mut steps = String::new();
        if self.grayscale || self.bilevel {
            steps += "<feColorMatrix type=\"saturate\" values=\"0\"/>";
        }
        let mut channels = |function: &str| {
            let each: String = ["R", "G", "B"].iter().map(|channel| format!("<feFunc{channel} {function}/>")).collect();
            steps += &format!("<feComponentTransfer>{each}</feComponentTransfer>");
        };
        if self.gain != VML_ONE || self.black_level != 0 {
            let gain = share(self.gain);
            channels(&format!("type=\"linear\" slope=\"{gain}\" intercept=\"{}\"", 0.5 - 0.5 * gain + share(self.black_level)));
        }
        if self.bilevel {
            channels("type=\"discrete\" tableValues=\"0 1\"");
        }
        let (filter, used) = if steps.is_empty() {
            (String::new(), "")
        } else {
            // Text renderers and browsers else compute with linear light.
            (format!("<filter id=\"look\" x=\"0\" y=\"0\" width=\"1\" height=\"1\" color-interpolation-filters=\"sRGB\">{steps}</filter>"),
                " filter=\"url(#look)\"")
        };
        Some(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" height=\"{height}\" \
             viewBox=\"0 0 {width} {height}\">{filter}<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" \
             xlink:href=\"{data_url}\"{used}/></svg>",
            -left / wide * width, -top / high * height, width / wide, height / high,
        ))
    }
}
