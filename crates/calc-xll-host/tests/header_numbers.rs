//! dc-snz.2: the portable xlcall.h defines the number of every worksheet function and command an
//! add-in may call, under the SDK's symbol, so a Windows add-in's C source recompiles off Windows,
//! and each number is one this dispatcher serves by name (calc-catalogue's Ftab table).
#![cfg(unix)]

use calc_xll_abi::{XL_COMMAND, XL_UDF};
use std::{collections::BTreeMap, path::PathBuf};

fn include_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../calc-xll-abi/include")
}

/// The C API symbol for a documented name: the prefix, then each dot-separated part with its
/// first letter upper case and the rest lower case (`GET.CELL` -> `xlfGetCell`). It gives every
/// one of the 403 SDK command symbols in docs/architecture/C_API_COMMANDS.md from its XLM name.
fn symbol(prefix: &str, name: &str) -> String {
    let mut out = prefix.to_owned();
    for part in name.split('.') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(&chars.as_str().to_lowercase());
        }
    }
    out
}

/// The header's `#define <prefix>Name <number>` and `#define <prefix>Name (<number> | xlCommand)`.
fn defines(header: &str, prefix: &str) -> BTreeMap<String, i64> {
    header
        .lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .filter_map(|rest| rest.split_once(' '))
        .filter(|(name, _)| name.starts_with(prefix) && name[prefix.len()..].starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|(name, value)| {
            let value = value.trim();
            let number = match value.strip_prefix('(').and_then(|v| v.strip_suffix(" | xlCommand)")) {
                Some(ordinal) => ordinal.parse::<i64>().unwrap() | XL_COMMAND as i64,
                None => value.parse::<i64>().unwrap_or_else(|_| panic!("{name} {value}")),
            };
            (name.to_owned(), number)
        })
        .collect()
}

/// Native-only: reads the header and the command inventory from the repository.
/// dc-snz.2: an add-in's source recompiles against the portable header whichever worksheet
/// function or command it calls: every function number of MS-XLSB's Ftab (calc-catalogue) is
/// an `xlf` define, every SDK command of the inventory an `xlc` define, and `xlUDF` is 255.
#[test]
fn every_documented_function_and_command_number_is_defined() {
    let header = std::fs::read_to_string(include_dir().join("xlcall.h")).unwrap();
    let mut functions = BTreeMap::new();
    for number in 0..=u16::MAX {
        if let Some((spelling, _)) = calc_catalogue::binary_function(number)
            && spelling.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.')
        {
            functions.insert(symbol("xlf", spelling), i64::from(number));
        }
    }
    assert!(functions.len() > 470, "{}", functions.len());
    // Excel 2010 and 2013 functions have C API numbers that no file stores, and the SDK writes a
    // dot in their names as an underscore. `xlfSeries` is the chart formula's, not for cells.
    for (number, spelling) in calc_xll_host::LATER_WORKSHEET_FUNCTIONS {
        assert!(calc_catalogue::named(spelling).is_some(), "{spelling}");
        assert!(functions.insert(symbol("xlf", &spelling.replace('.', "_")), i64::from(*number)).is_none());
    }
    functions.insert("xlfSeries".into(), 92);
    assert_eq!(defines(&header, "xlf"), functions);

    let inventory = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/architecture/C_API_COMMANDS.md"),
    )
    .unwrap();
    let mut commands = BTreeMap::new();
    for row in inventory.lines().filter(|l| l.starts_with("| ") && l.contains("| `0x")) {
        let cells: Vec<&str> = row.split('|').map(|c| c.trim().trim_matches('`')).collect();
        let (ordinal, symbol_text, xlm) = (cells[1].parse::<i64>().unwrap(), cells[3], cells[4]);
        assert_eq!(symbol("xlc", xlm), symbol_text, "the naming rule gives the SDK symbol");
        commands.insert(symbol_text.to_owned(), ordinal | XL_COMMAND as i64);
    }
    assert_eq!(commands.len(), 403);
    assert_eq!(defines(&header, "xlc"), commands);
    assert!(header.lines().any(|l| l == format!("#define xlUDF {XL_UDF}")));
}
