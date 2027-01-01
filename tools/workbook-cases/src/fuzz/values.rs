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

/// The names under which the values of the cases at `paths` are written: that of the file, and that of its folder for a
/// `scenario.json`, as the engine's cases have it. Two cases of one name are refused, since their values could not be told apart.
pub(crate) fn names(paths: &[String]) -> Result<Vec<String>, String> {
    let mut known = std::collections::BTreeMap::new();
    paths
        .iter()
        .map(|text| {
            let path = std::path::Path::new(text);
            let folder = path.parent().and_then(std::path::Path::file_name).filter(|_| path.file_name().is_some_and(|name| name == "scenario.json"));
            let name = folder.or(path.file_stem()).unwrap_or_default().to_string_lossy().into_owned();
            if name.strip_prefix("made-").is_some_and(|number| number.parse::<u64>().is_ok()) {
                return Err(format!("{text}: {name} is the name of a case that is made here"));
            }
            match known.insert(name.clone(), text) {
                Some(other) => Err(format!("{other} and {text} are both named {name}")),
                None => Ok(name),
            }
        })
        .collect()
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
    /// The comparison of two systems knows a case by its name alone.
    #[test]
    fn no_two_cases_have_one_name() {
        let names = |paths: &[&str]| super::names(&paths.iter().map(|path| (*path).to_owned()).collect::<Vec<_>>());
        assert_eq!(names(&["cases/sales.json", "cases/stock.json", "scenario.json"]).unwrap(), ["sales", "stock", "scenario"]);
        assert_eq!(names(&["engine/sales/scenario.json", "engine/stock/scenario.json"]).unwrap(), ["sales", "stock"]);
        for paths in [["a/sales.json", "b/sales.json"], ["a/sales/scenario.json", "sales.json"], ["sales.json", "sales.json"]] {
            assert!(names(&paths).is_err_and(|why| why.contains(paths[0]) && why.contains(paths[1])), "{paths:?}");
        }
        assert!(names(&["made-0.json"]).is_err());
        assert!(names(&["made-up.json"]).is_ok());
    }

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

    /// What the reviewer of docs/reviews/codex found wrong, by the last value of each cell: the wrong ones agreed with one
    /// another, so no property of the fuzzer shows them.
    #[test]
    fn what_a_reviewer_found_shows_the_right_values() {
        super::super::quiet_panics();
        let number = |n: f64| format!("n:{:016x}", n.to_bits());
        for (text, wanted) in [
            (include_str!("../../cases/reviewed-array-ratios.json"), &[("Grid!B2", 5.0), ("Grid!B3", 4.0), ("Grid!E1", 9.0)][..]),
            (include_str!("../../cases/reviewed-named-span.json"), &[
                ("Grid!A1", 4.0), ("Grid!A2", 34.0), ("Grid!A3", 2.0), ("Grid!B1", 4.0), ("Grid!B2", 34.0), ("Grid!C1", 2.0),
            ]),
            (include_str!("../../cases/reviewed-sheet-case.json"), &[("März!A1", 1.0), ("März!A2", 1.0), ("März!A3", 1.0)]),
            (include_str!("../../cases/reviewed-subtotal-space.json"), &[("S!A3", 2.0)]),
            (include_str!("../../cases/reviewed-growth.json"), &[("S!D1", 3.0)]),
            (include_str!("../../cases/reviewed-sumif-copy.json"), &[("Grid!B3", 11.0), ("Grid!B4", 11.0), ("Grid!G1", 12.0)]),
            (include_str!("../../cases/reviewed-moved-fixed.json"), &[("S!B1", 41.0), ("S!B2", 47.0), ("S!F1", 99.0)]),
            (include_str!("../../cases/reviewed-filter-tilde.json"), &[("Orders!D1", 24.0), ("Orders!E1", 24.0)]),
            (include_str!("../../cases/reviewed-wave-33.json"), &[("Grid!A4", 2.0)]),
            (include_str!("../../cases/reviewed-whole-reentry.json"), &[("Grid!C3", 1_048_576.0)]),
        ] {
            let document = serde_json::from_str(text).expect("a case is JSON");
            let case = super::Case::read(&document).expect("a case");
            let mut out = Vec::new();
            super::write("case", &case, &mut out).expect("a buffer takes everything");
            let out = String::from_utf8(out).expect("text");
            for (place, value) in wanted {
                let place = format!("/{}\t", super::plain(place));
                let last = out.lines().rfind(|line| line.contains(&place));
                assert!(last.is_some_and(|line| line.contains(&format!("\t{} calculated", number(*value)))), "{place} {value}: {last:?}\n{out}");
            }
        }
    }
}
