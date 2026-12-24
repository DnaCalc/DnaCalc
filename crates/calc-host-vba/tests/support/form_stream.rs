//! Authors a UserForm designer `f` stream (MS-OFORMS 2.2.10 `FormControl` with `FormSiteData`)
//! for tests: a synthetic control, never an Excel observation. Only what the reader needs is
//! written: the form's font and each site's name, with optional IDs and flags for nested controls.
#![allow(dead_code)]

/// How the form's font is stored (`FormStreamData.GuidAndFont`).
#[derive(Clone, Copy)]
pub enum Font {
    None,
    TextProps,
    StdFont,
}

pub fn form_stream(names: &[(&str, bool)], font: Font) -> Vec<u8> {
    let sites: Vec<_> = names
        .iter()
        .map(|&(name, compressed)| (name, compressed, None))
        .collect();
    form_stream_with_site_data(&sites, font)
}

/// A site's optional ID and SITE_FLAG follow its NameData field.
pub fn form_stream_with_site_data(sites: &[(&str, bool, Option<(u32, u32)>)], font: Font) -> Vec<u8> {
    let mut out = vec![0, 4];
    // FormControl: PropMask (fFont), DataBlock (Font marker 0xFFFF, padded to 4).
    let (mask, data): (u32, &[u8]) = match font {
        Font::None => (0, &[]),
        _ => (1 << 20, &[0xFF, 0xFF, 0, 0]),
    };
    let cb_form = (4 + data.len()) as u16;
    out.extend(cb_form.to_le_bytes());
    out.extend(mask.to_le_bytes());
    out.extend(data);
    match font {
        Font::None => {}
        Font::TextProps => {
            out.extend([0x20, 0x09, 0xC2, 0xAF, 0x4E, 0xDA, 0xCE, 0x11, 0xB9, 0x43, 0, 0xAA, 0, 0x68, 0x87, 0xB4]);
            // TextProps: minor 0, major 2, cb 8, PropMask (fFontHeight), DataBlock (FontHeight).
            out.extend([0, 2, 8, 0, 4, 0, 0, 0, 0xB8, 0x0B, 0, 0]);
        }
        Font::StdFont => {
            out.extend([0x03, 0x52, 0xE3, 0x0B, 0x91, 0x8F, 0xCE, 0x11, 0x9D, 0xE3, 0, 0xAA, 0, 0x4B, 0xB8, 0x51]);
            // StdFont: version 1, charset, flags, weight, height, face length, face.
            out.extend([1, 0, 0, 0, 0x90, 1, 0x10, 0x27, 0, 0, 5]);
            out.extend(b"Arial");
        }
    }
    // FormSiteData: no class table entries, then the site count and byte count.
    out.extend(0u16.to_le_bytes());
    out.extend((sites.len() as u32).to_le_bytes());
    let mut site_data = Vec::new();
    // SiteDepthsAndTypes: depth 0, a single control of site type 1 (ST_Ole) each.
    for _ in sites {
        site_data.extend([0u8, 1]);
    }
    while site_data.len() % 4 != 0 {
        site_data.push(0);
    }
    for (name, compressed, properties) in sites {
        let mut bytes: Vec<u8> = if *compressed {
            name.bytes().collect()
        } else {
            name.encode_utf16().flat_map(u16::to_le_bytes).collect()
        };
        let name_data = bytes.len() as u32 | if *compressed { 0x8000_0000 } else { 0 };
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let extra = if properties.is_some() { 8 } else { 0 };
        let mask: u32 = if properties.is_some() { 1 | (1 << 2) | (1 << 4) } else { 1 };
        site_data.extend(0u16.to_le_bytes()); // Version
        site_data.extend(((8 + extra + bytes.len()) as u16).to_le_bytes()); // cbSite
        site_data.extend(mask.to_le_bytes());
        site_data.extend(name_data.to_le_bytes());
        if let Some((id, flags)) = properties {
            site_data.extend(id.to_le_bytes());
            site_data.extend(flags.to_le_bytes());
        }
        site_data.extend(bytes);
    }
    out.extend((site_data.len() as u32).to_le_bytes());
    out.extend(site_data);
    out
}
