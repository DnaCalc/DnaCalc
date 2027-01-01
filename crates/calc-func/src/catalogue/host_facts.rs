//! The information and reference functions that read host facts or build references, ported
//! from OxFunc (functions/ at 6fca3518): cell.rs, info_fn.rs, reference_metadata_family.rs
//! (ADDRESS, FORMULATEXT, SHEET, SHEETS) and address_name_classes.rs; and GETPIVOTDATA and
//! TRANSPOSE.
//!
//! A fact the host does not supply ([`crate::HostFacts`], [`crate::WorkbookFacts`]) refuses the
//! call as not modelled: SHEET of the calling sheet or of a sheet name, SHEETS of the workbook,
//! FORMULATEXT, and CELL's and INFO's facts about the file, formats, views and application
//! ([`cell`] and [`info`] list them, dc-uar). GETPIVOTDATA asks the host for a visible output
//! cell and reads it through the same cell reader as other functions (dc-8wp).
//!
//! FIELDVALUE reads a field of a linked data type (a stock, a geography). No value the model holds
//! is one: calc-doc's reader leaves a workbook cell holding a linked data type unloaded, so a
//! formula reading it is refused before FIELDVALUE runs. Measured in Excel 16.0.20430 through COM
//! on 2026-10-25 (`Range.Formula2`, read through ERROR.TYPE; the catalogue oracle's dcb1l_language
//! rows): FIELDVALUE of a number, a text, a logical, a blank cell or a LAMBDA is
//! #FIELD! whatever the field name, an error given as the field name is the result, and so is an
//! error given as the value since Excel 16.0.20729 (it was #FIELD! up to 16.0.20625)
//! (`FIELDVALUE(1/0,NA())` is #N/A); arrays at either argument lift in a dynamic-array formula,
//! and a legacy formula intersects them first, wherever the call is (CalcFml's legacy places).

use super::kit::{fail, grid, text_arg};
use crate::call::EvalServices;
use crate::call::{CalculationMode, CellFormatFacts, HorizontalAlignment, WorkbookFacts};
use crate::coerce;
use crate::excel_version::{Change, ExcelVersion};
use crate::format::cell_info;
use crate::kernel::{Exit, Site, Step};
use crate::locale::LocaleId;
use crate::ported::address;
use crate::value::{
    CalcArray, CalcValue, CellKey, CoreRef, ExcelText, MAX_COLUMNS, MAX_ROWS,
    ReferenceLike, SheetId, WorksheetErrorCode,
};
use std::sync::Arc;

use calc_catalogue::ported::host_facts::{CODE, ENTRIES as DECLARATIONS};

/// The first cell of a reference argument.
fn first_cell(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<CellKey> {
    if sv.cells().is_some_and(|reader| !reader.reference_positions_known()) {
        return Err(site.not_modelled(Some(index)));
    }
    match a[index].core_ref() {
        CoreRef::Reference(reference) => Ok(reference.areas()[0].first()),
        _ => Err(site.not_modelled(Some(index))),
    }
}

/// The value of one cell, read through the services' cell reader. `index` is the argument the
/// cell came from, or none (CELL's active cell), for a refusal to name.
fn cell_value(
    site: &Site<'_>,
    cell: CellKey,
    index: Option<usize>,
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    let one = [CalcValue::reference(ReferenceLike::cell(cell))];
    let g = grid(site, &one, 0, sv).map_err(|exit| match (exit, index) {
        (Exit::Fault(crate::call::FunctionFault::ReferenceUnreadable { id, .. }), Some(index)) => {
            Exit::Fault(crate::call::FunctionFault::ReferenceUnreadable { id, index })
        }
        (Exit::Fault(crate::call::FunctionFault::ReferenceUnreadable { .. }), None) => {
            site.not_modelled(None)
        }
        (other, _) => other,
    })?;
    Ok(g.cells.into_iter().next().unwrap_or_else(CalcValue::empty))
}

fn column_letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        let rem = (column - 1) % 26;
        letters.push((b'A' + rem as u8) as char);
        column = (column - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// The host's workbook facts, or a refusal of the call naming argument `index`.
fn facts(
    site: &Site<'_>,
    sv: &mut EvalServices<'_>,
    index: Option<usize>,
) -> Step<Arc<dyn WorkbookFacts>> {
    sv.host()
        .and_then(|host| host.workbook_facts())
        .ok_or_else(|| site.not_modelled(index))
}

/// `[file]Sheet` of `sheet`, quoted as a reference names it when it must be
/// (`'[my-book.xlsx]My Sheet'`).
fn qualified_sheet(
    site: &Site<'_>,
    sheet: SheetId,
    sv: &mut EvalServices<'_>,
    index: Option<usize>,
) -> Step<String> {
    let file = facts(site, sv, index)?
        .file()
        .ok_or_else(|| site.not_modelled(index))?;
    let name = sv
        .host()
        .and_then(|host| host.sheet_name(sheet))
        .ok_or_else(|| site.not_modelled(index))?;
    let text = ExcelText::from_interop_assignment(&format!("[{}]{}", file.name, name));
    let quoted = address::quote_sheet_text_if_needed(&text).map_err(Exit::Error)?;
    Ok(String::from_utf16_lossy(&quoted))
}

/// CELL's info types.
#[derive(Clone, Copy)]
enum CellInfo {
    Address,
    Row,
    Col,
    Contents,
    Type,
    Filename,
    Format,
    Color,
    Parentheses,
    Prefix,
    Protect,
    Width,
}

impl CellInfo {
    /// The type `name` names, matched without regard to case and not trimmed.
    fn named(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "address" => CellInfo::Address,
            "row" => CellInfo::Row,
            "col" => CellInfo::Col,
            "contents" => CellInfo::Contents,
            "type" => CellInfo::Type,
            "filename" => CellInfo::Filename,
            "format" => CellInfo::Format,
            "color" => CellInfo::Color,
            "parentheses" => CellInfo::Parentheses,
            "prefix" => CellInfo::Prefix,
            "protect" => CellInfo::Protect,
            "width" => CellInfo::Width,
            _ => return None,
        })
    }

    /// The type that `name` names in the language of a region, from Microsoft's page of CELL in that language
    /// (support.microsoft.com, read 2026-12-24): Excel in German reads `CELL("dateiname")` and in French
    /// `CELL("nomfichier")`, as five public workbooks saved there show.
    fn named_in(id: LocaleId, name: &str) -> Option<Self> {
        let names = match id {
            LocaleId::DeDe | LocaleId::DeCh => [
                "adresse", "spalte", "farbe", "inhalt", "dateiname", "format", "klammern", "präfix", "schutz", "zeile", "typ", "breite",
            ],
            LocaleId::FrFr => [
                "adresse", "col", "couleur", "contenu", "nomfichier", "format", "parentheses", "prefixe", "protege", "ligne", "type", "largeur",
            ],
            LocaleId::EsEs | LocaleId::EsMx | LocaleId::EsCo | LocaleId::EsCl | LocaleId::EsAr => [
                "dirección", "columna", "color", "contenido", "archivo", "formato", "paréntesis", "prefijo", "proteger", "fila", "tipo", "ancho",
            ],
            LocaleId::ItIt => [
                "indirizzo", "col", "colore", "contenuto", "nomefile", "formato", "parentesi", "prefisso", "proteggi", "riga", "tipo", "larghezza",
            ],
            LocaleId::NlNl => [
                "adres", "kolom", "kleur", "inhoud", "bestandsnaam", "notatie", "haakjes", "voorvoegsel", "bescherming", "rij", "type", "breedte",
            ],
            LocaleId::PtBr => [
                "endereço", "col", "cor", "conteúdo", "arquivo", "formato", "parênteses", "prefixo", "proteção", "linha", "tipo", "largura",
            ],
            LocaleId::CsCz => [
                "odkaz", "sloupec", "barva", "obsah", "názevsouboru", "formát", "závorky", "prefix", "zámek", "řádek", "typ", "šířka",
            ],
            LocaleId::SvSe => [
                "adress", "kol", "färg", "innehåll", "filnamn", "format", "parenteser", "prefix", "skydd", "rad", "typ", "bredd",
            ],
            LocaleId::DaDk => [
                "adresse", "kolonne", "farve", "indhold", "filnavn", "format", "parenteser", "præfiks", "beskyt", "række", "type", "bredde",
            ],
            LocaleId::NbNo | LocaleId::NnNo => [
                "adresse", "kol", "farge", "innhold", "filnavn", "format", "parenteser", "prefiks", "beskytt", "rad", "type", "bredde",
            ],
            LocaleId::FiFi => [
                "osoite", "sarake", "väri", "sisältö", "tiedostonimi", "muoto", "sulkeet", "etuliite", "suojaus", "rivi", "tyyppi", "leveys",
            ],
            LocaleId::HuHu => [
                "cím", "oszlop", "szín", "tartalom", "fájlnév", "forma", "zárójelek", "előtag", "védett", "sor", "típus", "széles",
            ],
            LocaleId::RuRu => [
                "адрес", "столбец", "цвет", "содержимое", "имяфайла", "формат", "скобки", "префикс", "защита", "строка", "тип", "ширина",
            ],
            LocaleId::TrTr => [
                "adres", "sütun", "renk", "içerik", "dosyaadı", "biçim", "ayraçlar", "önek", "koruma", "satır", "tip", "genişlik",
            ],
            _ => return None,
        };
        let types = [
            CellInfo::Address,
            CellInfo::Col,
            CellInfo::Color,
            CellInfo::Contents,
            CellInfo::Filename,
            CellInfo::Format,
            CellInfo::Parentheses,
            CellInfo::Prefix,
            CellInfo::Protect,
            CellInfo::Row,
            CellInfo::Type,
            CellInfo::Width,
        ];
        let name = name.to_lowercase();
        names.iter().position(|&known| known == name).map(|at| types[at])
    }
}

/// CELL (dc-uar). The info type is matched without regard to case and is not trimmed
/// (`CELL(" format ",B2)` is #VALUE!). Without a reference CELL reads the active cell of the
/// active sheet, as Excel does when it calculates a workbook it opened (measured: a file saved
/// with Second!D7 active gives `[o.xlsx]Second!$D$7` for `CELL("address")` on Sheet1). The
/// readings behind each type, Excel 16.0.20527 through COM, 2026-10-29 (the dcuar_cell rows):
/// - `address`: `$B$3` on the calling sheet, `[book.xlsx]Sheet2!$B$3` on another, quoted as a
///   reference to it would be.
/// - `filename`: the folder, `[file]` and the sheet's name; empty text for a workbook never
///   saved.
/// - `format`, `color`, `parentheses`: the number format's class ([`cell_info::classify`]).
/// - `prefix`: for a cell holding a text constant, `"` when right aligned, `^` when centred
///   (centre, centre across selection), `\` for fill, and `'` for any other alignment (general,
///   left, justify, distributed); empty text for any other cell (a formula, a number, a logical,
///   an error, a blank cell).
/// - `protect`: 1 for a locked cell, 0 otherwise (hidden does not count).
/// - `width`: the column's width rounded to a whole number of characters, 0 for a hidden column,
///   with whether it is the sheet's default width: the array {width, default}, which a legacy
///   formula intersects to the width.
fn cell(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let name = text_arg(site, a, 0)?.to_string_lossy();
    let info = match CellInfo::named(&name) {
        Some(info) => info,
        None => {
            let region = sv.environment().and_then(|environment| environment.profile).map(|profile| profile.id);
            match region.and_then(|id| CellInfo::named_in(id, &name)) {
                // Excel in another language has letters of its own for these two (German "w" for a value).
                Some(CellInfo::Type | CellInfo::Format) => return Err(site.not_modelled(Some(0))),
                Some(info) => info,
                None => return fail(WorksheetErrorCode::Value),
            }
        }
    };
    // Without a reference, the active cell. A value given for it, an omitted one a formula gives
    // included, never reaches here (`crate::call`'s not_a_reference; `=CELL("row",)` cannot be
    // entered, Excel 16.0.20625, lookup r3b/DEAD).
    // The argument whose facts a refusal names: the reference, or none for the active cell.
    let place = (a.len() >= 2).then_some(1);
    let at = if a.len() < 2 {
        facts(site, sv, None)?
            .active_cell()
            .ok_or_else(|| site.not_modelled(None))?
    } else {
        let at = first_cell(site, a, 1, sv)?;
        // dc-ylr: Excel gives CELL of a reference to a closed workbook #N/A.
        if sv
            .host()
            .is_some_and(|host| host.is_external_sheet(at.sheet()))
        {
            return fail(WorksheetErrorCode::NA);
        }
        at
    };
    let format = |site: &Site<'_>, sv: &mut EvalServices<'_>| -> Step<CellFormatFacts> {
        facts(site, sv, place)?
            .cell_format(at)
            .ok_or_else(|| site.not_modelled(place))
    };
    let class = |site: &Site<'_>, sv: &mut EvalServices<'_>| -> Step<cell_info::FormatClass> {
        let facts = format(site, sv)?;
        let profile = sv
            .environment()
            .and_then(|environment| environment.profile)
            .ok_or_else(|| site.not_modelled(place))?;
        Ok(cell_info::classify(
            &facts.number_format,
            facts.builtin,
            &profile,
        ))
    };
    let text = crate::catalogue::kit::text_value;
    match info {
        CellInfo::Row => s_number(site, at.row() as f64),
        CellInfo::Col => s_number(site, at.column() as f64),
        CellInfo::Address => {
            let caller = sv.host().and_then(|host| host.caller());
            let cell = |key: CellKey| format!("${}${}", column_letters(key.column()), key.row());
            // Of a union, the first area's first cell and then each later area whole: an area
            // of every row as its columns, else one of every column as its rows (Excel
            // 16.0.20625, 2026-12-16: `=CELL("address",(B3:C4,D9:E10))` is "$B$3,$D$9:$E$10",
            // `(D9,B3)` "$D$9,$B$3"; 2026-12-17, lookup r3b/CELLSHEET: `(B3,A1:A1048576)`
            // "$B$3,$A:$A", `(B3,3:5)` "$B$3,$3:$5", `(B3,A:XFD)` "$B$3,$1:$1048576",
            // `(B3,A2:A1048576)` "$B$3,$A$2:$A$1048576", `(A:A,B3)` "$A$1,$B$3").
            let areas = match a.get(1).map(CalcValue::core_ref) {
                Some(CoreRef::Reference(reference)) => reference.areas(),
                _ => &[],
            };
            let mut local = cell(at);
            for area in areas.iter().skip(1) {
                let (first, last) = (area.first(), area.last());
                let every_row = first.row() == 1 && last.row() == MAX_ROWS;
                let every_column = first.column() == 1 && last.column() == MAX_COLUMNS;
                local.push(',');
                local.push_str(&if every_row && !every_column {
                    format!("${}:${}", column_letters(first.column()), column_letters(last.column()))
                } else if every_column {
                    format!("${}:${}", first.row(), last.row())
                } else if area.cell_count() > 1 {
                    format!("{}:{}", cell(first), cell(last))
                } else {
                    cell(first)
                });
            }
            match caller {
                Some(caller) if caller.sheet() == at.sheet() => Ok(text(&local)),
                // The later areas have no sheet's name, whatever sheet they are on (Excel 16.0.20729, engine cases
                // ms-lookuprefs-*).
                Some(_) => {
                    let sheet = qualified_sheet(site, at.sheet(), sv, place)?;
                    Ok(text(&format!("{sheet}!{local}")))
                }
                None => Err(site.not_modelled(place)),
            }
        }
        CellInfo::Filename => {
            let file = facts(site, sv, place)?
                .file()
                .ok_or_else(|| site.not_modelled(place))?;
            let Some(folder) = file.folder else {
                return Ok(text(""));
            };
            let name = sv
                .host()
                .and_then(|host| host.sheet_name(at.sheet()))
                .ok_or_else(|| site.not_modelled(place))?;
            Ok(text(&format!("{folder}[{}]{name}", file.name)))
        }
        CellInfo::Contents => cell_value(site, at, place, sv),
        CellInfo::Type => {
            let value = cell_value(site, at, place, sv)?;
            let kind = match value.core_ref() {
                CoreRef::Empty | CoreRef::Missing => "b",
                CoreRef::Text(_) => "l",
                _ => "v",
            };
            Ok(text(kind))
        }
        CellInfo::Format => Ok(text(&class(site, sv)?.code)),
        CellInfo::Color => s_number(site, if class(site, sv)?.color { 1.0 } else { 0.0 }),
        CellInfo::Parentheses => s_number(
            site,
            if class(site, sv)?.parentheses {
                1.0
            } else {
                0.0
            },
        ),
        CellInfo::Protect => s_number(site, if format(site, sv)?.locked { 1.0 } else { 0.0 }),
        CellInfo::Prefix => {
            let formula = sv
                .host()
                .and_then(|host| host.is_formula(at))
                .ok_or_else(|| site.not_modelled(place))?;
            let value = cell_value(site, at, place, sv)?;
            if formula || !matches!(value.core_ref(), CoreRef::Text(_)) {
                return Ok(text(""));
            }
            let prefix = match format(site, sv)?.horizontal {
                HorizontalAlignment::Right => "\"",
                HorizontalAlignment::Center | HorizontalAlignment::CenterContinuous => "^",
                HorizontalAlignment::Fill => "\\",
                _ => "'",
            };
            Ok(text(prefix))
        }
        CellInfo::Width => {
            let width = facts(site, sv, place)?
                .column_width(at.sheet(), at.column())
                .ok_or_else(|| site.not_modelled(place))?;
            let rounded = (width.characters + 0.5).floor();
            CalcArray::from_rows(vec![vec![
                CalcValue::number(rounded),
                CalcValue::logical(width.default),
            ]])
            .map(CalcValue::array)
            .ok_or_else(|| site.not_modelled(None))
        }
    }
}

fn s_number(site: &Site<'_>, n: f64) -> Step<CalcValue> {
    site.number(n)
}

/// INFO (dc-uar). The type is matched without regard to case and is not trimmed. Measured in
/// Excel 16.0.20527 through COM, 2026-10-29: `directory` is the current folder; `numfile` the
/// number of worksheets in all open workbooks (a hidden one counts, a chart sheet does not); `origin` `$A:` and the
/// top left cell of the calling sheet's window (`$A:$C$5` for a sheet saved scrolled to C5);
/// `osversion`, `release` and `system` the application's facts (`Windows (64-bit) NT 10.00`,
/// `16.0`, `pcdos`); `recalc` `Automatic` or `Manual` (automatic except tables gives
/// `Automatic`); `memavail`, `memused` and `totmem` are #N/A; any other text is #VALUE!.
fn info(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let kind = text_arg(site, a, 0)?.to_string_lossy().to_ascii_lowercase();
    let text = |value: Option<String>| -> Step<CalcValue> {
        value
            .map(|value| crate::catalogue::kit::text_value(&value))
            .ok_or_else(|| site.not_modelled(Some(0)))
    };
    match kind.as_str() {
        "memavail" | "memused" | "totmem" => fail(WorksheetErrorCode::NA),
        "numfile" => {
            let open = sv.host().and_then(|host| host.workbook_facts()).and_then(|facts| facts.open_worksheets());
            match open.or_else(|| sv.host()?.sheet_count()) {
                Some(count) => site.number(f64::from(count)),
                None => Err(site.not_modelled(Some(0))),
            }
        }
        "origin" => {
            let sheet = sv
                .host()
                .and_then(|host| host.caller())
                .map(|caller| caller.sheet())
                .ok_or_else(|| site.not_modelled(Some(0)))?;
            let cell = facts(site, sv, Some(0))?
                .top_left_cell(sheet)
                .ok_or_else(|| site.not_modelled(Some(0)))?;
            text(Some(format!(
                "$A:${}${}",
                column_letters(cell.column()),
                cell.row()
            )))
        }
        "recalc" => {
            let mode = facts(site, sv, Some(0))?
                .calculation_mode()
                .ok_or_else(|| site.not_modelled(Some(0)))?;
            let name = match mode {
                CalculationMode::Manual => "Manual",
                CalculationMode::Automatic | CalculationMode::AutomaticExceptTables => "Automatic",
            };
            text(Some(name.to_owned()))
        }
        "directory" | "osversion" | "release" | "system" => {
            let application = facts(site, sv, Some(0))?
                .application()
                .ok_or_else(|| site.not_modelled(Some(0)))?;
            text(match kind.as_str() {
                "directory" => application.directory,
                "osversion" => application.os_version,
                "release" => application.release,
                _ => application.system,
            })
        }
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// FIELDVALUE: #FIELD!, since no value the model holds is a linked data type (see the module
/// documentation), or the error given as the field name, and else the error given as the value. An
/// omitted value or field is no field (Excel 16.0.20625, sweep280 cfr2 N11 and whole r7 arr1:
/// `=FIELDVALUE(,"price")`, `=FIELDVALUE(3,)` and `=FIELDVALUE(,)` are #FIELD!,
/// `=FIELDVALUE(#N/A,#DIV/0!)` #DIV/0!). An error given as the value is the result since 16.0.20729
/// (functions-missing-arguments, 90 answers: `=FIELDVALUE(1/0,"a")` and `=FIELDVALUE(E1,)` with 1/0
/// in E1 are #DIV/0!), and #FIELD! before ([`Change::FieldValueError`]).
fn fieldvalue(a: &[CalcValue], version: ExcelVersion) -> Step<CalcValue> {
    match a[1].core_ref() {
        CoreRef::Error(code) => fail(code),
        _ if a[0].callable_value().is_some() || !version.has(Change::FieldValueError) => fail(WorksheetErrorCode::Field),
        _ => fail(a[0].as_error().unwrap_or(WorksheetErrorCode::Field)),
    }
}

fn sheet(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // Only a call without its argument asks for the caller's sheet: an omitted value a formula
    // gives is a value that names no sheet (Excel 16.0.20625, lookup r3b/CELLSHEET, 2026-12-17:
    // `=SHEET(IF(TRUE,))`, `=SHEET(CHOOSE(1,))` and `=LAMBDA([x],SHEET(x))()` are #N/A).
    let sheet = if a.is_empty() {
        sv.host()
            .and_then(|host| host.caller())
            .map(|cell| cell.sheet())
    } else {
        match a[0].core_ref() {
            // A LAMBDA is a value that names no sheet (Excel 16.0.20625, 2026-12-16:
            // `=SHEET(LAMBDA(x,x))` and `=SHEETS(LAMBDA(x,x))` are #N/A).
            _ if a[0].callable_value().is_some() => return fail(WorksheetErrorCode::NA),
            CoreRef::Reference(reference) => Some(reference.sheet()),
            CoreRef::Error(code) => return fail(code),
            CoreRef::Text(text) => {
                let name = text.to_string_lossy();
                match sv.host() {
                    Some(host) => match host.sheet_named(&name) {
                        Some(sheet) => Some(sheet),
                        None if host.sheet_count().is_some() => {
                            return fail(WorksheetErrorCode::NA);
                        }
                        None => None,
                    },
                    None => None,
                }
            }
            _ => return fail(WorksheetErrorCode::NA),
        }
    };
    let index = sheet.and_then(|sheet| sv.host().and_then(|host| host.sheet_index(sheet)));
    match index {
        Some(index) => site.number(f64::from(index)),
        // What is not known is the caller's sheet when no argument is given, else the argument's.
        None => Err(site.not_modelled((!a.is_empty()).then_some(0))),
    }
}

fn sheets(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    if !a.is_empty() {
        // The sheets the reference spans: one, or each sheet of a 3-D reference (L3, dc-m3u;
        // Excel 16.0, 2026-10-23: `=SHEETS(Ja:Ma!A1)` is 3).
        if let CoreRef::Reference(reference) = a[0].core_ref() {
            let mut sheets: Vec<_> = reference.areas().iter().map(|area| area.sheet()).collect();
            sheets.sort();
            sheets.dedup();
            return site.number(sheets.len() as f64);
        }
        // A value that is no reference is #N/A, an error value the result, and an omitted value
        // a formula gives #VALUE! (Excel 16.0.20430, 2026-10-25, dc-6au: `=SHEETS(1)`,
        // `=SHEETS("a")`, `=SHEETS({1,2})` and `=SHEETS(A1:A3*1)` are #N/A, `=SHEETS(#REF!)`
        // #REF!; 16.0.20625, lookup r3b/CELLSHEET, 2026-12-17: `=SHEETS(IF(TRUE,))`,
        // `=SHEETS(CHOOSE(1,))` and `=LAMBDA([x],SHEETS(x))()` #VALUE!).
        return match a[0].core_ref() {
            CoreRef::Missing => fail(WorksheetErrorCode::Value),
            CoreRef::Error(code) if a[0].callable_value().is_none() => fail(code),
            _ => fail(WorksheetErrorCode::NA),
        };
    }
    match sv.host().and_then(|host| host.sheet_count()) {
        Some(count) => site.number(f64::from(count)),
        None => Err(site.not_modelled(None)),
    }
}

/// Whether FORMULATEXT shows a formula: Excel 16.0.20625 gives #N/A for one longer than 8,192
/// UTF-16 units as it shows it, its leading `=` included (wh1 and na3, 2026-12-06: 372 terms of
/// 1E20 read back as 8,184 units and are shown; 373, 8,206 units, and 400 are #N/A).
fn shown_length_admitted(text: &str) -> bool {
    text.encode_utf16().count() <= 8192
}

/// A formula's text as the region writes it: `=SUM(1.5,{1.5,2;3,4})` is `=SUM(1,5;{1,5\2;3\4})` where the comma
/// is the decimal separator (Excel 16.0.20625, docs/research/locale-regions-2026-12-23). Quoted text and names,
/// and what stands in brackets, stay as they are, except the commas between a table's bracketed parts.
fn in_region(site: &Site<'_>, text: &str) -> String {
    let decimal = site.number_separators().map_or(".", |(decimal, _)| decimal);
    let (list, column) = site.list_marks();
    if (decimal, list) == (".", ",") {
        return text.to_owned();
    }
    let mut shown = String::with_capacity(text.len());
    let (mut quote, mut brackets, mut array) = (None, 0u32, false);
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if quote.is_some() || matches!(c, '"' | '\'') && brackets == 0 {
            quote = match quote {
                None => Some(c),
                Some(open) if open == c => None,
                open => open,
            };
            shown.push(c);
        } else if brackets > 0 && c == '\'' {
            // An apostrophe in brackets takes the next character as it is.
            shown.push(c);
            shown.extend(rest.next());
        } else if brackets > 0 && !(brackets == 1 && c == ',' && shown.ends_with(']')) {
            match c {
                '[' => brackets += 1,
                ']' => brackets -= 1,
                _ => {}
            }
            shown.push(c);
        } else if c.is_alphabetic() || matches!(c, '_' | '\\') {
            // A name or a function, NORM.DIST too.
            shown.push(c);
            while let Some(c) = rest.next_if(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')) {
                shown.push(c);
            }
        } else {
            match c {
                '[' => brackets = 1,
                '{' => array = true,
                '}' => array = false,
                _ => {}
            }
            match c {
                '.' => shown.push_str(decimal),
                ',' if array => shown.push_str(column),
                ',' => shown.push_str(list),
                _ => shown.push(c),
            }
        }
    }
    shown
}

fn formulatext(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let at = first_cell(site, a, 0, sv)?;
    // Excel 20625 (dc-mlhgn): FORMULATEXT((A5:A6,B1:B2)) spills
    // the formulas of A5 and A6. As in ISFORMULA, take the first area.
    if let CoreRef::Reference(reference) = a[0].core_ref()
        && let Some(area) = reference.areas().first()
        && area.cell_count() > 1
    {
        // A larger range (whole columns) is refused rather than read cell by cell.
        if area.cell_count() > crate::catalogue::information::PER_CELL_LIMIT {
            return Err(site.not_modelled(Some(0)));
        }
        let (rows, cols) = (area.row_count() as usize, area.column_count() as usize);
        // dc-ylr: a reference to a closed workbook is #N/A in every cell.
        let cells = if sv
            .host()
            .is_some_and(|host| host.is_external_sheet(area.sheet()))
        {
            vec![CalcValue::error(WorksheetErrorCode::NA); rows * cols]
        } else {
            match sv.host().and_then(|host| host.formula_texts(*area)) {
                Some(texts) => texts
                    .into_iter()
                    .map(|text| match text {
                        Some(text) if shown_length_admitted(&text) => crate::catalogue::kit::text_value(&in_region(site, &text)),
                        _ => CalcValue::error(WorksheetErrorCode::NA),
                    })
                    .collect(),
                None => return Err(site.not_modelled(Some(0))),
            }
        };
        return CalcArray::new(crate::value::ArrayShape { rows, cols }, cells)
            .map(CalcValue::array)
            .ok_or_else(|| site.not_modelled(Some(0)));
    }
    // dc-ylr: Excel gives FORMULATEXT of a reference to a closed workbook #N/A.
    if sv
        .host()
        .is_some_and(|host| host.is_external_sheet(at.sheet()))
    {
        return fail(WorksheetErrorCode::NA);
    }
    match sv.host().and_then(|host| host.formula_text(at)) {
        Some(Some(text)) if shown_length_admitted(&text) => Ok(crate::catalogue::kit::text_value(&in_region(site, &text))),
        Some(_) => fail(WorksheetErrorCode::NA),
        None => Err(site.not_modelled(Some(0))),
    }
}

fn address_fn(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let given = |i: usize| a.get(i).is_some_and(|v| !v.is_missing());
    let row = if a[0].is_missing() {
        0
    } else {
        address::address_integer(site.whole_number_argument(0, &a[0])?)
    };
    // An omitted column is #VALUE!, but only after the later arguments' errors (Excel 16.0.20625,
    // 2026-12-16: `=ADDRESS(1,,#DIV/0!)` is #DIV/0!, `=ADDRESS(1,,4,FALSE)` #VALUE!).
    let col = if a[1].is_missing() {
        None
    } else {
        Some(address::address_integer(site.whole_number_argument(1, &a[1])?))
    };
    let abs = if given(2) {
        address::address_integer(site.whole_number_argument(2, &a[2])?)
    } else {
        1
    };
    // a1 is read as IF reads its condition (Excel 16.0.20625, 2026-12-16: 2^-1024 is A1 style,
    // 2^-1027 and 2^-1028, reached by subtraction, are R1C1, as IF reads them FALSE, and "x" is
    // #VALUE!).
    let a1 = if given(3) {
        site.argument(3, coerce::logical(&a[3]))?
    } else {
        true
    };
    let sheet_text = if given(4) {
        Some(text_arg(site, a, 4)?)
    } else {
        None
    };
    let Some(col) = col.filter(|_| (1..=4).contains(&abs)) else {
        return fail(WorksheetErrorCode::Value);
    };
    address::format_address_body(row, col, abs as usize, a1, sheet_text.as_ref())
        .map(CalcValue::text)
        .map_err(Exit::Error)
}

/// TRANSPOSE turns rows into columns and keeps every element as it is: a blank cell of a range
/// stays blank, an error stays that error and a function stays a function. What is not an array
/// is one value: a blank one is 0, whether a blank cell or a blank a function gave (lookup r12 A14:
/// `=TRANSPOSE(IFERROR(Z1,1))&"|"` over a blank Z1 is "0|"), and a number,
/// text, logical or error comes back as it is, while a function becomes a one-element array, the
/// array a function given where an array is taken is. Excel 16.0.20625 (lookup r3b/TRANSPOSE,
/// 2026-12-17): `=TRANSPOSE(A1:A3)&"|"` over 5, a blank and #DIV/0! is {"5|","|",#DIV/0!},
/// `=TRANSPOSE(VSTACK(A2))&"|"` "|", `=TYPE(TRANSPOSE(A2))` 1 and `=TRANSPOSE(A2)&"|"` "0|",
/// `=TYPE(TRANSPOSE(5))` 1, `=TYPE(TRANSPOSE({5}))` 64, `=TYPE(TRANSPOSE(SUM))` 64 and
/// `=INDEX(TRANSPOSE(HSTACK(SUM,MAX)),2,1)({1,5})` 5.
fn transpose(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let given = match a[0].core_ref() {
        _ if a[0].callable_value().is_some() => CalcValue::array(CalcArray::from_scalar(a[0].clone())),
        CoreRef::Missing => CalcValue::missing(),
        _ => super::kit::as_result(site, a, 0, sv)?,
    };
    let CoreRef::Array(array) = given.core_ref() else {
        return Ok(match given.core_ref() {
            CoreRef::Empty | CoreRef::Missing if given.callable_value().is_none() => CalcValue::number(0.0),
            _ => given,
        });
    };
    let shape = array.shape();
    let transposed = (0..shape.cols)
        .map(|c| (0..shape.rows).map(|r| array.get(r, c).expect("a cell").clone()).collect())
        .collect();
    CalcArray::from_rows(transposed)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

/// A data field's or field's name as text. Half a surrogate pair is a character no pivot name
/// holds whole, read as U+FFFD, so the name matches nothing rather than being refused.
fn pivot_name(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<String> {
    let units = site.text(index, value)?;
    Ok(String::from_utf16_lossy(&units))
}

/// The value of the pivot cell a lookup found, or its worksheet error. A lookup the host does not
/// model (a calculated item, a filter or legacy name it cannot match) is the typed not-modelled
/// refusal, naming the pivot table argument `index`; the pivot was read.
fn pivot_cell(
    site: &Site<'_>,
    lookup: crate::PivotLookup,
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    match lookup {
        crate::PivotLookup::Cell(at) => cell_value(site, at, Some(index), sv),
        crate::PivotLookup::Error(e) => Err(Exit::Error(e)),
        crate::PivotLookup::NotModelled => Err(site.not_modelled(Some(index))),
    }
}

// Excel documents visible pivot cells, caption or base field names and #REF for absent data:
// https://support.microsoft.com/en-us/excel/functions/getpivotdata-function
fn getpivotdata(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // Excel 16.0.20625 (dc-mlhgn): direct errors in either leading argument
    // and errors in field names propagate before either pivot lookup. Keep
    // references intact here. Items are inspected only during the lookup.
    // A LAMBDA there is #VALUE! (Excel 16.0.20625, 2026-12-16: `=GETPIVOTDATA(LAMBDA(x,x),A1)` and
    // `=GETPIVOTDATA("Sales",LAMBDA(x,x))`).
    for arg in &a[..2] {
        if arg.callable_value().is_some() {
            return fail(WorksheetErrorCode::Value);
        }
        if let CoreRef::Error(e) = arg.core_ref() {
            return Err(Exit::Error(e));
        }
    }
    let mut filters = Vec::new();
    for index in (2..a.len()).step_by(2) {
        let field = pivot_name(site, index, &a[index])?;
        let item = a.get(index + 1).ok_or(Exit::Error(WorksheetErrorCode::Ref))?;
        filters.push((field, item.clone()));
    }
    // A reference first is the legacy order (pivot table, name), never a data field read from
    // the cell (the M3 oracle's (PvOne!$B$3,PvOne!$A$3) is #N/A although B3 holds "Sum of Amount"
    // and ("Sum of Amount",PvOne!$A$3) is 7162.75). It is #REF! when it touches no pivot table
    // (Excel 16.0.20625: GETPIVOTDATA(A1:B2,"Sales"), (A1,"Sales East"), (B2,B1), (C1,A1,"Reg",A5)
    // and ((A1:A2,A3:A4),"East") in a workbook with no pivot table, lxb1 2026-12-08 and cfr2 B20);
    // at a pivot table the host looks up the name, a cell's text when the name is a reference. A
    // host that cannot say whether a pivot table is there gives no answer: the call is refused.
    if let CoreRef::Reference(first) = a[0].core_ref() {
        let host = sv.host().ok_or_else(|| site.not_modelled(Some(0)))?;
        match host.pivot_table_at(first.areas()) {
            Some(true) => {}
            Some(false) => return fail(WorksheetErrorCode::Ref),
            None => return Err(site.not_modelled(Some(0))),
        }
        // The legacy form takes the name alone; what further pairs do at a pivot is not measured.
        if a.len() > 2 {
            return Err(site.not_modelled(Some(2)));
        }
        let name = match a[1].core_ref() {
            CoreRef::Reference(named) => match named.areas() {
                [cell] if cell.cell_count() == 1 => cell_value(site, cell.first(), Some(1), sv)?,
                _ => return Err(site.not_modelled(Some(1))),
            },
            _ => a[1].clone(),
        };
        let name = pivot_name(site, 1, &name)?;
        let lookup = sv
            .host()
            .ok_or_else(|| site.not_modelled(Some(0)))?
            .pivot_legacy_cell(&name, first.areas());
        return pivot_cell(site, lookup, 0, sv);
    }
    let name = pivot_name(site, 0, &a[0])?;
    let CoreRef::Reference(reference) = a[1].core_ref() else {
        return Err(Exit::Error(WorksheetErrorCode::Ref));
    };
    let lookup = sv
        .host()
        .ok_or_else(|| site.not_modelled(None))?
        .pivot_data_cell(&name, reference.areas(), &filters);
    pivot_cell(site, lookup, 1, sv)
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    // CELL's and FORMULATEXT's reference takes only an operand that may give one (dc-mx3x, Excel
    // 16.0.20527, 2026-11-07, Formula2 and Formula alike): `=CELL("row",2)`, `=CELL("row",{1,2})`,
    // `=CELL("row",1+1)` and `=FORMULATEXT(2)` are refused, `=CELL("row",B1)`,
    // `=CELL("row",INDEX(B1:B3,0))`, `=CELL("row")` and `=FORMULATEXT(B1)` enter. SHEET's and
    // SHEETS's take any operand: `=SHEET(2)` and `=SHEETS(2)` enter.
    1 cell_fn |s, a, sv| { cell(s, a, sv) }
    2 info_fn |s, a, sv| { info(s, a, sv) }
    3 sheet_fn |s, a, sv| { sheet(s, a, sv) }
    4 sheets_fn |s, a, sv| { sheets(s, a, sv) }
    5 formulatext_fn |s, a, sv| { formulatext(s, a, sv) }
    6 address_entry |s, a, sv| { address_fn(s, a) }
    7 getpivotdata_fn |s, a, sv| {
        getpivotdata(s,a,sv)
    }
    // dc-o9r: TRANSPOSE intersects a reference even below an array place.
    8 transpose_fn |s, a, sv| { transpose(s, a, sv) }
    // dc-b1l, Excel 16.0.20430, 2026-10-27: ROWS(FIELDVALUE({1,2;3,4},"x"))
    // is read back with @ before the array, as is a range at the same place;
    // ROWS(A1:A3*1) lifts the range instead.
    9 fieldvalue_fn |s, a, sv| { fieldvalue(a, sv.excel_version()) }
}

#[cfg(test)]
mod getpivotdata_tests {
    use crate::call::{HostFacts, PreparedArguments};
    use crate::value::{CalcValue, CellKey, ExcelText, GridArea, IdAllocator, NumericMode, ReferenceLike, SheetId, WorksheetErrorCode};
    use crate::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};

    /// A workbook that has a pivot table or none; every cell holds 1E20 added `.1` times as Excel
    /// shows it (100000000000000000000+...).
    struct Host(bool, usize);

    impl HostFacts for Host {
        fn pivot_data_cell(&mut self, _: &str, _: &[GridArea], _: &[(String, CalcValue)]) -> crate::PivotLookup {
            crate::PivotLookup::Error(WorksheetErrorCode::Ref)
        }
        fn pivot_table_at(&mut self, _: &[GridArea]) -> Option<bool> {
            Some(self.0)
        }
        fn pivot_legacy_cell(&mut self, name: &str, _: &[GridArea]) -> crate::PivotLookup {
            if name == "Sales" {
                crate::PivotLookup::Error(WorksheetErrorCode::NA)
            } else {
                crate::PivotLookup::NotModelled
            }
        }
        fn is_external_sheet(&mut self, _: SheetId) -> bool {
            false
        }
        fn sheet_named(&mut self, _: &str) -> Option<SheetId> {
            None
        }
        fn sheet_name(&mut self, _: SheetId) -> Option<String> {
            None
        }
        fn workbook_facts(&mut self) -> Option<std::sync::Arc<dyn crate::WorkbookFacts>> {
            None
        }
        fn caller(&mut self) -> Option<CellKey> {
            None
        }
        fn is_formula(&mut self, _: CellKey) -> Option<bool> {
            None
        }
        fn formula_text(&mut self, _: CellKey) -> Option<Option<String>> {
            Some(Some(format!("={}", vec!["100000000000000000000"; self.1].join("+"))))
        }
        fn sheet_index(&mut self, _: SheetId) -> Option<u32> {
            None
        }
        fn sheet_count(&mut self) -> Option<u32> {
            None
        }
    }

    struct Given(Vec<CalcValue>);

    impl PreparedArguments for Given {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    /// Excel 16.0.20625 (lxb1 2026-12-08, Touchstone sheet cases; the M3 pivot oracle): a reference
    /// first is #REF! in a workbook with no pivot table there and #N/A at a pivot table.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn getpivotdata_with_a_reference_first_is_ref_without_a_pivot_table() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let area = |r1, c1, r2, c2| {
            CalcValue::reference(ReferenceLike::area(
                GridArea::new(CellKey::new(sheet, r1, c1).unwrap(), CellKey::new(sheet, r2, c2).unwrap()).unwrap(),
            ))
        };
        let sales = CalcValue::text(ExcelText::from_interop_assignment("Sales"));
        let call = |pivot: bool, args: Vec<CalcValue>| {
            let mode = NumericMode::Fast;
            let mut host = Host(pivot, 0);
            let target = catalogue().resolve_surface(Notation::Call, "GETPIVOTDATA").unwrap();
            invoke(target, &mut Given(args), &mut EvalServices::new(&mode).with_host(&mut host), &mut FunctionCallScratch::new())
        };
        let error = |code| Ok(CalcValue::error(code));
        assert_eq!(call(false, vec![area(1, 1, 2, 2), sales.clone()]), error(WorksheetErrorCode::Ref));
        assert_eq!(call(false, vec![area(2, 2, 2, 2), area(1, 2, 1, 2)]), error(WorksheetErrorCode::Ref));
        // Touchstone 16.0.20625, dc-mlhgn. A direct error in the pivot argument wins
        // over a field error. An item error does not preempt the next field or lookup.
        let cell = area(1, 1, 1, 1);
        let div = CalcValue::error(WorksheetErrorCode::Div0);
        let na = CalcValue::error(WorksheetErrorCode::NA);
        assert_eq!(call(false, vec![cell.clone(), div.clone()]), error(WorksheetErrorCode::Div0));
        assert_eq!(call(false, vec![div.clone(), na.clone(), sales.clone()]), error(WorksheetErrorCode::Div0));
        assert_eq!(call(false, vec![cell.clone(), na.clone(), div.clone(), sales.clone()]), error(WorksheetErrorCode::NA));
        assert_eq!(call(false, vec![sales.clone(), cell.clone(), na.clone()]), error(WorksheetErrorCode::NA));
        assert_eq!(call(false, vec![cell.clone(), sales.clone(), div.clone(), na.clone()]), error(WorksheetErrorCode::Div0));
        assert_eq!(
            call(false, vec![sales.clone(), sales.clone(), sales.clone(), na.clone(), div.clone(), na.clone()]),
            error(WorksheetErrorCode::Div0),
        );
        assert_eq!(call(false, vec![cell.clone(), cell, sales.clone(), na]), error(WorksheetErrorCode::Ref));
        // At a pivot table the legacy name is the host's to look up: its miss is the answer,
        // what it cannot match is refused, and so are further pairs.
        assert_eq!(call(true, vec![area(3, 1, 3, 1), sales.clone()]), error(WorksheetErrorCode::NA));
        assert!(call(true, vec![area(3, 1, 3, 1), CalcValue::text(ExcelText::from_interop_assignment("East"))]).is_err());
        assert!(call(true, vec![area(3, 1, 3, 1), sales.clone(), sales.clone(), sales]).is_err());
        // Half of U+1F600 as the data field or a field name matches no pivot name: the host's
        // #REF! for absent data, not a refusal.
        let half = CalcValue::text(ExcelText::from_utf16_code_units(vec![0xD83D]));
        assert_eq!(call(false, vec![half.clone(), area(1, 1, 1, 1)]), error(WorksheetErrorCode::Ref));
        assert_eq!(
            call(false, vec![CalcValue::text(ExcelText::from_interop_assignment("Sales")), area(1, 1, 1, 1), half.clone(), half]),
            error(WorksheetErrorCode::Ref),
        );
        // With no host to say whether a pivot table is there, a reference first is refused.
        let mode = NumericMode::Fast;
        let target = catalogue().resolve_surface(Notation::Call, "GETPIVOTDATA").unwrap();
        let alone = invoke(
            target,
            &mut Given(vec![area(1, 1, 1, 1), CalcValue::text(ExcelText::from_interop_assignment("Sales"))]),
            &mut EvalServices::new(&mode),
            &mut FunctionCallScratch::new(),
        );
        assert!(alone.is_err(), "{alone:?}");
    }
    /// Excel 16.0.20625 (wh1 and na3, 2026-12-06): FORMULATEXT shows 372 terms of 1E20 (8,184
    /// units) and is #N/A for 373 (8,206 units).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulatext_is_na_past_8192_units() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let cell = CalcValue::reference(ReferenceLike::cell(CellKey::new(sheet, 1, 1).unwrap()));
        let call = |terms: usize| {
            let mode = NumericMode::Fast;
            let mut host = Host(false, terms);
            let target = catalogue().resolve_surface(Notation::Call, "FORMULATEXT").unwrap();
            invoke(target, &mut Given(vec![cell.clone()]), &mut EvalServices::new(&mode).with_host(&mut host), &mut FunctionCallScratch::new())
        };
        let shown = call(372).unwrap();
        assert_eq!(shown.as_text().map(|t| t.len_utf16_code_units()), Some(8184));
        assert_eq!(call(373), Ok(CalcValue::error(WorksheetErrorCode::NA)));
    }
}
