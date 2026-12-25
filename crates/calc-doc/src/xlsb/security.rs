//! The Windows users who may edit a range without its password: a security descriptor, in bytes in a binary workbook
//! (MS-DTYP 2.4.6) and in the text of the security descriptor definition language (2.5.1) in an XML one.
//!
//! Only what such a range uses is known: an owner, a group and a list that allows or denies. Anything else gives `None`,
//! so that nobody is let in or shut out by a guess.
use super::records::Cursor;

/// SE_SELF_RELATIVE and SE_DACL_PRESENT of the control field.
const SELF_RELATIVE: u16 = 0x8000;
const LIST_PRESENT: u16 = 0x0004;
/// The letters for the list's own flags: protected, inheritance required, inherited.
const LIST_FLAGS: [(&str, u16); 3] = [("P", 0x1000), ("AR", 0x0100), ("AI", 0x0400)];
const ENTRY_FLAGS: [(&str, u8); 5] = [("OI", 1), ("CI", 2), ("NP", 4), ("IO", 8), ("ID", 16)];
const RIGHTS: [(&str, u32); 17] = [
    ("CC", 0x1),
    ("DC", 0x2),
    ("LC", 0x4),
    ("SW", 0x8),
    ("RP", 0x10),
    ("WP", 0x20),
    ("DT", 0x40),
    ("LO", 0x80),
    ("CR", 0x100),
    ("SD", 0x1_0000),
    ("RC", 0x2_0000),
    ("WD", 0x4_0000),
    ("WO", 0x8_0000),
    ("GA", 0x1000_0000),
    ("GX", 0x2000_0000),
    ("GW", 0x4000_0000),
    ("GR", 0x8000_0000),
];
/// The well-known accounts whose letters don't depend on a domain.
const ACCOUNTS: [(&str, &str); 17] = [
    ("WD", "S-1-1-0"),
    ("CO", "S-1-3-0"),
    ("CG", "S-1-3-1"),
    ("OW", "S-1-3-4"),
    ("NU", "S-1-5-2"),
    ("IU", "S-1-5-4"),
    ("SU", "S-1-5-6"),
    ("AN", "S-1-5-7"),
    ("PS", "S-1-5-10"),
    ("AU", "S-1-5-11"),
    ("SY", "S-1-5-18"),
    ("LS", "S-1-5-19"),
    ("NS", "S-1-5-20"),
    ("BA", "S-1-5-32-544"),
    ("BU", "S-1-5-32-545"),
    ("BG", "S-1-5-32-546"),
    ("PU", "S-1-5-32-547"),
];

const WHAT: &str = "a security descriptor";

fn account_text(bytes: &[u8]) -> Option<String> {
    let mut c = Cursor::new(bytes);
    let (revision, count) = (c.u8(WHAT).ok()?, c.u8(WHAT).ok()?);
    if revision != 1 || count > 15 {
        return None;
    }
    let authority = c.bytes(6, WHAT).ok()?.iter().fold(0u64, |all, byte| all << 8 | u64::from(*byte));
    let mut out = format!("S-1-{authority}");
    for _ in 0..count {
        out += &format!("-{}", c.u32(WHAT).ok()?);
    }
    let letters = ACCOUNTS.iter().find(|(_, account)| *account == out);
    Some(letters.map_or(out, |(letters, _)| (*letters).to_owned()))
}

fn account_bytes(text: &str) -> Option<Vec<u8>> {
    let known = ACCOUNTS.iter().find(|(letters, _)| *letters == text).map(|(_, account)| *account);
    let mut numbers = known.unwrap_or(text).strip_prefix("S-1-")?.split('-');
    let authority: u64 = numbers.next()?.parse().ok().filter(|number| *number < 1 << 48)?;
    let parts: Vec<u32> = numbers.map(|part| part.parse().ok()).collect::<Option<_>>()?;
    let mut out = vec![1, u8::try_from(parts.len()).ok().filter(|count| *count <= 15)?];
    out.extend_from_slice(&authority.to_be_bytes()[2..]);
    out.extend(parts.iter().flat_map(|part| part.to_le_bytes()));
    Some(out)
}

/// The text of a security descriptor's bytes.
pub(super) fn to_text(bytes: &[u8]) -> Option<String> {
    let mut c = Cursor::new(bytes);
    if c.u8(WHAT).ok()? != 1 {
        return None;
    }
    c.skip(1, WHAT).ok()?;
    let control = c.u16(WHAT).ok()?;
    let mut offset = || c.u32(WHAT).ok().map(|at| at as usize);
    let (owner, group, audit, list) = (offset()?, offset()?, offset()?, offset()?);
    if control & SELF_RELATIVE == 0 || audit != 0 {
        return None;
    }
    let mut out = String::new();
    for (letter, at) in [("O:", owner), ("G:", group)] {
        if at != 0 {
            out += letter;
            out += &account_text(bytes.get(at..)?)?;
        }
    }
    if control & LIST_PRESENT == 0 {
        return Some(out);
    }
    // A list that is present and null lets everyone in, which has no text here.
    let mut c = Cursor::new(bytes.get(list..).filter(|_| list != 0)?);
    c.skip(4, WHAT).ok()?;
    let count = c.u16(WHAT).ok()?;
    c.skip(2, WHAT).ok()?;
    out += "D:";
    LIST_FLAGS.iter().filter(|(_, bit)| control & bit != 0).for_each(|(letters, _)| out += letters);
    for _ in 0..count {
        let kind = match c.u8(WHAT).ok()? {
            0 => "A",
            1 => "D",
            _ => return None,
        };
        let flags = c.u8(WHAT).ok()?;
        let size = usize::from(c.u16(WHAT).ok()?);
        let rights = c.u32(WHAT).ok()?;
        let account = account_text(c.bytes(size.checked_sub(8)?, WHAT).ok()?)?;
        if flags & !31 != 0 {
            return None;
        }
        let own: String = ENTRY_FLAGS.iter().filter(|(_, bit)| flags & bit != 0).map(|(letters, _)| *letters).collect();
        let named = RIGHTS.iter().fold(0, |all, (_, bit)| all | bit);
        let rights = if rights == 0 || rights & !named != 0 {
            format!("0x{rights:x}")
        } else {
            RIGHTS.iter().filter(|(_, bit)| rights & bit != 0).map(|(letters, _)| *letters).collect()
        };
        out += &format!("({kind};{own};{rights};;;{account})");
    }
    Some(out)
}

/// The number of `text`'s two letters each, by `names`.
fn letters<T: Copy + std::ops::BitOr<Output = T> + Default>(text: &str, names: &[(&str, T)]) -> Option<T> {
    let pairs = (0..text.len()).step_by(2).map(|at| text.get(at..at + 2));
    pairs.into_iter().try_fold(T::default(), |all, pair| {
        let pair = pair?;
        names.iter().find(|(name, _)| *name == pair).map(|(_, bit)| all | *bit)
    })
}

/// The bytes of a security descriptor's text: the list, the owner and the group in turn, as Excel lays them out, each
/// named by its offset.
pub(super) fn from_text(text: &str) -> Option<Vec<u8>> {
    let mut rest = text.trim();
    let (mut accounts, mut list, mut control) = ([None, None], Vec::new(), SELF_RELATIVE);
    for (slot, letter) in ["O:", "G:"].iter().enumerate() {
        let Some(after) = rest.strip_prefix(letter) else { continue };
        // The next letter with a colon ends an account.
        let end = ["O:", "G:", "D:", "S:"].iter().filter_map(|next| after.find(next)).min().unwrap_or(after.len());
        accounts[slot] = Some(account_bytes(&after[..end])?);
        rest = &after[end..];
    }
    if let Some(after) = rest.strip_prefix("D:") {
        let start = after.find('(').unwrap_or(after.len());
        let mut flags = &after[..start];
        control |= LIST_PRESENT;
        while !flags.is_empty() {
            let (name, bit) = LIST_FLAGS.iter().find(|(name, _)| flags.starts_with(name))?;
            control |= bit;
            flags = &flags[name.len()..];
        }
        let (mut entries, mut count) = (Vec::new(), 0u16);
        rest = &after[start..];
        while let Some(entry) = rest.strip_prefix('(') {
            let (entry, after) = entry.split_once(')')?;
            rest = after;
            let fields: Vec<&str> = entry.split(';').collect();
            let [kind, own, rights, "", "", account] = fields[..] else { return None };
            let kind = match kind {
                "A" => 0,
                "D" => 1,
                _ => return None,
            };
            let rights = match rights.strip_prefix("0x") {
                Some(number) => u32::from_str_radix(number, 16).ok()?,
                None => letters(rights, &RIGHTS)?,
            };
            let account = account_bytes(account)?;
            entries.extend([kind, letters(own, &ENTRY_FLAGS)?]);
            entries.extend((8 + account.len() as u16).to_le_bytes());
            entries.extend(rights.to_le_bytes());
            entries.extend(account);
            count += 1;
        }
        list.extend([2, 0]);
        list.extend(u16::try_from(8 + entries.len()).ok()?.to_le_bytes());
        list.extend(count.to_le_bytes());
        list.extend([0, 0]);
        list.extend(entries);
    }
    if !rest.is_empty() {
        return None;
    }
    let (mut parts, mut offsets) = (list, [0u32; 4]);
    if !parts.is_empty() {
        offsets[3] = 20;
    }
    for (slot, account) in accounts.into_iter().enumerate() {
        if let Some(account) = account {
            offsets[slot] = 20 + parts.len() as u32;
            parts.extend(account);
        }
    }
    let mut out = vec![1, 0];
    out.extend(control.to_le_bytes());
    out.extend(offsets.iter().flat_map(|at| at.to_le_bytes()));
    out.extend(parts);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_bytes_say_the_same() {
        for text in [
            "O:WDG:WDD:(A;;CC;;;WD)",
            "O:S-1-5-21-1-2-3-1001G:BAD:P(D;;CC;;;S-1-5-21-1-2-3-1002)(A;OICI;0x200;;;AU)",
            "D:",
        ] {
            let bytes = from_text(text).unwrap();
            assert_eq!(to_text(&bytes).as_deref(), Some(text));
        }
        for unknown in ["O:DAG:WD", "D:(OA;;CC;;;WD)", "D:(A;;CC;;;WD", "O:WDS:(AU;;CC;;;WD)"] {
            assert_eq!(from_text(unknown), None, "{unknown}");
        }
        // The first one as Excel writes it for a range that Everyone may edit.
        let everyone = [1u8, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        let mut expected = vec![1u8, 0, 4, 0x80, 48, 0, 0, 0, 60, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, 0];
        expected.extend([2u8, 0, 28, 0, 1, 0, 0, 0, 0, 0, 20, 0, 1, 0, 0, 0]);
        (0..3).for_each(|_| expected.extend(everyone));
        assert_eq!(from_text("O:WDG:WDD:(A;;CC;;;WD)").unwrap(), expected);
    }
}
