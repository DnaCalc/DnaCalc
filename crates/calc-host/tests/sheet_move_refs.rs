//! dc-6u6r3: a sheet moved across the other end of a 3-D reference it ends rewrites the
//! reference, as Excel 16.0.20625.20108 does (engine cases ref3d-end-across, ref3d-start-across
//! and ref3d-two-sheets).
#![allow(non_snake_case)]

use calc_host::value::CellKey;
use calc_host::{
    CalcMode, CellInput, HostOptions, HostSession, MemorySource, OpenPolicy, ProjectionRequest,
    SheetChange, SkinIntent, WorkbookCommand, project,
};
use std::sync::Arc;

fn formula_at(session: &HostSession, at: CellKey) -> String {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].input() {
        Some(CellInput::Formula(f)) => f.text().to_string_lossy(),
        other => panic!("not a formula: {other:?}"),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_6u6r3__an_end_sheet_moved_across_the_other_end_is_rewritten_out_of_the_reference() {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions {
            calc_mode: Some(CalcMode::Automatic),
            ..Default::default()
        },
    )
    .unwrap();
    let main = session.host().sheets()[0].id();
    for name in ["Aa", "Bb", "Cc", "Dd", "Ee"] {
        assert!(
            session
                .dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
                    sheet: None,
                    change: SheetChange::Add { name: name.into() }
                }))
                .accepted()
        );
    }
    let sheet = |session: &HostSession, name: &str| {
        session
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == name)
            .unwrap()
            .id()
    };
    let at = CellKey::new(main, 1, 1).unwrap();
    assert!(
        session
            .dispatch(SkinIntent::EnterCell { at, text: "=SUM(Bb:Dd!A1)".into() })
            .accepted()
    );
    let mv = |session: &mut HostSession, name: &str, position: u32| {
        let target = sheet(session, name);
        assert!(
            session
                .dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
                    sheet: Some(target),
                    change: SheetChange::Move { position }
                }))
                .accepted(),
            "{name} to {position}"
        );
    };
    // Main Aa Bb Cc Dd Ee: Dd before Bb crosses the start end.
    mv(&mut session, "Dd", 3);
    assert_eq!(formula_at(&session, at), "SUM(Bb:Cc!A1)");
    // Dd back after Cc: the rewrite stays.
    mv(&mut session, "Dd", 5);
    assert_eq!(formula_at(&session, at), "SUM(Bb:Cc!A1)");
    // Order is Main Aa Bb Cc Dd Ee again: Cc before Bb collapses the two-sheet span.
    mv(&mut session, "Cc", 3);
    assert_eq!(formula_at(&session, at), "SUM(Bb!A1)");
}
