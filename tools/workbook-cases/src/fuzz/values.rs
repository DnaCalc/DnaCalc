//! What made cases show, as text that two machines can compare (docs/maintenance/EVERY_SYSTEM.md). The same seed makes the
//! same cases everywhere, so every line must be the same on Windows, Linux and the Mac.

use super::case::Case;
use super::make::{arms, make};
use super::properties::guarded;
use super::run::{Way, open_as_saved, run, state_of};
use crate::scenario::{DnaBook, Drive, cell_name, send};
use calc_doc::{SaveFormat, SavePolicy};
use calc_host::SkinIntent;
use calc_verdict::sha256_hex;
use smart_fuzz::Rng;
use std::collections::BTreeMap;
use std::io::Write;

fn plain(text: &str) -> String {
    text.escape_debug().to_string()
}

type Shown = BTreeMap<(String, (u32, u32)), String>;

/// What each cell shows: its value to the last bit, where that comes from, its formula and the range it spills over.
fn shown(book: &DnaBook) -> Shown {
    let mut shown = Shown::new();
    for sheet in &book.sheets {
        for (at, cell) in &sheet.cells {
            let text = format!(
                "{} {} {} {}",
                cell.value.as_deref().unwrap_or("-"),
                cell.standing.label(),
                cell.formula.as_deref().unwrap_or("-"),
                cell.spill.as_deref().unwrap_or("-")
            );
            shown.insert((plain(&sheet.name), *at), plain(&text));
        }
    }
    shown
}

/// Runs `case` and writes `<name>/<state>/<sheet>!<cell>` with what the cell shows, once for each state in which that changed,
/// then what was refused, and the digest of the file it saves.
fn write(name: &str, case: &Case, out: &mut impl Write) -> std::io::Result<()> {
    let ran = guarded(|| {
        let mut ran = run(case, Way::default())?;
        let mut saved = Vec::new();
        ran.session.save(&SavePolicy::default(), &mut saved).map_err(|why| format!("the save failed: {why}"))?;
        Ok((ran.states, ran.refused_entries, sha256_hex(&saved)))
    });
    let (states, refused, saved) = match ran {
        Ok(ran) => ran,
        Err(failure) => return writeln!(out, "{name}/ends\t{}", plain(&failure.detail)),
    };
    for (place, why) in refused {
        writeln!(out, "{name}/entry/{}\t{}", plain(&place), plain(&why))?;
    }
    let mut before = Shown::new();
    for (index, state) in states.iter().enumerate() {
        let now = shown(&state.book);
        for ((sheet, at), text) in &now {
            if before.get(&(sheet.clone(), *at)) != Some(text) {
                writeln!(out, "{name}/{index}/{sheet}!{}\t{text}", cell_name(*at))?;
            }
        }
        for (sheet, at) in before.keys().filter(|place| !now.contains_key(*place)) {
            writeln!(out, "{name}/{index}/{sheet}!{}\tgone", cell_name(*at))?;
        }
        if let Some(why) = state.refused.as_ref().or(state.trouble.as_ref()) {
            writeln!(out, "{name}/{index}\t{}", plain(why))?;
        }
        before = now;
    }
    writeln!(out, "{name}/saved\t{saved}")
}

/// The marker of a workbook that is about to be opened: whoever reads the file of a process that ended knows where.
const BEGUN: &str = "begun";

/// Opens a workbook, calculates it, and writes what every cell shows and the digests of the files it saves.
fn book(name: &str, bytes: Vec<u8>, out: &mut impl Write) -> std::io::Result<()> {
    let ran = guarded(|| {
        let mut session = open_as_saved(bytes)?;
        session.set_random_seed(1);
        let mut drive = Drive::default();
        send(&mut session, SkinIntent::Recalculate, &mut drive)?;
        let state = state_of(&session, drive, None)?;
        let mut saved = Vec::new();
        for (ending, format) in [("xml", SaveFormat::Xml), ("xlsb", SaveFormat::Xlsb)] {
            let mut file = Vec::new();
            let policy = SavePolicy { format, ..SavePolicy::default() };
            let what = match session.save_copy(&policy, &mut file) {
                Ok(_) => sha256_hex(&file),
                Err(why) => plain(&why.to_string()),
            };
            saved.push((ending, what));
        }
        Ok((shown(&state.book), state.trouble, saved))
    });
    match ran {
        Err(failure) => writeln!(out, "{name}/ends\t{}", plain(&failure.detail)),
        Ok((cells, trouble, saved)) => {
            for ((sheet, at), text) in &cells {
                writeln!(out, "{name}/{sheet}!{}\t{text}", cell_name(*at))?;
            }
            if let Some(why) = trouble {
                writeln!(out, "{name}\t{}", plain(&why))?;
            }
            for (ending, what) in saved {
                writeln!(out, "{name}/saved as {ending}\t{what}")?;
            }
            Ok(())
        }
    }
}

/// The workbooks of `list` from number `from` on. A workbook that ends the process has only its marker in the file.
pub(crate) fn books(list: &[&str], from: usize, out: &mut impl Write) -> std::io::Result<()> {
    for path in list.iter().skip(from) {
        writeln!(out, "{path}/{BEGUN}\t-")?;
        out.flush()?;
        book(path, std::fs::read(path)?, out)?;
    }
    out.flush()
}

/// The `kept` cases, then `count` made ones. Each is made from the seed and its number alone.
pub(crate) fn all(kept: &[(String, Case)], seed: u64, count: u64, out: &mut impl Write) -> std::io::Result<()> {
    for (name, case) in kept {
        write(name, case, out)?;
    }
    let arms = arms();
    for number in 0..count {
        let mut rng = Rng::tagged(seed, &format!("values/{number}"));
        let held = (!kept.is_empty()).then(|| (&kept[rng.below(kept.len())].1, &kept[rng.below(kept.len())].1));
        let arm = &arms[number as usize % arms.len()];
        write(&format!("made-{number}"), &make(arm, held, &mut rng), out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Native-only: it runs whole sessions, as the fuzzer does.
    #[test]
    fn the_same_seed_shows_the_same() {
        super::super::quiet_panics();
        let show = || {
            let mut out = Vec::new();
            super::all(&[], 7, 40, &mut out).expect("a buffer takes everything");
            String::from_utf8(out).expect("text")
        };
        let first = show();
        assert!(first.lines().filter(|line| line.contains("/saved\t")).count() > 30, "{first}");
        assert_eq!(first, show());
    }
}
