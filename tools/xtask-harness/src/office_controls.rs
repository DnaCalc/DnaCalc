//! `cargo xtask office-controls`: Excel's built-in controls, from the list Microsoft publishes (UI_PLAN U2.01,
//! dc-xsjc1).
//!
//! `--from <excelcontrols.xlsx>` reads the workbook of one update channel from
//! <https://github.com/OfficeDev/office-fluent-ui-command-identifiers> (MIT licence) and `--write`s
//! `apps/dna-skin-runtime/data/excel-365.controls.tsv`. The list gives each control's `idMso`, its kind, its
//! control number and the tab, group and menu it is in, in ribbon order. It has no captions, key tips or
//! visibility: those are observed in Excel (`tools/excel-ribbon-capture`), and `--capture <folder>` reads them
//! from what that script wrote ([`capture`]). Each source writes its own columns and keeps the other's.
//!
//! Neither the workbook nor the capture is committed. Without a source the command checks the committed list.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use calc_doc::model::CellInput;

#[path = "office_controls/capture.rs"]
mod capture;

pub const USAGE: &str = "usage: cargo xtask office-controls [--from <excelcontrols.xlsx> | --capture <folder>] [--write]";
const LIST: &str = "apps/dna-skin-runtime/data/excel-365.controls.tsv";
/// The columns that come from Microsoft's list, and after them those observed in Excel.
const PUBLISHED: usize = 5;
const OBSERVED: usize = 3;
const COLUMNS: [&str; 8] = [
    "Control Name",
    "Control Type",
    "Tab Set",
    "Tab",
    "Group/Context Menu Name",
    "Parent Control",
    "Secondary Parent Control",
    "Policy ID",
];

pub fn run(args: &[String]) -> ExitCode {
    let committed = || fs::read_to_string(LIST).map_err(|error| format!("{LIST}: {error}"));
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (source, write) = match args[..] {
        [ref source @ .., "--write"] if !source.is_empty() => (source, true),
        ref source => (source, false),
    };
    let made = match *source {
        [] => committed().map(|text| (text, String::new())),
        ["--from", file] => read(Path::new(file)).and_then(|text| Ok((keep_observed(&text, &committed()?), String::new()))),
        ["--capture", folder] => committed().and_then(|text| capture::apply(&text, Path::new(folder))),
        _ => Err(USAGE.to_owned()),
    };
    let done = made.and_then(|(text, report)| {
        let summary = check(&text)?;
        if write {
            fs::write(LIST, &text).map_err(|error| format!("{LIST}: {error}"))?;
        } else if body(&committed()?) != body(&text) {
            return Err(format!("{report}{LIST} differs from {}; write it with --write", source.join(" ")));
        }
        Ok(report + &summary)
    });
    match done {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn body(text: &str) -> Vec<&str> {
    text.lines().filter(|line| !line.starts_with('#')).collect()
}

/// One control of the list: its place, which no other row of a section has, and its columns.
struct Line<'a> {
    place: String,
    columns: Vec<&'a str>,
}

/// The rows of the list with their places, `TabHome/GroupFont/Bold`. A place that comes again is numbered.
fn lines(text: &str) -> Vec<Line<'_>> {
    let mut path: Vec<&str> = Vec::new();
    let mut seen = BTreeMap::<String, usize>::new();
    body(text).into_iter().map(|line| {
        let columns: Vec<_> = line.split('\t').collect();
        path.truncate(columns[1].parse().unwrap_or(0));
        path.push(columns[2]);
        let place = format!("{}:{}", columns[0], path.join("/"));
        let again = seen.entry(place.clone()).or_default();
        *again += 1;
        Line { place: if *again == 1 { place } else { format!("{place}#{again}") }, columns }
    }).collect()
}

/// A new list from Microsoft with what was observed in Excel at the same places.
fn keep_observed(new: &str, old: &str) -> String {
    let observed: BTreeMap<_, _> = lines(old).into_iter().map(|line| (line.place, line.columns[PUBLISHED..].to_vec())).collect();
    let mut out: String = new.lines().filter(|line| line.starts_with('#')).map(|line| format!("{line}\n")).collect();
    for line in lines(new) {
        let known = observed.get(&line.place).cloned().unwrap_or_else(|| vec!["-"; OBSERVED]);
        let _ = writeln!(out, "{}", [&line.columns[..PUBLISHED], &known].concat().join("\t"));
    }
    out
}

/// The committed form of the published workbook.
fn read(file: &Path) -> Result<String, String> {
    let bytes = fs::read(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let doc = calc_doc::open(Arc::new(calc_doc::MemorySource::new(bytes)), &Default::default()).map_err(|error| format!("{error:?}"))?;
    let book = calc_doc::load(&doc, &mut Default::default()).map_err(|error| format!("{error:?}"))?;
    let sheet = book.sheets().first().ok_or("the workbook has no worksheet")?.id();
    let mut rows: BTreeMap<u32, BTreeMap<u32, String>> = BTreeMap::new();
    for (at, input) in book.model().sheet_cells(sheet).ok_or("the worksheet has no cells")? {
        let text = match input {
            CellInput::Text(text) => text.text().to_string_lossy(),
            CellInput::Number(number) => number.get().to_string(),
            _ => return Err(format!("row {} has a cell that is neither text nor a number", at.row())),
        };
        rows.entry(at.row()).or_default().insert(at.column(), text.trim().to_owned());
    }
    list(&rows.into_values().collect::<Vec<_>>())
}

/// One line for each control: its section, its depth inside the section, its `idMso`, kind and number, and
/// room for what is observed.
/// A row the publisher left without a name keeps its place with `-`.
fn list(rows: &[BTreeMap<u32, String>]) -> Result<String, String> {
    let (head, rows) = rows.split_first().ok_or("the worksheet is empty")?;
    let first = *head.keys().next().ok_or("the heading row is empty")?;
    for (index, name) in COLUMNS.iter().enumerate() {
        if head.get(&(first + index as u32)).map(String::as_str) != Some(name) {
            return Err(format!("column {} is not {name}", index + 1));
        }
    }
    let mut out = String::from(
        "# Excel's built-in controls, in ribbon order. Generated by cargo xtask office-controls: do not edit.\n\
         # Source: https://github.com/OfficeDev/office-fluent-ui-command-identifiers, commit b230a0df45036b2d5e8b49ebf368b3f90ada8d63,\n\
         # Microsoft 365/Current Channel/excelcontrols.xlsx. MIT licence, Copyright (c) Microsoft Corporation.\n\
         # The last three columns were observed in Excel 16.0.20625.20232, English (US), window 1920 wide, with a cell\n\
         # selected or, for a contextual tab, its object (tools/excel-ribbon-capture, 2026-12-22). Look: h hidden; L large;\n\
         # 1 to 3 its line in a group of three lines; a or b its line in a group of two. - says nothing was observed.\n\
         # section\tdepth\tidMso\tkind\tcontrol number\tcaption\tkey tip\tlook\n",
    );
    for row in rows {
        let at = |column: usize| row.get(&(first + column as u32)).map(String::as_str).filter(|text| !text.is_empty());
        let kind = at(1).ok_or_else(|| format!("{row:?} has no control type"))?;
        let (section, outer) = match (at(2), at(3)) {
            (None, _) => ("tabs", 0),
            (Some("None (Core Tab)"), _) => ("tabs", 0),
            (Some("None (Quick Access Toolbar)"), _) => ("qat", 1),
            (Some("None (Not in the Ribbon)"), _) => ("other", 1),
            (Some("None (Backstage View)"), _) => ("backstage", 0),
            (Some("None (Context Menu)"), _) => ("context", 1),
            // A contextual tab is inside its tab set.
            (Some(_), _) => ("contextual", 0),
        };
        let section = if kind == "tabSet" { "contextual" } else { section };
        let named = |column: usize| at(column).is_some_and(|text| !text.starts_with("None ("));
        let depth = (3..7).filter(|column| named(*column)).count() - usize::from(outer == 1 && at(3).is_some() && named(3))
            + usize::from(section == "contextual" && kind != "tabSet");
        let _ = writeln!(out, "{section}\t{depth}\t{}\t{}\t{}\t-\t-\t-", at(0).unwrap_or("-"), kind.replace(' ', ""), at(7).unwrap_or("-"));
    }
    Ok(out)
}

/// The list's own rules: known sections, and no control deeper than one step inside the line before it.
fn check(text: &str) -> Result<String, String> {
    let (mut section, mut depth, mut counts) = ("", 0, BTreeMap::<&str, usize>::new());
    for (index, line) in text.lines().enumerate().filter(|(_, line)| !line.starts_with('#')) {
        let at = |what: &str| format!("{LIST}:{}: {what}", index + 1);
        let fields: Vec<_> = line.split('\t').collect();
        let [part, level, id, kind, _number, caption, tip, look] = fields[..] else { return Err(at("not eight fields")) };
        if caption.is_empty() || caption != caption.trim() || tip != tip.to_uppercase() || tip.split(' ').any(str::is_empty)
            || !["-", "h", "L", "1", "2", "3", "a", "b"].contains(&look)
        {
            return Err(at(&format!("{id} cannot have the caption {caption:?}, the key tip {tip:?} and the look {look:?}")));
        }
        let level: usize = level.parse().map_err(|_| at("the depth is not a number"))?;
        if part != section {
            (section, depth) = (part, 0);
        }
        if level > depth + 1 {
            return Err(at(&format!("{id} is at depth {level} after depth {depth}")));
        }
        if kind.is_empty() || id != "-" && !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
            return Err(at(&format!("{id} is not an idMso with a kind")));
        }
        depth = level;
        *counts.entry(part).or_default() += 1;
    }
    let total: usize = counts.values().sum();
    Ok(format!("{total} controls: {}", counts.iter().map(|(part, count)| format!("{part} {count}")).collect::<Vec<_>>().join(", ")))
}
