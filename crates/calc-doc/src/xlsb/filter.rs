//! The criteria of an autoFilter, of a sheet or a table: the records between BrtBeginAFilter and BrtEndAFilter
//! (MS-XLSB 2.4.8) as the children of the `autoFilter` element.

use super::formula::number_text;
use super::records::{Cursor, Malformed, Read, Record, text};
use super::sheet::ICON_SETS;
use super::Xml;
use crate::load::conditional::{EXTENSION_ICON_SETS, X14_NAMESPACE};
use crate::load::filter::COMPATIBILITY;

pub(super) const BEGIN: u16 = 161;
pub(super) const END: u16 = 162;
pub(super) const BEGIN_COLUMN: u16 = 163;
pub(super) const END_COLUMN: u16 = 164;
pub(super) const BEGIN_VALUES: u16 = 165;
pub(super) const END_VALUES: u16 = 166;
pub(super) const VALUE: u16 = 167;
pub(super) const COLOR: u16 = 168;
pub(super) const ICON: u16 = 169;
pub(super) const TOP: u16 = 170;
pub(super) const DYNAMIC: u16 = 171;
pub(super) const BEGIN_CUSTOM: u16 = 172;
pub(super) const END_CUSTOM: u16 = 173;
pub(super) const CUSTOM: u16 = 174;
pub(super) const DATE: u16 = 175;
const VALUE_2010: u16 = 1177;
const CUSTOM_2010: u16 = 1180;
const ICON_2010: u16 = 1181;

/// BrtDynamicFilter's `cft` from 8 on; 1 and 2 are above and below the average.
pub(super) const PERIODS: [&str; 32] = [
    "tomorrow", "today", "yesterday", "nextWeek", "thisWeek", "lastWeek", "nextMonth", "thisMonth", "lastMonth",
    "nextQuarter", "thisQuarter", "lastQuarter", "nextYear", "thisYear", "lastYear", "yearToDate", "Q1", "Q2", "Q3", "Q4",
    "M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9", "M10", "M11", "M12",
];

/// BrtCustomFilter's `grbitSgn`, from 1.
pub(super) const COMPARISONS: [&str; 6] =
    ["lessThan", "equal", "lessThanOrEqual", "greaterThan", "notEqual", "greaterThanOrEqual"];

/// What a date group compares, `dntChecked` of BrtAFilterDateGroupItem.
pub(super) const DATE_FIELDS: [&str; 6] = ["year", "month", "day", "hour", "minute", "second"];

/// The criteria of the filter whose BrtBeginAFilter is the record `begin`, as the content of its element, and where
/// its last record is.
pub(super) fn criteria(records: &[Record<'_>], begin: usize) -> Read<(Vec<u8>, usize)> {
    let mut x = Xml { out: Vec::new() };
    for (at, held) in records.iter().enumerate().skip(begin + 1) {
        if held.kind == END {
            return Ok((x.out, at));
        }
        // Of one condition alone, nothing is said about others.
        let alone = held.kind == BEGIN_CUSTOM
            && records[at..].iter().take_while(|next| next.kind != END_CUSTOM).filter(|next| next.kind == CUSTOM).count() < 2;
        if alone {
            x.open("customFilters", &[]);
        } else {
            record(&mut x, held.kind, held.body)?;
        }
    }
    Err(Malformed("a filter without its end".to_owned()))
}

/// Writes the record as an element of the `autoFilter` that is open in `x`; other records add nothing.
fn record(x: &mut Xml, kind: u16, body: &[u8]) -> Read<()> {
    const WHAT: &str = "a filter's criterion";
    let c = &mut Cursor::new(body);
    match kind {
        BEGIN_COLUMN => {
            let mut attributes = vec![("colId", c.u32(WHAT)?.to_string())];
            let flags = c.u16(WHAT)?;
            if flags & 1 != 0 {
                attributes.push(("hiddenButton", "1".to_owned()));
            }
            if flags & 2 != 0 {
                attributes.push(("showButton", "0".to_owned()));
            }
            x.open("filterColumn", &attributes);
        }
        END_COLUMN => x.close("filterColumn"),
        BEGIN_VALUES => {
            let blank = c.u32(WHAT)? != 0;
            let attributes = [("blank", "1".to_owned())];
            x.open("filters", if blank { &attributes } else { &[] });
        }
        END_VALUES => x.close("filters"),
        VALUE | VALUE_2010 => {
            x.empty("filter", &[("val", text(&c.wide(WHAT)?))]);
        }
        DATE => {
            let (year, month, day) = (c.u16(WHAT)?.into(), c.u16(WHAT)?.into(), c.u32(WHAT)?);
            let (hour, minute, second) = (c.u16(WHAT)?.into(), c.u16(WHAT)?.into(), c.u16(WHAT)?.into());
            c.skip(6, WHAT)?;
            let last = c.u32(WHAT)? as usize;
            let name = DATE_FIELDS.get(last).ok_or_else(|| Malformed(format!("the date group {last}")))?;
            let values: [u32; 6] = [year, month, day, hour, minute, second];
            let mut attributes: Vec<_> =
                DATE_FIELDS.iter().zip(values).take(last + 1).map(|(name, value)| (*name, value.to_string())).collect();
            attributes.push(("dateTimeGrouping", (*name).to_owned()));
            x.empty("dateGroupItem", &attributes);
        }
        COLOR => {
            let mut attributes = vec![("dxfId", c.u32(WHAT)?.to_string())];
            if c.u32(WHAT)? == 0 {
                attributes.push(("cellColor", "0".to_owned()));
            }
            x.empty("colorFilter", &attributes);
        }
        ICON | ICON_2010 => {
            let (set, icon) = (c.u32(WHAT)? as usize, c.i32(WHAT)?);
            let added = set.checked_sub(ICON_SETS.len()).and_then(|set| EXTENSION_ICON_SETS.get(set));
            let name = match ICON_SETS.get(set).or(added) {
                Some(name) => *name,
                None if set == u32::MAX as usize => "NoIcons",
                None => return Err(Malformed(format!("the icon set {set}"))),
            };
            let mut attributes = vec![("iconSet", name.to_owned())];
            if icon >= 0 {
                attributes.push(("iconId", icon.to_string()));
            }
            if added.is_none() {
                x.empty("iconFilter", &attributes);
            } else {
                x.open("mc:AlternateContent", &[("xmlns:mc", COMPATIBILITY.to_owned())]);
                x.open("mc:Choice", &[("Requires", "x14".to_owned()), ("xmlns:x14", X14_NAMESPACE.to_owned())]);
                x.empty("x14:iconFilter", &attributes);
                x.close("mc:Choice");
                x.close("mc:AlternateContent");
            }
        }
        TOP => {
            let flags = c.u8(WHAT)?;
            let mut attributes = Vec::new();
            if flags & 1 == 0 {
                attributes.push(("top", "0".to_owned()));
            }
            if flags & 2 != 0 {
                attributes.push(("percent", "1".to_owned()));
            }
            attributes.push(("val", number_text(c.f64(WHAT)?)));
            if flags & 4 != 0 {
                attributes.push(("filterVal", number_text(c.f64(WHAT)?)));
            }
            x.empty("top10", &attributes);
        }
        DYNAMIC => {
            let kind = c.u32(WHAT)? as usize;
            let applied = c.u8(WHAT)? & 1 != 0;
            let (value, most) = (c.f64(WHAT)?, c.f64(WHAT)?);
            let period = kind.checked_sub(8).and_then(|kind| PERIODS.get(kind));
            let name = match (kind, period) {
                (0, _) => "null",
                (1, _) => "aboveAverage",
                (2, _) => "belowAverage",
                (_, Some(name)) => *name,
                _ => return Err(Malformed(format!("the dynamic filter {kind}"))),
            };
            let mut attributes = vec![("type", name.to_owned())];
            if applied && (1..=0x17).contains(&kind) {
                attributes.push(("val", number_text(value)));
                if kind >= 8 {
                    attributes.push(("maxVal", number_text(most)));
                }
            }
            x.empty("dynamicFilter", &attributes);
        }
        BEGIN_CUSTOM => {
            // Excel reads 1 as AND and 0 as OR, as the field's name says and the table of MS-XLSB 2.4.40 does not.
            let and = c.u32(WHAT)? != 0;
            let attributes = [("and", "1".to_owned())];
            x.open("customFilters", if and { &attributes } else { &[] });
        }
        END_CUSTOM => x.close("customFilters"),
        CUSTOM | CUSTOM_2010 => {
            let (kind, comparison) = (c.u8(WHAT)?, c.u8(WHAT)?);
            let name = usize::from(comparison).checked_sub(1).and_then(|at| COMPARISONS.get(at));
            let name = name.ok_or_else(|| Malformed(format!("the filter's comparison {comparison}")))?;
            let union = c.bytes(8, WHAT)?;
            let value = match kind {
                4 => number_text(f64::from_le_bytes(union.try_into().expect("eight bytes"))),
                6 => text(&c.wide(WHAT)?),
                8 => if union[0] != 0 { "TRUE" } else { "FALSE" }.to_owned(),
                // Blank and not blank, which SpreadsheetML compares with a space.
                12 | 14 => " ".to_owned(),
                other => return Err(Malformed(format!("the filter's value type {other}"))),
            };
            let mut attributes = vec![("operator", (*name).to_owned()), ("val", value)];
            if comparison == 2 {
                attributes.remove(0);
            }
            x.empty("customFilter", &attributes);
        }
        _ => {}
    }
    Ok(())
}
