//! What a picture file is and the size it has by itself, read from its header: PNG, JPEG, GIF and BMP. Files of
//! other kinds have no size here.

/// A picture file's MIME type, and its width and height in points where its header states them in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureFacts {
    /// The MIME type.
    pub content_type: &'static str,
    /// Width and height in points at the file's own resolution, or 96 dots an inch where it states none.
    pub size: Option<(f64, f64)>,
}

/// Points of `pixels` at `dots` an inch.
fn points(pixels: u32, dots: Option<f64>) -> f64 {
    f64::from(pixels) * 72.0 / dots.filter(|dots| *dots >= 1.0).unwrap_or(96.0)
}

fn big(bytes: &[u8], at: usize, length: usize) -> Option<u32> {
    Some(bytes.get(at..at + length)?.iter().fold(0, |sum, byte| sum << 8 | u32::from(*byte)))
}

fn little(bytes: &[u8], at: usize, length: usize) -> Option<u32> {
    Some(bytes.get(at..at + length)?.iter().rev().fold(0, |sum, byte| sum << 8 | u32::from(*byte)))
}

const METRES_AN_INCH: f64 = 0.0254;

fn png(bytes: &[u8]) -> Option<(f64, f64)> {
    let (width, height) = (big(bytes, 16, 4)?, big(bytes, 20, 4)?);
    let mut dots = (None, None);
    let mut at = 8;
    while let (Some(length), Some(name)) = (big(bytes, at, 4), bytes.get(at + 4..at + 8)) {
        match name {
            // Dots a metre, where the unit is stated.
            b"pHYs" if bytes.get(at + 16) == Some(&1) => {
                let stated = |from| big(bytes, from, 4).map(|dots| (f64::from(dots) * METRES_AN_INCH).round());
                dots = (stated(at + 8), stated(at + 12));
                break;
            }
            b"IDAT" | b"IEND" => break,
            _ => at = at.checked_add(length as usize)?.checked_add(12)?,
        }
    }
    Some((points(width, dots.0), points(height, dots.1)))
}

fn jpeg(bytes: &[u8]) -> Option<(f64, f64)> {
    let mut dots = (None, None);
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD8 => at += 2,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let (height, width) = (big(bytes, at + 5, 2)?, big(bytes, at + 7, 2)?);
                return Some((points(width, dots.0), points(height, dots.1)));
            }
            _ => {
                if marker == 0xE0 && bytes.get(at + 4..at + 9) == Some(b"JFIF\0") {
                    // Dots an inch or a centimetre; 0 states only the shape of a pixel.
                    let unit = match bytes.get(at + 11)? {
                        1 => Some(1.0),
                        2 => Some(2.54),
                        _ => None,
                    };
                    let stated = |from| Some(f64::from(big(bytes, from, 2)?) * unit?);
                    dots = (stated(at + 12), stated(at + 14));
                }
                at += 2 + big(bytes, at + 2, 2)? as usize;
            }
        }
    }
}

fn bmp(bytes: &[u8]) -> Option<(f64, f64)> {
    // The older header, of 12 bytes, has neither a resolution nor rows from the top down.
    if little(bytes, 14, 4)? == 12 {
        return Some((points(little(bytes, 18, 2)?, None), points(little(bytes, 20, 2)?, None)));
    }
    let (width, height) = (little(bytes, 18, 4)?, (little(bytes, 22, 4)? as i32).unsigned_abs());
    let stated = |from| little(bytes, from, 4).filter(|dots| *dots != 0).map(|dots| (f64::from(dots) * METRES_AN_INCH).round());
    Some((points(width, stated(38)), points(height, stated(42))))
}

/// What the picture file `bytes` is; `None` for a file that is no picture a workbook can hold.
pub fn picture_facts(bytes: &[u8]) -> Option<PictureFacts> {
    let starts = |with: &[u8]| bytes.starts_with(with);
    let (content_type, size) = if starts(b"\x89PNG\r\n\x1a\n") {
        ("image/png", png(bytes))
    } else if starts(&[0xFF, 0xD8, 0xFF]) {
        ("image/jpeg", jpeg(bytes))
    } else if starts(b"GIF87a") || starts(b"GIF89a") {
        let side = |at| little(bytes, at, 2).map(|pixels| points(pixels, None));
        ("image/gif", side(6).zip(side(8)))
    } else if starts(b"BM") {
        ("image/bmp", bmp(bytes))
    } else if starts(b"II*\0") || starts(b"MM\0*") {
        ("image/tiff", None)
    } else if bytes.get(40..44) == Some(b" EMF") {
        ("image/x-emf", None)
    } else if starts(&[0xD7, 0xCD, 0xC6, 0x9A]) {
        ("image/x-wmf", None)
    } else {
        return None;
    };
    Some(PictureFacts { content_type, size: size.filter(|(width, height)| *width > 0.0 && *height > 0.0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(width: u32, height: u32, dots_a_metre: Option<u32>) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
        if let Some(dots) = dots_a_metre {
            bytes.extend(b"\0\0\0\x09pHYs");
            bytes.extend(dots.to_be_bytes());
            bytes.extend(dots.to_be_bytes());
            bytes.extend([1, 0, 0, 0, 0]);
        }
        bytes.extend(b"\0\0\0\0IEND\0\0\0\0");
        bytes
    }

    #[test]
    fn a_pictures_own_size_follows_its_resolution() {
        let size = |bytes: &[u8]| picture_facts(bytes).and_then(|facts| facts.size);
        assert_eq!(size(&png_of(96, 48, None)), Some((72.0, 36.0)));
        // 11,811 dots a metre are 300 an inch.
        assert_eq!(size(&png_of(300, 150, Some(11_811))), Some((72.0, 36.0)));
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        jpeg.extend(b"JFIF\0\x01\x01\x01\0\x48\0\x48\0\0");
        jpeg.extend([0xFF, 0xC0, 0, 11, 8, 0, 100, 0, 200, 1, 1, 0x11, 0]);
        assert_eq!(size(&jpeg), Some((200.0, 100.0)));
        assert_eq!(size(b"GIF89a\x60\0\x30\0"), Some((72.0, 36.0)));
        let mut bmp = vec![0; 54];
        bmp[..2].copy_from_slice(b"BM");
        bmp[14] = 40;
        bmp[18] = 96;
        bmp[22..26].copy_from_slice(&(-48_i32).to_le_bytes());
        assert_eq!(size(&bmp), Some((72.0, 36.0)));
    }

    #[test]
    fn a_broken_header_has_no_size() {
        for whole in [png_of(9, 9, Some(1)), vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0xFF, 0xC0], b"GIF89a".to_vec(), b"BM".to_vec()] {
            for end in 0..whole.len() {
                let _ = picture_facts(&whole[..end]);
            }
        }
        assert_eq!(picture_facts(b"no picture"), None);
        assert_eq!(picture_facts(&[0xFF, 0xD8, 0xFF, 0xD8]).and_then(|facts| facts.size), None);
    }
}
