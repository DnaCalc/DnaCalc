//! `dnacalc diff`: recalculate and compare every formula cell with the file's cached values.
//!
//! The cached value is read before the recalculation (the host projects it as `FileCached`, which
//! nothing here calculated), the calculated value after it, and the two are compared with
//! `calc_verdict::compare`, the one value comparison the corpus oracle judges with. Counts follow
//! AGENTS.md honesty rule 2: pass = matched; fail = mismatched + refused + missing + failed, and
//! the rate is over all formula cells. A formula that spills matches when every cell of its result does; one that cannot
//! be calculated is refused, whether or not the file holds a value for it.

use crate::session::{self, provenance, value_json};
use crate::{Cli, Failure};
use calc_host::value::{CalcValue, CellKey, GridArea};
use calc_host::{ArrayKind, HostSession, ProjectedCell, ProjectedValue};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// The cells of `area` without its anchor.
fn beside(anchor: CellKey, area: GridArea) -> Vec<CellKey> {
    let columns = area.first().column()..=area.last().column();
    let rows = area.first().row()..=area.last().row();
    let cells = rows.flat_map(|row| columns.clone().filter_map(move |column| CellKey::new(anchor.sheet(), row, column).ok()));
    cells.filter(|at| *at != anchor).collect()
}

/// The cells beside `anchor` that its result filled when the file was saved or fills now, where the two differ.
fn different_spill(session: &HostSession, anchor: CellKey, saved: &[ProjectedCell]) -> Vec<Value> {
    let of = |cells: &[ProjectedCell]| -> BTreeMap<CellKey, CalcValue> {
        cells.iter().filter_map(|cell| Some((cell.at(), provenance(cell.value()).1?))).collect()
    };
    let now = session.host().spill_area(anchor).map(|area| session::project(session, beside(anchor, area))).unwrap_or_default();
    let mut both: BTreeMap<CellKey, [Option<CalcValue>; 2]> = BTreeMap::new();
    for (place, values) in [of(saved), of(&now)].into_iter().enumerate() {
        for (at, value) in values {
            both.entry(at).or_default()[place] = Some(value);
        }
    }
    let empty = CalcValue::empty();
    let different = both.into_iter().filter(|(_, [cached, calculated])| {
        calc_verdict::compare(cached.as_ref().unwrap_or(&empty), calculated.as_ref().unwrap_or(&empty)).is_some()
    });
    different
        .map(|(at, [cached, calculated])| {
            let json = |value: Option<CalcValue>| value_json(value.as_ref().unwrap_or(&empty));
            json!({"cell": session::a1(session, at), "cached": json(cached), "calculated": json(calculated)})
        })
        .collect()
}

pub(crate) fn diff(cli: &Cli) -> Result<(Value, u8), Failure> {
    let book = session::open(cli)?;
    let mut session = book.session.borrow_mut();
    let sheets: Vec<_> = session.host().sheets().iter().map(|s| s.id()).collect();
    let mut formulas = Vec::new();
    for sheet in sheets {
        formulas.extend(session.host().formula_cells(sheet));
    }
    let cached = session::project(&session, formulas.clone());
    let saved_spills: HashMap<CellKey, Vec<ProjectedCell>> = formulas
        .iter()
        .filter_map(|&at| {
            let array = session.host().model().array_containing(at)?;
            let spills = array.kind() != ArrayKind::Legacy && array.area().first() == at;
            spills.then(|| (at, session::project(&session, beside(at, array.area()))))
        })
        .collect();
    book.recalculate(&mut session)?;
    let calculated = session::project(&session, formulas.clone());

    let mut counts = [0u64; 5];
    let mut rows = Vec::new();
    for (before, after) in cached.iter().zip(&calculated) {
        let cell = session::a1(&session, before.at());
        let expected = match before.value() {
            ProjectedValue::FileCached(c) => Some(c.value().to_value()),
            _ => None,
        };
        let (kind, actual, note) = provenance(after.value());
        let mut spilled = Vec::new();
        let (status, detail) = match (&expected, kind, &actual) {
            (None, "not-modelled", _) => ("refused", note.clone()),
            (None, ..) => ("missing", Some("the file holds no cached value for this formula".to_owned())),
            (Some(_), "not-modelled", _) => ("refused", note.clone()),
            (Some(expected), "calculated", Some(actual)) => {
                match calc_verdict::compare(expected, actual) {
                    None => {
                        // The cells of a legacy array formula are formula cells themselves.
                        if let Some(saved) = saved_spills.get(&before.at()) {
                            spilled = different_spill(&session, before.at(), saved);
                        }
                        match spilled.len() {
                            0 => ("matched", None),
                            1 => ("mismatched", Some("1 cell that this formula fills differs".to_owned())),
                            count => ("mismatched", Some(format!("{count} cells that this formula fills differ"))),
                        }
                    }
                    Some(class) => ("mismatched", Some(format!("{class:?}"))),
                }
            }
            (Some(_), _, _) => ("failed", note.clone().or(Some(format!("provenance {kind}")))),
        };
        let slot = match status {
            "matched" => 0,
            "mismatched" => 1,
            "refused" => 2,
            "missing" => 3,
            _ => 4,
        };
        counts[slot] += 1;
        let mut row = json!({"cell": cell, "status": status});
        if let Some(expected) = &expected {
            row["cached"] = value_json(expected);
        }
        if let Some(actual) = &actual {
            row["calculated"] = value_json(actual);
        }
        if let Some(detail) = detail {
            row["detail"] = json!(detail);
        }
        if !spilled.is_empty() {
            row["spilled"] = json!(spilled);
        }
        rows.push(row);
    }
    let total = formulas.len() as u64;
    let [matched, mismatched, refused, missing, failed] = counts;
    let pass_rate = if total == 0 { 1.0 } else { matched as f64 / total as f64 };
    let code = u8::from(matched != total);
    Ok((
        json!({
            "book": cli.book,
            "macros": book.macros,
            "formula_cells": total,
            "matched": matched,
            "mismatched": mismatched,
            "refused": refused,
            "missing": missing,
            "failed": failed,
            "pass": matched,
            "fail": total - matched,
            "pass_rate": pass_rate,
            "cells": rows,
        }),
        code,
    ))
}
