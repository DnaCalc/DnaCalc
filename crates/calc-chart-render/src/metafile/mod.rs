//! Windows metafiles (EMF and WMF, MS-EMF and MS-WMF) as SVG: the pictures of old equations and other embedded
//! objects (dc-zjsg.11). A metafile is a list of drawing calls; [`emf`] and [`wmf`] read them and [`canvas`] draws them.
//!
//! The bytes come from strangers' files, so every read is checked, and what a picture may cost has limits ([`Limits`]).
//! A picture with a call that isn't drawn here, or over a limit, gives `None` and keeps its label: it is never shown
//! with a part missing. Calls behind a damaged place are left out, as Windows does.

mod bitmap;
mod canvas;
mod emf;
mod symbol;
#[cfg(test)]
mod tests;
mod wmf;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// The most one picture may cost.
struct Limits;

impl Limits {
    /// The file. Office's own pictures of a page of pixels stay under 20 MB.
    const BYTES: usize = 32 << 20;
    const RECORDS: usize = 250_000;
    /// Pixels of all its bitmaps together.
    const PIXELS: usize = 1 << 24;
    /// The drawing that comes out.
    const DRAWING: usize = 12 << 20;
    /// Pens, brushes and fonts held at a time.
    const OBJECTS: usize = 65_536;
    /// Saved states, and clips within clips.
    const DEPTH: usize = 64;
}

/// Why a picture is not drawn: a call outside of what is drawn here, or a limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NotDrawn;

type Drawn<T = ()> = Result<T, NotDrawn>;

/// `bytes` as an SVG that fills whatever box it is put in, `None` when it holds nothing that is drawn here.
pub(crate) fn svg(bytes: &[u8]) -> Option<Arc<str>> {
    // A page asks for a sheet's pictures at every change, so the last ones are kept.
    type Kept = VecDeque<(u64, usize, Option<Arc<str>>)>;
    static KEPT: Mutex<Kept> = Mutex::new(VecDeque::new());
    const MOST_KEPT: usize = 128;
    const MOST_BYTES: usize = 24 << 20;
    if bytes.len() > Limits::BYTES {
        return None;
    }
    let key = {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hasher);
        hasher.finish()
    };
    let lock = || KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, _, found)) = lock().iter().find(|(own, size, _)| *own == key && *size == bytes.len()) {
        return found.clone();
    }
    let drawn: Option<Arc<str>> = convert(bytes).map(Into::into);
    let mut kept = lock();
    kept.push_back((key, bytes.len(), drawn.clone()));
    let size = |kept: &Kept| kept.iter().map(|(_, _, svg)| svg.as_ref().map_or(0, |svg| svg.len())).sum::<usize>();
    while kept.len() > MOST_KEPT || kept.len() > 1 && size(&kept) > MOST_BYTES {
        kept.pop_front();
    }
    drawn
}

fn convert(bytes: &[u8]) -> Option<String> {
    let canvas = if bytes.get(40..44) == Some(b" EMF") { emf::draw(bytes) } else { wmf::draw(bytes) };
    canvas.ok()?.finish()
}

/// Little-endian numbers of a record. One past its end is `None`.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn array<const N: usize>(self, at: usize) -> Option<[u8; N]> {
        self.0.get(at..at.checked_add(N)?)?.try_into().ok()
    }
    fn u16(self, at: usize) -> Option<u16> {
        self.array(at).map(u16::from_le_bytes)
    }
    fn i16(self, at: usize) -> Option<f64> {
        self.array(at).map(|b| f64::from(i16::from_le_bytes(b)))
    }
    fn u32(self, at: usize) -> Option<u32> {
        self.array(at).map(u32::from_le_bytes)
    }
    fn size(self, at: usize) -> Option<usize> {
        self.u32(at).and_then(|size| usize::try_from(size).ok())
    }
    fn i32(self, at: usize) -> Option<f64> {
        self.array(at).map(|b| f64::from(i32::from_le_bytes(b)))
    }
    fn f32(self, at: usize) -> Option<f64> {
        self.array(at).map(|b| f64::from(f32::from_le_bytes(b))).filter(|value| value.is_finite())
    }
    /// The `count` bytes from `at` on.
    fn part(self, at: usize, count: usize) -> Option<&'a [u8]> {
        self.0.get(at..at.checked_add(count)?)
    }
    fn from(self, at: usize) -> Option<&'a [u8]> {
        self.0.get(at..)
    }
}
