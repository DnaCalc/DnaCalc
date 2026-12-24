//! The number format Excel gives a cell for what is entered into it (dc-lsljd, dc-ye8dd).
//!
//! Recorded from Excel 16.0.20625: docs/research/ww35-2026-12-05/typed-entry.tsv and
//! docs/research/entry-formats-2026-12-22 (`literals.tsv`, `formulas.tsv`, `formulas2.tsv`, `existing.tsv`,
//! `existing2.tsv`).

use crate::format::regional_currency;
use crate::{CellEdit, FormatPatch, HostState};
use calc_doc_model::{CellInput, StyleRuns, builtin_number_format};
use calc_fml::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, parse_formula};
use calc_fml::{EntryFormat, FormatProfile, read_entry_text};
use calc_func::TextReference;
use calc_value::{CellKey, SheetId};
use std::collections::BTreeMap;

/// How a text came into its cells. Excel reads the same text a little differently on each way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryRoute {
    /// By the keyboard, or by a program (Range.Formula, Range.Value).
    Entered,
    /// As plain text from the clipboard.
    Pasted,
    /// By Replace.
    Replaced,
}

/// What was typed or put by a program, and the edits it made of the cells it went into.
#[derive(Clone, Debug)]
pub struct TypedEntry {
    /// The text as it was entered.
    pub text: String,
    /// The format the text asks for, `Unmeasured` for a formula.
    pub format: EntryFormat,
    /// The cells it went into and what they hold.
    pub edits: Vec<CellEdit>,
    pub route: EntryRoute,
}

/// What the edits of an entry put in the cell `at`, or `None` when they empty it.
pub fn entered(edits: &[CellEdit], at: CellKey) -> Option<&CellInput> {
    edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Set { at: cell, input } if *cell == at => Some(input),
        _ => None,
    })
}

/// A built-in number format by what it shows. An entry of one kind over a cell of another changes the format;
/// a date typed over another date keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Date,
    Time,
    Percent,
    Currency,
    Scientific,
    Fraction,
    /// Digits alone: 0, 0.00, #,##0, #,##0.00.
    Number,
}

/// The kind of the built-in format `id`, `None` for a format no entry was recorded to replace.
fn kind(id: u32) -> Option<Kind> {
    Some(match id {
        14..=17 | 22 => Kind::Date,
        18..=21 | 45..=47 => Kind::Time,
        9 | 10 => Kind::Percent,
        6 | 8 => Kind::Currency,
        11 => Kind::Scientific,
        12 | 13 => Kind::Fraction,
        1..=4 => Kind::Number,
        _ => return None,
    })
}

/// The built-in ID of a format an entry asks for.
fn entry_id(format: EntryFormat) -> Option<u32> {
    match format {
        EntryFormat::General | EntryFormat::Unmeasured => None,
        EntryFormat::Code(code) => (1..=49).find(|&id| builtin_number_format(id) == Some(code)),
        EntryFormat::Currency { decimals } => Some(if decimals { 8 } else { 6 }),
        EntryFormat::PlainCurrency => Some(7),
    }
}

/// Whether a cell of number format `code` shows a percentage.
pub fn shows_percent(code: &str) -> bool {
    calc_func::edited_number(code, None) == calc_func::EditedNumber::Percent
}

/// `typed` as Excel's automatic percent entry completes it in a cell of number format `code`: 5 becomes `5%`, and
/// `5-` the text `5-%` ([`calc_func::takes_percent_sign`]). `.5`, `(5)` and `$5` stay.
pub(crate) fn percent_entry<'a>(typed: &'a str, code: Option<&str>) -> std::borrow::Cow<'a, str> {
    let completed = calc_func::takes_percent_sign(typed)
        && code.is_some_and(shows_percent);
    if completed { format!("{typed}%").into() } else { typed.into() }
}

/// `typed` with the whole part that makes its `n/d` a fraction, for a cell whose number format shows digits:
/// there `1/2` is a half (`0 1/2`), not 2 January, and `-1/2`, `($1/2)` and `1/2%` are numbers too. `None` for
/// another text or cell. The reading may still fail, as `1/0` and `40000/2` do; the text is then read as it is.
/// Pasted, or made by Replace, `1/2` is a day in every cell (pasted.tsv, replaced.tsv).
pub(crate) fn as_fraction(typed: &str, code: Option<&str>, route: EntryRoute) -> Option<String> {
    if route != EntryRoute::Entered || typed.starts_with(['=', '\'']) {
        return None;
    }
    let (left, right) = typed.split_once('/')?;
    let start = left.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (before, numerator) = left.split_at(start);
    let after = right.trim_start_matches(|c: char| c.is_ascii_digit());
    let fits = !before.contains(|c: char| c.is_ascii_digit())
        // "0/5" is text also in a number cell.
        && numerator.contains(|c: char| c != '0')
        && after.len() < right.len()
        && after.chars().all(|c| matches!(c, ' ' | '%' | ')'));
    (fits && code.is_some_and(calc_func::reads_fractions)).then(|| format!("{before}0 {numerator}/{right}"))
}

/// Whether a cell whose format is `held` takes `asked`. A General cell takes any format. A number format such as
/// 0.00, a custom format and a text format stay. Others give way to another kind, but not to a grouped number.
/// Replace also changes a Text cell's, but not to a number format (`replaced.tsv`).
fn gives_way(host: &HostState, at: CellKey, asked: u32, route: EntryRoute) -> bool {
    match host.number_format(at) {
        Some(code) if code.eq_ignore_ascii_case("General") => return true,
        Some("@") if route == EntryRoute::Replaced => return kind(asked) != Some(Kind::Number),
        _ => {}
    }
    let Some(held) = host.number_format_id(at).and_then(kind) else { return false };
    // `=A1` of a text cell asks for the text format, which is of no kind here.
    let asked = kind(asked);
    held != Kind::Number && asked != Some(Kind::Number) && asked != Some(held)
}

/// What the cell `at` shows of a number, a truth value or an error that `entry` puts there, in the format it then has.
pub(crate) fn shown(host: &HostState, at: CellKey, entry: &TypedEntry) -> String {
    let environment = host.entry_environment();
    let number = match entered(&entry.edits, at) {
        Some(CellInput::Number(number)) => *number,
        _ => return entry.text.trim().to_uppercase(),
    };
    let asked = entry_id(entry.format).filter(|id| gives_way(host, at, *id, entry.route));
    let code = asked.and_then(|_| patch(entry.format, environment.profile.as_ref())).and_then(|patch| patch.number_format)
        .or_else(|| host.number_format(at).map(str::to_owned)).unwrap_or_else(|| "General".into());
    let system = if host.declared_date1904() { calc_func::locale::DateSystem::System1904 } else { calc_func::locale::DateSystem::System1900 };
    environment.profile.as_ref()
        .and_then(|profile| calc_func::cell_text(profile, system, &calc_value::CalcValue::number(number.get()), &code).ok())
        .unwrap_or_else(|| entry.text.trim().to_owned())
}

/// The edits that give the cells of `typed` the formats Excel gives them.
pub(crate) fn prepare(host: &HostState, typed: &[TypedEntry]) -> Result<Vec<CellEdit>, String> {
    let environment = host.entry_environment();
    let us_english = crate::entry::us_english("", environment);
    let profile = environment.profile;
    // A person's entry leaves the format where the sheet refuses it. A program's entry formats an unlocked cell of a
    // protected sheet too (protected.tsv).
    let refused = |sheet| -> Result<bool, String> {
        Ok(host.editor() == crate::Editor::Person && host.protection_refuses(sheet, crate::ProtectedEdit::Format)?)
    };
    let mut patches: Vec<FormatPatch> = Vec::new();
    // The cells of each sheet, with the index of the format they take.
    let mut cells = BTreeMap::<SheetId, BTreeMap<(u32, u32), u32>>::new();
    for entry in typed {
        for edit in &entry.edits {
            // Of a formula that spills, only the cell it stands in takes the format.
            let (at, formula) = match edit {
                CellEdit::Set { at, input: CellInput::Formula(formula) } => (at, Some(formula)),
                CellEdit::Set { at, .. } => (at, None),
                CellEdit::SetArray { array, formula } => (&array.area().first(), Some(formula)),
                _ => continue,
            };
            let format = match formula {
                Some(formula) => {
                    let tree = parse_formula(&format!("={}", formula.text().to_string_lossy()));
                    tree.expression().map_or(EntryFormat::General, |node| of_formula(host, *at, node))
                }
                None => as_fraction(&entry.text, host.number_format(*at), entry.route)
                    .filter(|_| matches!(edit, CellEdit::Set { input: CellInput::Number(_), .. }))
                    .and_then(|text| {
                        // `$1/2` is a number in a program's US English and not in every region.
                        let units: Vec<u16> = text.encode_utf16().collect();
                        let read = |environment| read_entry_text(&units, environment).ok().flatten();
                        read(&environment).or_else(|| read(&us_english))
                    })
                    .map_or(entry.format, |(_, format)| format),
            };
            let taken = match entry_id(format) {
                // Asked for only where the cell takes it, a text cell too.
                Some(_) if format == EntryFormat::PlainCurrency => !refused(at.sheet())?,
                Some(id) => gives_way(host, *at, id, entry.route) && !refused(at.sheet())?,
                None => false,
            };
            let mut patch = taken.then(|| patch(format, profile.as_ref())).flatten().unwrap_or_default();
            // The cell remembers whether its text was entered with an apostrophe. A pasted one is part of the text.
            let quoted = entry.text.starts_with('\'') && entry.route != EntryRoute::Pasted;
            if quoted != host.quote_prefix(*at) {
                patch.quote_prefix = Some(quoted);
            }
            if patch == FormatPatch::default() {
                continue;
            }
            let index = patches.iter().position(|held| *held == patch).unwrap_or_else(|| {
                patches.push(patch);
                patches.len() - 1
            });
            cells.entry(at.sheet()).or_default().insert((at.row(), at.column()), index as u32);
        }
    }
    if patches.is_empty() {
        return Ok(Vec::new());
    }
    let mut areas = vec![Vec::new(); patches.len()];
    for (sheet, cells) in cells {
        let cells = cells.into_iter().map(|((row, column), index)| (row, column, index));
        for run in StyleRuns::coalesced_cells(sheet, cells) {
            areas[run.format as usize].push(run.area);
        }
    }
    let groups = areas.iter().map(Vec::as_slice).zip(&patches).filter(|(areas, _)| !areas.is_empty());
    crate::format::prepare_entry_groups(host, groups)
}

/// The patch that gives a cell the format `format`, `None` where the region's currency format is not known.
pub(crate) fn patch(format: EntryFormat, profile: Option<&FormatProfile>) -> Option<FormatPatch> {
    let number_format = match format {
        EntryFormat::General | EntryFormat::Unmeasured => return None,
        EntryFormat::Code(code) => code.to_owned(),
        EntryFormat::Currency { decimals } => regional_currency(profile?, decimals)?,
        EntryFormat::PlainCurrency => regional_currency(profile?, true)?.replace("[Red]", ""),
    };
    let regional_red_currency = matches!(format, EntryFormat::Currency { .. });
    Some(FormatPatch { number_format: Some(number_format), regional_red_currency, ..Default::default() })
}

// --- formulas -----------------------------------------------------------------------------------

/// The format a formula asks for: that of a function that brings one, or of a cell it reads whose format is
/// built in, carried through signs, parentheses, `+`, `-` and a few functions.
fn of_formula(host: &HostState, at: CellKey, node: &SyntaxNode) -> EntryFormat {
    let of = |node: &SyntaxNode| of_formula(host, at, node);
    let nodes: Vec<&SyntaxNode> = node.child_nodes().collect();
    let token = node.children().iter().find_map(|child| match child {
        SyntaxChild::Token(token) => Some(token.text()),
        SyntaxChild::Node(_) => None,
    });
    match (node.kind(), nodes.as_slice()) {
        (SyntaxKind::GroupingExpr, [inner]) => of(inner),
        (SyntaxKind::PrefixExpr, [inner]) if token != Some("@") => of(inner),
        (SyntaxKind::BinaryExpr, [left, right]) if matches!(token, Some("+" | "-")) => {
            let (left, right) = (of(left), of(right));
            let date = |format| entry_id(format).and_then(kind) == Some(Kind::Date);
            if date(left) && date(right) {
                // The days between two dates are a number, and so is their sum.
                EntryFormat::General
            } else if entry_id(left).is_some() {
                left
            } else {
                right
            }
        }
        // The function's name is a token of the call.
        (SyntaxKind::CallExpr, [arguments]) => {
            let name = token.unwrap_or_default().to_ascii_uppercase();
            // The first argument that has a format gives it.
            let read = || {
                arguments.child_nodes().map(of).find(|format| entry_id(*format).is_some()).unwrap_or(EntryFormat::General)
            };
            match name.as_str() {
                "NOW" => EntryFormat::Code("m/d/yyyy h:mm"),
                "TODAY" | "DATE" => EntryFormat::Code("m/d/yyyy"),
                "TIME" => EntryFormat::Code("h:mm AM/PM"),
                "PMT" | "PV" | "FV" | "NPV" | "IPMT" | "PPMT" | "SLN" | "SYD" | "DB" | "DDB" | "VDB" => {
                    EntryFormat::Currency { decimals: true }
                }
                "RATE" | "IRR" | "MIRR" => EntryFormat::Code("0%"),
                "INT" | "TRUNC" | "ROUND" | "ROUNDUP" | "ROUNDDOWN" | "MOD" | "AVERAGE" | "MAX" | "MIN"
                | "MEDIAN" => read(),
                // Times with seconds add up past a day.
                "SUM" => match read() {
                    EntryFormat::Code("h:mm:ss") => EntryFormat::Code("[h]:mm:ss"),
                    format => format,
                },
                _ => EntryFormat::General,
            }
        }
        (SyntaxKind::IdentifierExpr | SyntaxKind::QualifiedReferenceExpr | SyntaxKind::RangeExpr, _) => {
            of_reference(host, at, &node.text())
        }
        _ => EntryFormat::General,
    }
}

/// The format of the first cell of the reference `text`, when it is a built-in one. A defined name gives none.
fn of_reference(host: &HostState, at: CellKey, text: &str) -> EntryFormat {
    let address = text.rsplit('!').next().unwrap_or(text).replace('$', "");
    let range = address.contains(':');
    let is_address = address.split(':').all(|part| {
        let row = part.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let column = part.len() - row.len();
        row.bytes().all(|b| b.is_ascii_digit()) && if range { !part.is_empty() } else { column > 0 && !row.is_empty() }
    });
    if !is_address {
        return EntryFormat::General;
    }
    let TextReference::Area(area) = host.resolve_reference_text(at, text) else { return EntryFormat::General };
    match host.number_format_id(area.first()) {
        Some(6) => EntryFormat::Currency { decimals: false },
        Some(8) => EntryFormat::Currency { decimals: true },
        Some(id) if id != 0 => builtin_number_format(id).map_or(EntryFormat::General, EntryFormat::Code),
        _ => EntryFormat::General,
    }
}
