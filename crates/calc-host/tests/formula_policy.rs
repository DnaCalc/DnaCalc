//! dc-hk7im: formula routes (RTD, WEBSERVICE, IMAGE, IMPORTCSV, IMPORTTEXT, live external links)
//! take the execution-policy decision and write the shared audit log, including in a workbook
//! with no macro at all.

#[allow(dead_code)]
mod chost_m1_1_support;

use calc_func::{FetchReply, FetchRequest, FetchRoute, ImportRoute};
use calc_host::value::{CalcValue, CellKey, CoreRef, WorksheetErrorCode};
use calc_host::{
    CalcMode, FormulaPolicy, HostOptions, HostProgress, HostSession, HostState, MemorySource,
    OpenPolicy, PackageRead, ProjectedValue, ProjectionRequest, RtdConnection, RtdConnector,
    RtdLease, SkinIntent, TopicKey, Unobserved, WorkBudget, calculate_full, project, step,
};
use calc_object_model::descriptor::Capability;
use chost_m1_1_support::stored_zip;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Debug, Default)]
struct CountingRtd {
    calls: Rc<Cell<usize>>,
}

impl RtdConnector for CountingRtd {
    fn connect(
        &self,
        _topic: &TopicKey,
        _caller: CellKey,
        _declared: bool,
    ) -> Result<RtdConnection, String> {
        self.calls.set(self.calls.get() + 1);
        Ok(RtdConnection {
            lease: RtdLease(1),
            provisional: Some((1, CalcValue::number(99.0))),
        })
    }
}

#[derive(Debug, Default)]
struct CountingFetch {
    calls: Rc<Cell<usize>>,
}

impl FetchRoute for CountingFetch {
    fn begin(&self, _request: FetchRequest) -> u64 {
        let id = self.calls.get() as u64 + 1;
        self.calls.set(self.calls.get() + 1);
        id
    }
}

#[derive(Debug, Default)]
struct CountingImport {
    calls: Rc<Cell<usize>>,
}

impl ImportRoute for CountingImport {
    fn read(&self, _path: &str) -> Option<Vec<u8>> {
        self.calls.set(self.calls.get() + 1);
        Some(b"42\n".to_vec())
    }
}

fn blank_workbook() -> Vec<u8> {
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{MAIN}"><sheetData/></worksheet>"#
    );
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let book = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{MAIN}" xmlns:r="{R}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let book_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
    );
    stored_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", book_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])
}

fn external_link_workbook(target: &str) -> Vec<u8> {
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1"><f>[1]Sheet1!A1</f></c></row></sheetData></worksheet>"#
    );
    let link1 = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><externalLink xmlns="{MAIN}" xmlns:r="{R}"><externalBook r:id="rId1"><sheetNames><sheetName val="Sheet1"/></sheetNames><sheetDataSet><sheetData sheetId="0"><row r="1"><cell r="A1"><v>111</v></cell></row></sheetData></sheetDataSet></externalBook></externalLink>"#
    );
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/externalLinks/externalLink1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml"/></Types>"#;
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let book = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{MAIN}" xmlns:r="{R}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets><externalReferences><externalReference r:id="rId2"/></externalReferences></workbook>"#
    );
    let book_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{R}/externalLink" Target="externalLinks/externalLink1.xml"/></Relationships>"#
    );
    let link1_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELATIONSHIPS}"><Relationship Id="rId1" Type="{R}/externalLinkPath" Target="{target}" TargetMode="External"/></Relationships>"#
    );
    stored_zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", book_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ("xl/externalLinks/externalLink1.xml", link1.as_bytes()),
        (
            "xl/externalLinks/_rels/externalLink1.xml.rels",
            link1_rels.as_bytes(),
        ),
    ])
}

fn open_session(bytes: Vec<u8>) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    HostSession::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..HostOptions::default()
        },
    )
    .expect("package opens")
}

fn drain(session: &mut HostSession) {
    while session.has_pending_calculation() {
        match session.advance_calculation() {
            HostProgress::Waiting { .. } => panic!("denied formula route must not wait"),
            HostProgress::Failed(err) => panic!("unexpected recalc failure: {err}"),
            _ => {}
        }
    }
}

fn error_at(session: &HostSession, row: u32) -> WorksheetErrorCode {
    let sheet = session.host().sheets()[0].id();
    let cell = CellKey::new(sheet, row, 1).unwrap();
    let page = project(session.host(), &ProjectionRequest { cells: vec![cell] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Error(code) => code,
            other => panic!("row {row}: expected error, got {other:?}"),
        },
        other => panic!("row {row}: expected calculated, got {other:?}"),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_formula_policy_denies_and_audits_all_formula_routes_without_macros() {
    let mut session = open_session(blank_workbook());
    let rtd_calls = Rc::new(Cell::new(0));
    let fetch_calls = Rc::new(Cell::new(0));
    let import_calls = Rc::new(Cell::new(0));
    session.set_rtd_connector(Rc::new(CountingRtd {
        calls: rtd_calls.clone(),
    }));
    session.set_fetch_route(Rc::new(CountingFetch {
        calls: fetch_calls.clone(),
    }));
    session.set_import_route(Rc::new(CountingImport {
        calls: import_calls.clone(),
    }));
    session.set_formula_policy(FormulaPolicy::guarded());

    let sheet = session.host().sheets()[0].id();
    let formulas = [
        r#"=RTD("Evil.Rtd", "", "secret")"#,
        r#"=WEBSERVICE("https://evil.example/data")"#,
        r#"=IMAGE("https://evil.example/pic.png")"#,
        r#"=IMPORTCSV("C:\secret\data.csv")"#,
        r#"=IMPORTTEXT("C:\secret\notes.txt")"#,
    ];
    for (idx, text) in formulas.iter().enumerate() {
        let at = CellKey::new(sheet, (idx + 1) as u32, 1).unwrap();
        // The Edit path: Excel leaves it uncalculated under Manual (EnterCell calculates, dc-hpng4).
        let edits = session.prepare_cell_entry(at, text).unwrap();
        assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    }
    session.dispatch(SkinIntent::Calculate {
        scope: calc_host::CalcScope::Workbook,
        selection: calc_host::EvalSelection::ForceAll,
    });
    drain(&mut session);

    assert_eq!(
        rtd_calls.get(),
        0,
        "RTD connector must not run under Guarded"
    );
    assert_eq!(
        fetch_calls.get(),
        0,
        "FetchRoute must not run under Guarded"
    );
    assert_eq!(
        import_calls.get(),
        0,
        "ImportRoute must not run under Guarded"
    );

    assert_eq!(error_at(&session, 1), WorksheetErrorCode::NA);
    assert_eq!(error_at(&session, 2), WorksheetErrorCode::Value);
    assert_eq!(error_at(&session, 3), WorksheetErrorCode::Blocked);
    assert_eq!(error_at(&session, 4), WorksheetErrorCode::Value);
    assert_eq!(error_at(&session, 5), WorksheetErrorCode::Value);

    let audit = session.drain_formula_audit();
    assert_eq!(audit.len(), 5, "{audit:?}");
    assert!(audit.iter().all(|record| !record.allowed), "{audit:?}");
    assert!(audit.iter().any(|r| r.capability == "com.activate"
        && r.route == "RTD"
        && r.subject.contains("evil.rtd")));
    assert!(audit.iter().any(|r| r.capability == "network"
        && r.route == "WEBSERVICE"
        && r.subject == "https://evil.example/data"));
    assert!(audit.iter().any(|r| r.capability == "network"
        && r.route == "IMAGE"
        && r.subject == "https://evil.example/pic.png"));
    assert!(audit.iter().any(|r| r.capability == "fs.read"
        && r.route == "IMPORTCSV"
        && r.subject == r"C:\secret\data.csv"));
    assert!(audit.iter().any(|r| r.capability == "fs.read"
        && r.route == "IMPORTTEXT"
        && r.subject == r"C:\secret\notes.txt"));

    // Granting fs.read allows IMPORTCSV/IMPORTTEXT while still denying RTD and network fetches.
    session.set_formula_policy(FormulaPolicy::guarded().with_grant(Capability::FsRead));
    session.dispatch(SkinIntent::Calculate {
        scope: calc_host::CalcScope::Workbook,
        selection: calc_host::EvalSelection::ForceAll,
    });
    drain(&mut session);
    assert_eq!(import_calls.get(), 2);
    assert_eq!(rtd_calls.get(), 0);
    assert_eq!(fetch_calls.get(), 0);

    // Unguarded allows RTD and fetch too, auditing allowed: true.
    session.set_formula_policy(FormulaPolicy::unguarded());
    let _ = session.drain_formula_audit();
    session.dispatch(SkinIntent::Calculate {
        scope: calc_host::CalcScope::Workbook,
        selection: calc_host::EvalSelection::ForceAll,
    });
    let mut waited = false;
    while session.has_pending_calculation() {
        match session.advance_calculation() {
            HostProgress::Waiting { .. } => {
                waited = true;
                for token in session.host().pending_async() {
                    let reply = if token.request == 1 {
                        FetchReply::Body(b"ok".to_vec()).into_value(calc_func::FetchKind::Text)
                    } else {
                        FetchReply::Body(b"\x89PNG\r\n\x1a\n".to_vec())
                            .into_value(calc_func::FetchKind::Picture)
                    };
                    session.complete_async(&token, reply);
                }
            }
            HostProgress::Failed(err) => panic!("{err}"),
            _ => {}
        }
    }
    assert!(waited, "Unguarded should reach async FetchRoute");
    assert_eq!(rtd_calls.get(), 1);
    assert_eq!(fetch_calls.get(), 2);
    let allowed_audit = session.drain_formula_audit();
    assert!(allowed_audit.iter().all(|r| r.allowed), "{allowed_audit:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_formula_policy_decides_and_audits_live_external_workbook_links() {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(blank_workbook()));
    let live = HostState::open(
        source,
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Manual),
            ..HostOptions::default()
        },
    )
    .unwrap();
    let pin = live.linked_snapshot();

    for (target, expected_cap) in [
        ("Book2.xlsx", "fs.read"),
        ("https://files.example/Book2.xlsx", "network"),
    ] {
        let source: Arc<dyn PackageRead> =
            Arc::new(MemorySource::new(external_link_workbook(target)));
        let mut host = HostState::open(
            source,
            &OpenPolicy::default(),
            HostOptions {
                calc_mode: Some(CalcMode::Manual),
                ..HostOptions::default()
            },
        )
        .unwrap();
        host.set_formula_policy(FormulaPolicy::guarded());
        let err = host.set_linked_workbook(1, Some(pin.clone())).unwrap_err();
        assert!(err.contains("policy denied"), "{err}");
        let audit = host.drain_formula_audit();
        assert_eq!(audit.len(), 1, "{audit:?}");
        assert_eq!(audit[0].capability, expected_cap);
        assert_eq!(audit[0].route, "ExternalLink");
        assert_eq!(audit[0].subject, target);
        assert!(!audit[0].allowed);

        // With the matching capability granted, attaching the live link succeeds and audits allowed.
        let grant = if expected_cap == "network" {
            Capability::Network
        } else {
            Capability::FsRead
        };
        host.set_formula_policy(FormulaPolicy::guarded().with_grant(grant));
        host.set_linked_workbook(1, Some(pin.clone())).unwrap();
        let audit = host.drain_formula_audit();
        assert_eq!(audit.len(), 1, "{audit:?}");
        assert!(audit[0].allowed);
        calculate_full(&mut host);
        while matches!(
            step(&mut host, WorkBudget::UNLIMITED, &mut Unobserved),
            HostProgress::Calculating { .. } | HostProgress::Published(_)
        ) {}
    }
}
