//! A new file as the old one and what is different: after Colin Percival's bsdiff, whose added bytes are the differences
//! of two alike stretches and so are nearly all zero. The result is the new file byte for byte, its signature included.
//!
//! `dna-patch 1\n`, then as little-endian 64-bit numbers the sizes of the old file, the new file, the packed steps and
//! the packed differences; then three Brotli streams: the steps, the differences and the bytes that are only in the new
//! file. A step is three varints: how many bytes are the old file's plus a difference, how many are new, and how far
//! the place in the old file then moves.
//!
//! Nothing here is trusted: every size is checked against the sizes the release's list gives, and the finished file
//! against its SHA-256.
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 12] = b"dna-patch 1\n";
const HEAD: usize = 12 + 4 * 8;
const PART: usize = 64 * 1024;

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("the patch is damaged: {why}"))
}

fn number(input: &mut impl Read) -> io::Result<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let mut byte = [0];
        input.read_exact(&mut byte)?;
        value |= u64::from(byte[0] & 0x7f).checked_shl(shift).unwrap_or(0);
        if byte[0] & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(bad("a number without an end"))
}

/// Writes the new file of `size` bytes, made of `old` and `patch`.
pub fn apply(old: &mut (impl Read + Seek), patch: &[u8], size: u64, new: &mut impl Write) -> io::Result<()> {
    let head = patch.get(..HEAD).filter(|head| head.starts_with(MAGIC)).ok_or_else(|| bad("it is not a patch"))?;
    let at = |n: usize| u64::from_le_bytes(head[12 + n * 8..20 + n * 8].try_into().unwrap_or_default());
    let old_size = old.seek(SeekFrom::End(0))?;
    if at(0) != old_size || at(1) != size {
        return Err(bad("it is for other files"));
    }
    let rest = &patch[HEAD..];
    let cut = |bytes: &'_ [u8], at: u64| usize::try_from(at).ok().filter(|at| *at <= bytes.len());
    let (steps, rest) = rest.split_at(cut(rest, at(2)).ok_or_else(|| bad("it ends too early"))?);
    let (differences, extra) = rest.split_at(cut(rest, at(3)).ok_or_else(|| bad("it ends too early"))?);
    let unpack = |packed| brotli_decompressor::Decompressor::new(packed, PART);
    let (mut steps, mut differences, mut extra) = (BufReader::new(unpack(steps)), unpack(differences), unpack(extra));

    let (mut written, mut place) = (0u64, 0u64);
    let (mut alike, mut change) = (vec![0u8; PART], vec![0u8; PART]);
    while written < size {
        let (same, fresh, jump) = (number(&mut steps)?, number(&mut steps)?, number(&mut steps)?);
        let end = written.checked_add(same).and_then(|at| at.checked_add(fresh)).filter(|end| *end <= size);
        if end.is_none() || place.checked_add(same).is_none_or(|at| at > old_size) {
            return Err(bad("a step leaves the files"));
        }
        old.seek(SeekFrom::Start(place))?;
        let mut left = same;
        while left > 0 {
            let part = left.min(PART as u64) as usize;
            old.read_exact(&mut alike[..part])?;
            differences.read_exact(&mut change[..part])?;
            for (byte, change) in alike[..part].iter_mut().zip(&change[..part]) {
                *byte = byte.wrapping_add(*change);
            }
            new.write_all(&alike[..part])?;
            left -= part as u64;
        }
        if io::copy(&mut (&mut extra).take(fresh), new)? != fresh {
            return Err(bad("it ends too early"));
        }
        written += same + fresh;
        // Zigzag: the sign is in the lowest bit.
        let moved = (jump >> 1) as i64 ^ -((jump & 1) as i64);
        place = (place + same).checked_add_signed(moved).filter(|at| *at <= old_size).ok_or_else(|| bad("a step leaves the files"))?;
    }
    Ok(())
}

/// Unpacks a whole file of `size` bytes.
pub fn unpack(packed: &[u8], size: u64, new: &mut impl Write) -> io::Result<()> {
    let unpacked = brotli_decompressor::Decompressor::new(packed, PART);
    // One byte more than wanted, so that a file that is too long is seen without unpacking all of it.
    match io::copy(&mut unpacked.take(size.saturating_add(1)), new)? {
        all if all == size => Ok(()),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "the packed file has another size")),
    }
}

#[cfg(feature = "make")]
pub use make::{make, pack};

#[cfg(feature = "make")]
mod make {
    use super::MAGIC;
    use std::io::{self, Write};

    /// How hard Brotli works, from 0 to 11, and the size of its window (2 to the 24th).
    const EFFORT: u32 = 9;
    const WINDOW: u32 = 24;

    /// A whole file, packed for a reader that has no fitting old one.
    pub fn pack(bytes: &[u8]) -> io::Result<Vec<u8>> {
        pack_with(bytes, EFFORT)
    }

    fn pack_with(bytes: &[u8], effort: u32) -> io::Result<Vec<u8>> {
        let mut writer = brotli::CompressorWriter::new(Vec::new(), 1 << 16, effort, WINDOW);
        writer.write_all(bytes)?;
        writer.flush()?;
        Ok(writer.into_inner())
    }

    fn number(out: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    /// The bytes that start a match, and the steps in the old file at which one can be found.
    const KEY: usize = 8;
    const STEP: usize = 2;

    /// Where stretches of the old file are, by their first bytes: the last few places for each.
    struct Places<'a> {
        old: &'a [u8],
        table: Vec<[u32; 2]>,
        shift: u32,
    }

    impl<'a> Places<'a> {
        fn new(old: &'a [u8]) -> io::Result<Self> {
            if u32::try_from(old.len()).is_err() {
                return Err(io::Error::other("a file over 4 GB has no patch"));
            }
            let bits = (old.len() / STEP).max(1024).next_power_of_two().ilog2();
            let mut places = Self { old, table: vec![[u32::MAX; 2]; 1 << bits], shift: 64 - bits };
            for at in (0..old.len().saturating_sub(KEY)).step_by(STEP) {
                let slot = places.slot(&old[at..]);
                let kept = &mut places.table[slot];
                *kept = [at as u32, kept[0]];
            }
            Ok(places)
        }

        fn slot(&self, bytes: &[u8]) -> usize {
            let key = u64::from_le_bytes(bytes[..KEY].try_into().unwrap_or_default());
            (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> self.shift) as usize
        }

        /// The longest stretch known to begin as `new` does: its place and its length.
        fn longest(&self, new: &[u8]) -> (usize, usize) {
            if new.len() < KEY {
                return (0, 0);
            }
            let places = self.table[self.slot(new)].into_iter().filter(|at| *at != u32::MAX).map(|at| at as usize);
            places.map(|at| (at, alike(&self.old[at..], new))).max_by_key(|(_, length)| *length).unwrap_or((0, 0))
        }
    }

    /// How many first bytes are the same.
    fn alike(one: &[u8], other: &[u8]) -> usize {
        let whole = one.chunks_exact(8).zip(other.chunks_exact(8)).take_while(|(one, other)| one == other).count() * 8;
        whole + one[whole..].iter().zip(&other[whole..]).take_while(|(one, other)| one == other).count()
    }

    /// The patch that makes `new` of `old`.
    pub fn make(old: &[u8], new: &[u8]) -> io::Result<Vec<u8>> {
        let places = Places::new(old)?;
        let same = |scan: usize, shift: isize| {
            scan.checked_add_signed(shift).and_then(|at| old.get(at)).is_some_and(|byte| *byte == new[scan])
        };
        let (mut steps, mut differences, mut extra) = (Vec::new(), Vec::new(), Vec::new());
        // The place and shift of the stretch being continued, and of the match that may end it.
        let (mut last_new, mut last_old, mut shift) = (0usize, 0usize, 0isize);
        let (mut scan, mut length) = (0usize, 0usize);
        while scan < new.len() {
            // How many bytes of the match the current stretch has right as well.
            let mut score = 0usize;
            scan += length;
            let mut scored = scan;
            let mut place = 0;
            length = 0;
            while scan < new.len() {
                // While the current stretch is simply right there is nothing better to look for.
                let along = scan.checked_add_signed(shift).and_then(|at| old.get(at..)).map_or(0, |old| alike(old, &new[scan..]));
                if along >= 4 * KEY {
                    (length, score) = (along, along);
                    break;
                }
                (place, length) = places.longest(&new[scan..]);
                while scored < scan + length {
                    score += usize::from(same(scored, shift));
                    scored += 1;
                }
                if length == score && length != 0 || length > score + 8 {
                    break;
                }
                if scored > scan {
                    score -= usize::from(same(scan, shift));
                } else {
                    scored = scan + 1;
                }
                scan += 1;
            }
            if length == score && scan < new.len() {
                continue;
            }
            // The current stretch goes on for as long as it is right more often than not.
            let (mut best, mut forward, mut right) = (0isize, 0usize, 0isize);
            for at in 0..(scan - last_new).min(old.len() - last_old) {
                right += isize::from(old[last_old + at] == new[last_new + at]) * 2 - 1;
                if right > best {
                    (best, forward) = (right, at + 1);
                }
            }
            // So does the new one, backwards from the match.
            let mut backward = 0usize;
            if scan < new.len() {
                let (mut best, mut right) = (0isize, 0isize);
                for at in 1..=(scan - last_new).min(place) {
                    right += isize::from(old[place - at] == new[scan - at]) * 2 - 1;
                    if right > best {
                        (best, backward) = (right, at);
                    }
                }
            }
            // Where both claim bytes, each gets those it has right.
            if last_new + forward > scan - backward {
                let overlap = last_new + forward - (scan - backward);
                let (mut best, mut cut, mut right) = (0isize, 0usize, 0isize);
                for at in 0..overlap {
                    right += isize::from(new[last_new + forward - overlap + at] == old[last_old + forward - overlap + at]);
                    right -= isize::from(new[scan - backward + at] == old[place - backward + at]);
                    if right > best {
                        (best, cut) = (right, at + 1);
                    }
                }
                forward -= overlap - cut;
                backward -= cut;
            }
            differences.extend((0..forward).map(|at| new[last_new + at].wrapping_sub(old[last_old + at])));
            let fresh = last_new + forward..scan - backward;
            extra.extend_from_slice(&new[fresh.clone()]);
            let next = if scan < new.len() { place - backward } else { last_old + forward };
            number(&mut steps, forward as u64);
            number(&mut steps, fresh.len() as u64);
            let moved = next as i64 - (last_old + forward) as i64;
            number(&mut steps, (moved << 1 ^ moved >> 63) as u64);
            (last_new, last_old, shift) = (scan - backward, next, place as isize - scan as isize);
        }
        let (steps, differences, extra) = std::thread::scope(|threads| {
            let differences = threads.spawn(|| pack_with(&differences, EFFORT));
            let extra = threads.spawn(|| pack_with(&extra, EFFORT));
            let gone = || io::Error::other("a packing thread ended");
            Ok::<_, io::Error>((pack_with(&steps, EFFORT)?, differences.join().map_err(|_| gone())??, extra.join().map_err(|_| gone())??))
        })?;
        let mut patch = MAGIC.to_vec();
        for size in [old.len(), new.len(), steps.len(), differences.len()] {
            patch.extend((size as u64).to_le_bytes());
        }
        patch.extend(steps.into_iter().chain(differences).chain(extra));
        Ok(patch)
    }
}
