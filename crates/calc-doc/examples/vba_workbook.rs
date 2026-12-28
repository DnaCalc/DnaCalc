//! Write a source-only .xlsm from VBA source files, with CalcDoc's own project writer.
//!
//! cargo run -p calc-doc --example vba_workbook -- <out.xlsm> <sheet tab> [std:<Name>=<file.bas>]... [workbook:<file.cls>] [sheet:<file.cls>]
//!
//! Each `std:` module becomes a standard module; `workbook:` is the ThisWorkbook document module, `sheet:` the worksheet's.
//! Sources must be Windows-1252 without `Attribute` lines (CRLF or LF). Excel compiles the source
//! on first open; saving from Excel then stores its own compiled project.

use calc_doc::{SourceModule, SourceModuleKind, source_vba_package_for_sheets};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!(
            "usage: vba_workbook <out.xlsm> <sheet tab> [std:<Name>=<file.bas>]... [workbook:<file.cls>] [sheet:<file.cls>]"
        );
        return ExitCode::from(2);
    }
    let mut sources = Vec::new();
    for spec in &args[2..] {
        let (kind, name, path) = if let Some(rest) = spec.strip_prefix("std:") {
            let Some((name, path)) = rest.split_once('=') else {
                eprintln!("expected std:<Name>=<file>, got {spec}");
                return ExitCode::from(2);
            };
            (SourceModuleKind::Standard, name.to_owned(), path.to_owned())
        } else if let Some(path) = spec.strip_prefix("workbook:") {
            (
                SourceModuleKind::Workbook,
                "ThisWorkbook".to_owned(),
                path.to_owned(),
            )
        } else if let Some(path) = spec.strip_prefix("sheet:") {
            (SourceModuleKind::Worksheet, args[1].clone(), path.to_owned())
        } else {
            eprintln!("unknown module spec {spec}");
            return ExitCode::from(2);
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("{path}: {error}");
                return ExitCode::FAILURE;
            }
        };
        // Windows-1252 is checked by the writer; ASCII and Latin-1 text pass through unchanged.
        let text: String = bytes.iter().map(|&b| b as char).collect();
        let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        sources.push((kind, name, text));
    }
    let modules: Vec<SourceModule<'_>> = sources
        .iter()
        .map(|(kind, name, source)| SourceModule {
            name,
            kind: *kind,
            source,
        })
        .collect();
    match source_vba_package_for_sheets(&[args[1].as_str()], &modules) {
        Ok(bytes) => match std::fs::write(&args[0], &bytes) {
            Ok(()) => {
                println!("wrote {} ({} bytes)", args[0], bytes.len());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{}: {error}", args[0]);
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
