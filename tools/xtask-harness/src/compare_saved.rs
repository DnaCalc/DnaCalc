//! Optional Excel-saved reference. It uses the ordinary judge and the same
//! calculated results, and never changes the live-capture verdict or denominator.
use calc_doc::XmlEvent;
use calc_host::value::CellKey;
use calc_host::{HostState, MemorySource, OpenPolicy};
use calc_verdict::{
    Acquisition, CacheCellType, CaptureRecord, CellObservation, Observation, SavedCache,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

pub(crate) const WORKBOOK_CONTEXTS: [(&str, &str); 5] = [
    ("manual_calculation", "manual calculation"),
    ("iterative_calculation", "iterative calculation"),
    ("external_links", "external workbook links"),
    ("unqualified", "no workbook qualification"),
    ("unknown", "workbook context unavailable"),
];

fn workbook_context(host: &HostState) -> &'static str {
    let source = host.loaded();
    let definitions = source.model().definitions();
    if source.calc_mode() == calc_doc::CalcMode::Manual {
        "manual_calculation"
    } else if definitions.iteration().enabled() {
        "iterative_calculation"
    } else if definitions.external_books().next().is_some() {
        "external_links"
    } else {
        "unqualified"
    }
}

pub(crate) fn unavailable(capture: &CaptureRecord, reason: &str) -> (CaptureRecord, Value) {
    let mut record = capture.clone();
    record.acquisition = Acquisition::FileCacheReplay;
    record.observations.clear();
    (record, json!({"unavailable":reason}))
}

/// Provenance is an explicit, hash-bound assertion by the caller, supported by
/// retained save evidence. Excel metadata alone is insufficient: DNA saves and
/// deliberately patched probe inputs can retain that metadata.
pub(crate) fn reference(
    bytes: &[u8],
    host: &HostState,
    capture: &CaptureRecord,
    origin: Option<&Value>,
) -> Result<(CaptureRecord, Value), String> {
    let mut record = capture.clone();
    record.acquisition = Acquisition::FileCacheReplay;
    record.observations.clear();
    if let Some(session) = &mut record.session {
        session.operations = vec!["read Excel-saved values; no Excel execution".into()];
        session.saved.clear();
        session.reopened.clear();
    }
    let mut info = json!({"rule":"supplemental Excel-saved oracle, only without a live answer; exact package provenance and Excel metadata required; volatile formulas and their readers excluded; saved decimals are not live binary64 observations",
        "source":capture.source,"origin":origin,"excluded":{},
        "workbook_context": workbook_context(host)});
    let Some(origin) = origin else {
        info["unavailable"] = json!("no attested Excel-save lineage for these package bytes");
        return Ok((record, info));
    };
    let document = calc_doc::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
    )
    .map_err(|e| e.to_string())?;
    let package = document.package();
    let app = package
        .read_xml("docProps/app.xml")
        .map_err(|e| e.to_string())?;
    let mut application = String::new();
    let mut version = String::new();
    let mut field = String::new();
    let mut reader = app.reader();
    while let Some(event) = reader.next_event().map_err(|e| e.to_string())? {
        match event {
            XmlEvent::Start(e) => field = e.name.local.to_string(),
            XmlEvent::Text(t) if field == "Application" => application.push_str(&t),
            XmlEvent::Text(t) if field == "AppVersion" => version.push_str(&t),
            XmlEvent::End(_) => field.clear(),
            _ => {}
        }
    }
    let workbook = package
        .read_xml(host.loaded().workbook_part())
        .map_err(|e| e.to_string())?;
    let mut file_version = json!({});
    let mut reader = workbook.reader();
    while let Some(event) = reader.next_event().map_err(|e| e.to_string())? {
        if let XmlEvent::Start(e) = event
            && e.name.local == "fileVersion"
        {
            for attribute in e.attributes {
                if attribute.name.namespace.is_none() {
                    file_version[attribute.name.local.as_str()] = json!(attribute.value);
                }
            }
        }
    }
    info["metadata"] =
        json!({"application":application,"app_version":version,"file_version":file_version});
    if application != "Microsoft Excel"
        || version.is_empty()
        || file_version["appName"] != "xl"
        || file_version["rupBuild"].as_str().is_none_or(str::is_empty)
        || origin["application"] != application
        || origin["app_version"] != version
        || origin["file_version"] != file_version
        || !origin["evidence"].is_object()
    {
        info["unavailable"] =
            json!("Excel application/version metadata does not agree with the attested save");
        return Ok((record, info));
    }
    // Without a saved NOW() or TODAY(), the time that the manifest gives, such as the file's own time of saving.
    let clock = clock(bytes).or_else(|| origin["clock"].as_f64());
    info["clock"] = json!(clock);
    info["culture"] = origin["culture"].clone();
    let mut caches = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    let mut opaque = BTreeSet::new();
    let mut formulas = BTreeMap::new();
    for sheet in host.loaded().sheets() {
        // A workbook can list a sheet that it has no part for: a module of Excel 95 after a conversion.
        if package.part(sheet.part().name()).is_none() {
            continue;
        }
        let xml = package
            .read_xml(sheet.part().name())
            .map_err(|e| e.to_string())?;
        let mut cell = None;
        let mut kind = None;
        let mut value = None;
        let mut reading = false;
        let mut text: Option<String> = None;
        let mut group = None;
        let mut dirty = false;
        let mut shared = BTreeMap::<String, String>::new();
        let mut reader = xml.reader();
        while let Some(event) = reader.next_event().map_err(|e| e.to_string())? {
            match event {
                XmlEvent::Start(e) if e.name.local == "c" => {
                    cell = e
                        .attribute("r")
                        .and_then(a1)
                        .and_then(|(r, c)| CellKey::new(sheet.id(), r, c).ok());
                    kind = match e.attribute("t").unwrap_or("n") {
                        "n" => Some(CacheCellType::Number),
                        "b" => Some(CacheCellType::Logical),
                        "e" => Some(CacheCellType::Error),
                        "str" => Some(CacheCellType::Text),
                        _ => None,
                    };
                    value = None;
                    // vm can turn a raw #VALUE! token into #SPILL! or #CALC!.
                    // A lexical <v> alone does not reconstruct that rich value.
                    if e.attribute("vm").is_some() {
                        opaque.extend(cell);
                    }
                }
                XmlEvent::Start(e) if e.name.local == "f" => {
                    if e.attribute("t") == Some("dataTable") {
                        excluded.extend(cell);
                    }
                    dirty = e.attribute("ca").is_some_and(|v| v == "1" || v == "true");
                    text = Some(String::new());
                    group = (e.attribute("t") == Some("shared"))
                        .then(|| e.attribute("si").unwrap_or("").to_owned());
                }
                XmlEvent::End(e) if e.local == "f" => {
                    let mut own = text.take().unwrap_or_default();
                    if let Some(group) = group.take() {
                        if own.is_empty() {
                            own = shared.get(&group).cloned().unwrap_or_default();
                        } else {
                            shared.insert(group, own.clone());
                        }
                    }
                    if let Some(cell) = cell {
                        if dirty && !saved_volatile_is_comparable(&own, clock.is_some(), file(origin).is_some()) {
                            excluded.insert(cell);
                        }
                        formulas.insert(cell, own);
                    }
                }
                XmlEvent::Text(t) if text.is_some() => {
                    if let Some(f) = &mut text {
                        f.push_str(&t);
                    }
                }
                XmlEvent::Start(e) if e.name.local == "v" => {
                    reading = true;
                    value = Some(String::new());
                }
                XmlEvent::Text(t) if reading => {
                    if let Some(v) = &mut value {
                        v.push_str(&t);
                    }
                }
                XmlEvent::End(e) if e.local == "v" => reading = false,
                XmlEvent::End(e) if e.local == "c" => {
                    if let Some((at, cache)) =
                        cell.zip(kind)
                            .zip(value.as_deref())
                            .and_then(|((at, kind), value)| {
                                SavedCache::new(kind, value).ok().map(|cache| (at, cache))
                            })
                    {
                        caches.insert(at, cache);
                    }
                    cell = None;
                }
                _ => {}
            }
        }
    }
    // Use the application's bound graph, including names and dynamic reads.
    // Exclude every reader of a volatile or explicitly dirty source, rather
    // than inspecting only the target's formula text.
    excluded.extend(host.volatile_formula_cells().into_iter().filter(|at| {
        !formulas
            .get(at)
            .is_some_and(|text| saved_volatile_is_comparable(text, clock.is_some(), file(origin).is_some()))
    }));
    excluded.extend(opaque.iter().copied());
    let mut pending: VecDeque<_> = excluded.iter().copied().collect();
    while let Some(at) = pending.pop_front() {
        if let Some(area) = host.spill_area(at) {
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    let child = CellKey::new(at.sheet(), row, column)
                        .expect("published spill is in the grid");
                    if excluded.insert(child) {
                        pending.push_back(child);
                    }
                }
            }
        }
        for reader in host.dependents(at) {
            if excluded.insert(reader) {
                pending.push_back(reader);
            }
        }
    }
    let live: BTreeSet<_> = capture
        .observations
        .iter()
        .filter(|o| matches!(o.observation, Observation::ExcelRaw(_)))
        .map(|o| &o.cell)
        .collect();
    let sheets: BTreeMap<_, _> = host
        .sheets()
        .iter()
        .map(|s| (s.name().text().to_string_lossy(), s.id()))
        .collect();
    let mut reasons = BTreeMap::<String, u64>::new();
    for formula in &capture.formulas {
        let at = sheets
            .get(formula.cell.sheet())
            .and_then(|id| CellKey::new(*id, formula.cell.row(), formula.cell.column()).ok());
        let reason = if live.contains(&formula.cell) {
            Some("live-answer-exists")
        } else if at.is_some_and(|at| opaque.contains(&at)) {
            Some("unclassified-value-metadata")
        } else if at.is_none_or(|at| excluded.contains(&at)) {
            Some("volatile-dirty-or-unclassified-dependency")
        } else if formula.dynamic_array
            || at.is_some_and(|at| host.spill_area(at).is_some_and(|a| a.cell_count() > 1))
        {
            Some("array-shape-not-a-scalar-cache")
        } else {
            None
        };
        if let Some(reason) = reason {
            *reasons.entry(reason.into()).or_default() += 1;
            continue;
        }
        if let Some(cache) = at.and_then(|at| caches.get(&at)) {
            record.observations.push(CellObservation {
                cell: formula.cell.clone(),
                observation: Observation::ExcelSavedCache(cache.clone()),
            });
        } else {
            *reasons.entry("no-typed-xml-value".into()).or_default() += 1;
        }
    }
    info["reference_cells"] = json!(record.observations.len());
    info["excluded"] = json!(reasons);
    Ok((record, info))
}

/// The file that the manifest says Excel had open, for CELL: `{"folder":"C:\\Files\\","name":"Book.xlsx"}`.
pub(crate) fn file(origin: &Value) -> Option<calc_fml::WorkbookFile> {
    let file = &origin["file"];
    Some(calc_fml::WorkbookFile {
        folder: file["folder"].as_str().map(str::to_owned),
        name: file["name"].as_str()?.to_owned(),
    })
}

/// The serial date and time the calculation that filled the saved values read, from the values saved
/// for cells whose whole formula is `NOW()` or, without one, `TODAY()`. Excel recalculates every
/// volatile formula in every automatic calculation, so they all hold one instant; `None` where there
/// is no such cell or they disagree (a manual workbook calculated in parts).
pub(crate) fn clock(bytes: &[u8]) -> Option<f64> {
    let document = calc_doc::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
    )
    .ok()?;
    let package = document.package();
    let (mut now, mut today, mut dates_from_1904) = (Vec::new(), Vec::new(), false);
    for part in package.parts() {
        let name = part.name().to_string();
        let workbook = name.ends_with("xl/workbook.xml");
        if !workbook && !(name.contains("xl/worksheets/") && name.ends_with(".xml")) {
            continue;
        }
        let Ok(xml) = package.read_xml(part.name()) else {
            continue;
        };
        let (mut formula, mut value, mut field) = (String::new(), String::new(), String::new());
        let mut reader = xml.reader();
        while let Ok(Some(event)) = reader.next_event() {
            match event {
                XmlEvent::Start(e) => {
                    field = e.name.local.to_string();
                    if workbook && field == "workbookPr" {
                        dates_from_1904 |= matches!(e.attribute("date1904"), Some("1" | "true"));
                    }
                    if field == "c" {
                        formula.clear();
                        value.clear();
                    }
                }
                XmlEvent::Text(t) if field == "f" => formula.push_str(&t),
                XmlEvent::Text(t) if field == "v" => value.push_str(&t),
                XmlEvent::End(e) => {
                    field.clear();
                    if e.local == "c"
                        && let Ok(number) = value.parse::<f64>()
                    {
                        let formula = formula.trim().trim_start_matches('+');
                        if formula.eq_ignore_ascii_case("NOW()") {
                            now.push(number);
                        } else if formula.eq_ignore_ascii_case("TODAY()") {
                            today.push(number);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let clock = *now.first().or(today.first())?;
    let agree = now.iter().all(|n| *n == clock) && today.iter().all(|t| *t == clock.floor());
    // The engine's clock counts from 1900 whatever the workbook's date system.
    let since_1900 = if dates_from_1904 { 1462.0 } else { 0.0 };
    agree.then_some(clock + since_1900)
}

/// Whether the saved value of a volatile formula can be compared: OFFSET and INDIRECT depend on the
/// workbook alone, NOW and TODAY on the clock the workbook shows. RAND and its kin, CELL and INFO
/// depend on what the file does not hold, and so may a formula volatile through a name or an add-in.
fn saved_volatile_is_comparable(formula: &str, clock: bool, file: bool) -> bool {
    let mut known = false;
    let upper = formula.to_ascii_uppercase();
    let mut word = String::new();
    for c in upper.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            word.push(c);
            continue;
        }
        if c == '(' {
            match word.as_str() {
                "OFFSET" | "INDIRECT" => known = true,
                "NOW" | "TODAY" if clock => known = true,
                "CELL" if file => known = true,
                "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "_XLFN.RANDARRAY"
                | "CELL" | "INFO" => return false,
                _ => {}
            }
        }
        word.clear();
    }
    known
}

fn a1(text: &str) -> Option<(u32, u32)> {
    let split = text.find(|c: char| !c.is_ascii_uppercase())?;
    let (letters, digits) = text.split_at(split);
    let column = letters.bytes().try_fold(0u32, |n, b| {
        n.checked_mul(26)?.checked_add(u32::from(b - b'A' + 1))
    })?;
    Some((digits.parse().ok()?, column))
}
