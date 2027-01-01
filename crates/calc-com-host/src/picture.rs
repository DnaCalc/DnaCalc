//! The pictures that COM add-ins give for their ribbon, as a page takes them.

use base64::Engine as _;

/// A `data:` address of the picture file `bytes`, or nothing where a page has no drawing of its kind.
pub(crate) fn address(mut bytes: Vec<u8>) -> Option<String> {
    let kind = match bytes.get(..4)? {
        [b'B', b'M', ..] => {
            with_transparency(&mut bytes);
            "bmp"
        }
        [0x89, b'P', b'N', b'G'] => "png",
        [b'G', b'I', b'F', b'8'] => "gif",
        [0xff, 0xd8, 0xff, _] => "jpeg",
        [0, 0, 1, 0] => "x-icon",
        _ => return None,
    };
    Some(format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// A bitmap of 32 bits a pixel can hold how opaque each pixel is, which the oldest form of its header has no word for:
/// readers then ignore it. This gives it the header that says so, where any pixel uses it.
fn with_transparency(file: &mut Vec<u8>) {
    const FILE: usize = 14;
    const OLD: usize = 40;
    /// BITMAPV4HEADER.
    const NEW: usize = 108;
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let old = number(FILE) == Some(OLD as u32) && file.get(FILE + 14..FILE + 16) == Some(&[32, 0]) && number(FILE + 16) == Some(0);
    let Some(start) = number(10).map(|start| start as usize).filter(|start| old && *start >= FILE + OLD) else { return };
    let Some(pixels) = file.get(start..).filter(|pixels| pixels.chunks_exact(4).any(|pixel| pixel[3] != 0)) else { return };
    let mut header = file[FILE..FILE + OLD].to_vec();
    header[..4].copy_from_slice(&(NEW as u32).to_le_bytes());
    // BI_BITFIELDS, and where red, green, blue and the opacity are.
    header[16..20].copy_from_slice(&3u32.to_le_bytes());
    for mask in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0xff00_0000] {
        header.extend(mask.to_le_bytes());
    }
    // LCS_sRGB; the rest of the header counts only for other color spaces.
    header.extend(0x7352_4742u32.to_le_bytes());
    header.resize(NEW, 0);
    let mut made = file[..FILE].to_vec();
    made[2..6].copy_from_slice(&((FILE + NEW + pixels.len()) as u32).to_le_bytes());
    made[10..14].copy_from_slice(&((FILE + NEW) as u32).to_le_bytes());
    made.extend(header);
    made.extend(pixels);
    *file = made;
}

/// The file of a bitmap of 32 bits a pixel, its lines from the lowest up.
pub(crate) fn bitmap_file(width: i32, height: i32, pixels: &[u8]) -> Vec<u8> {
    let mut file = b"BM".to_vec();
    for word in [54 + pixels.len() as u32, 0, 54, 40, width as u32, height as u32, 1 | 32 << 16, 0, pixels.len() as u32, 0, 0, 0, 0] {
        file.extend(word.to_le_bytes());
    }
    file.extend(pixels);
    file
}

/// The GetHbitmap of .NET mixes light gray into each pixel that is partly see-through, and keeps how opaque it was.
/// This takes the gray out again.
pub(crate) fn without_gray(pixels: &mut [u8]) {
    const GRAY: i32 = 211;
    for pixel in pixels.chunks_exact_mut(4) {
        let opaque = i32::from(pixel[3]);
        for color in &mut pixel[..3] {
            let mixed = i32::from(*color) * 255 - GRAY * (255 - opaque);
            *color = if opaque == 0 { 0 } else { ((mixed + opaque / 2) / opaque).clamp(0, 255) as u8 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels are what Windows gave for the color 200, 100, 50.
    #[test]
    fn the_gray_of_a_net_bitmap_goes() {
        let mut pixels = [0x32, 0x64, 0xc8, 0xff, 0x82, 0x9b, 0xcd, 0x80, 0xab, 0xb7, 0xd0, 0x40, 0xd3, 0xd3, 0xd3, 0];
        without_gray(&mut pixels);
        for (pixel, opaque) in pixels.chunks_exact(4).zip([255, 128, 64]) {
            assert!(pixel.iter().zip([50u8, 100, 200, opaque]).all(|(is, was)| is.abs_diff(was) <= 2), "{pixel:?}");
        }
        assert_eq!(pixels[12..], [0; 4]);
    }

    fn bitmap(pixels: [[u8; 4]; 2]) -> Vec<u8> {
        let mut file = b"BM".to_vec();
        for word in [62u32, 0, 54, 40, 2, 1, 1 | 32 << 16, 0, 8, 0, 0, 0, 0] {
            file.extend(word.to_le_bytes());
        }
        file.extend(pixels.concat());
        file
    }

    #[test]
    fn a_bitmap_keeps_what_is_see_through() {
        let mut clear = bitmap([[1, 2, 3, 0], [4, 5, 6, 128]]);
        with_transparency(&mut clear);
        assert_eq!((clear.len(), clear[10], clear[14], clear[30]), (14 + 108 + 8, 122, 108, 3));
        assert_eq!(clear[clear.len() - 8..], [1, 2, 3, 0, 4, 5, 6, 128]);
        assert_eq!(clear[54..70], [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255]);

        let opaque = bitmap([[1, 2, 3, 0], [4, 5, 6, 0]]);
        let mut same = opaque.clone();
        with_transparency(&mut same);
        assert_eq!(same, opaque);
        assert!(address(opaque).unwrap().starts_with("data:image/bmp;base64,Qk0"));
        assert_eq!(address(b"<svg/>".to_vec()), None);
    }
}
