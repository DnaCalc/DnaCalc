use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::Query;
use calc_skin::*;
use calc_skin_host::{SkinHost, WindowAttachment};
use std::num::NonZeroU128;
use std::sync::Arc;

const BUDGET: Budget = Budget {
    cells: 1024,
    nodes: 1024,
    edges: 1024,
    bytes: 1024 * 1024,
    millis: 10_000,
};

fn workbook() -> (SkinHost, Sheet) {
    workbook_with_options(HostOptions::default())
}

fn localized_workbook() -> (SkinHost, Sheet) {
    workbook_with_options(HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() })
}

fn workbook_with_options(options: HostOptions) -> (SkinHost, Sheet) {
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        options,
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    (SkinHost::new(session), sheet)
}

fn port(host: &SkinHost) -> impl WorkbookPort + use<> {
    host.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    )
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn name_comments_are_scoped_and_change_atomically_with_the_formula() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let stamp = || connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model;
    let edit = |seq, scope, change| {
        let mut b = batch(seq, vec![Change::Model(ModelChange::Name { scope, change })]);
        b.base = Some(stamp());
        connection.commit(b)
    };
    let inspect = |scope| {
        let names = ask(&connection, query::Inventory { kinds: vec![InventoryKind::Names] });
        names.into_iter().find_map(|item| match item {
            InventoryItem::Name { scope: owner, name, formula, comment, .. } if owner == scope && name == "Budget" =>
                Some((formula, comment)),
            _ => None,
        })
    };
    let create = |text: &str| NameChange::Define {
        name: "Budget".into(), formula: "=5".into(), comment: Some(text.into()),
    };
    let update = |formula: &str, comment: Option<&str>| NameChange::SetFormula {
        name: "Budget".into(), formula: formula.into(), comment: comment.map(str::to_owned),
    };
    let local = NameScope::Sheet(sheet);
    let limit = format!("{}💡", "x".repeat(253));
    edit(1, NameScope::Workbook, create("Whole book")).unwrap();
    edit(2, local.clone(), create(&limit)).unwrap();
    assert_eq!(inspect(local.clone()), Some(("=5".into(), Some(limit.clone()))));
    let before = stamp();
    assert!(edit(3, local.clone(), update("=9", Some(&format!("{limit}x")))).is_err());
    assert_eq!(stamp(), before);
    assert_eq!(inspect(local.clone()), Some(("=5".into(), Some(limit))));
    edit(4, local.clone(), update("=5", Some("Local only"))).unwrap();
    assert_eq!(stamp().0, before.0 + 1);
    assert_eq!(inspect(local.clone()), Some(("=5".into(), Some("Local only".into()))));
    edit(5, local.clone(), update("=7", None)).unwrap();
    assert_eq!(inspect(local.clone()), Some(("=7".into(), Some("Local only".into()))));
    edit(6, local.clone(), update("=7", Some(""))).unwrap();
    assert_eq!(inspect(local), Some(("=7".into(), None)));
    assert_eq!(inspect(NameScope::Workbook), Some(("=5".into(), Some("Whole book".into()))));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_capabilities_from_profile_reach_the_skin_connection() {
    let (host, _) = workbook();
    let supported = port(&host).capabilities().supported;
    assert!(supported.contains(&Capability::Workbook));
    assert!(supported.contains(&Capability::Printing));
    assert!(supported.contains(&Capability::NativeFileDialogs));
    assert_eq!(supported.contains(&Capability::NativeAddins), cfg!(windows));
    assert_eq!(supported.contains(&Capability::ComRtd), cfg!(windows));
}

fn enter(at: Key, text: &str) -> Change {
    Change::Model(ModelChange::Enter {
        at,
        text: text.into(),
        over: false,
    })
}

fn batch(id: u64, changes: Vec<Change>) -> Batch {
    Batch {
        id: id.to_string(),
        workbook: None,
        base: None,
        expects: Vec::new(),
        selection_seq: None,
        label: None,
        changes,
    }
}

fn target(at: Key) -> SourceRef {
    SourceRef::Cells {
        sheet: Sheet(at.0, at.1),
        areas: vec![Area(at, at)],
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn evaluate_draft_part_uses_workbook_values_without_replacing_the_formula() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let source = Key(sheet.0, sheet.1, 1, 1);
    let caller = Key(sheet.0, sheet.1, 1, 2);
    connection.commit(batch(1, vec![enter(source, "3"), enter(caller, "=A1+1")])).unwrap();
    while host.advance() {}
    let formula = "=LET(amount,A1*2,amount+10)";
    let start = formula.find("amount+10").unwrap();
    let original = connection.ask(query::Formula { at: caller }.request(), BUDGET).unwrap();
    let request = query::EvaluateDraftPart { at: caller, formula: formula.into(), start, len: 9, calls: false };
    let answer = query::EvaluateDraftPart::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.literal, "16");
    assert_eq!(answer.stamp, original.stamp);
    assert_eq!(connection.ask(query::Formula { at: caller }.request(), BUDGET).unwrap(), original);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linked_input_reads_value_and_write_authority_together() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let anchor = AnchorId(NonZeroU128::new(10).unwrap());
    connection.commit(batch(1, vec![
        enter(at, "3"),
        Change::Presentation(PresentationChange::Bind { anchor, source: target(at) }),
    ])).unwrap();
    let read = |address| {
        let request = query::BoundInput { bound: Bound { anchor, address: String::from(address) } };
        query::BoundInput::decode(connection.ask(request.request(), BUDGET)?)
    };
    let result = read("Sheet1!A1").unwrap();
    assert_eq!(result.body.input, "3");
    assert!(result.body.writable);
    assert!(read("Sheet1!B1").is_err());
    connection.commit(batch(2, vec![enter(at, "=1+2")])).unwrap();
    let result = read("Sheet1!A1").unwrap();
    assert_eq!(result.body.input, "=1+2");
    assert!(!result.body.writable);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn defined_name_facts_project_the_bound_cells_and_spill_anchor() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let anchor = Key(sheet.0, sheet.1, 10, 1);
    let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let mut edit = batch(1, vec![
        enter(anchor, "=SEQUENCE(3,2)"),
        Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "outputRows".into(), formula: "=Sheet1!$A$10#".into(), comment: None },
        }),
        Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "outputCell".into(), formula: "=Sheet1!$A$10".into(), comment: None },
        }),
        Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "calculatedScalar".into(), formula: "=$A$10+1".into(), comment: None },
        }),
    ]);
    edit.base = Some(stamp.model);
    connection.commit(edit).unwrap();
    while host.advance() {}
    for (name, expected) in [
        ("outputRows", Some(SourceRef::Spill { anchor })),
        ("outputCell", Some(target(anchor))),
        ("calculatedScalar", None),
    ] {
        let query = query::DefinedName { scope: NameScope::Workbook, name: name.into() };
        let answer = connection.ask(query.request(), BUDGET).unwrap();
        assert_eq!(query::DefinedName::decode(answer).unwrap().body.source, expected, "{name}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_named_value_that_formulas_read_is_an_input_candidate() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let cell = |row| Key(sheet.0, sheet.1, row, 6);
    let name = |name: &str, row: u32| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: format!("=Sheet1!$F${row}"), comment: None },
    });
    let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let mut edit = batch(1, vec![
        enter(cell(20), "120"),
        enter(cell(21), "7"),
        name("Unit_price", 20),
        name("Unread", 21),
        name("Revenue", 22),
        enter(cell(22), "=Unit_price*2"),
        enter(cell(23), "=Revenue+1"),
    ]);
    edit.base = Some(stamp.model);
    connection.commit(edit).unwrap();
    while host.advance() {}
    let query = query::InputCandidates { scope: SourceRef::Sheet(sheet) };
    let answer = query::InputCandidates::decode(connection.ask(query.request(), BUDGET).unwrap()).unwrap();
    let named: Vec<_> = answer.body.iter()
        .filter(|candidate| candidate.signal == calc_skin::InputSignal::NamedValue)
        .map(|candidate| (candidate.at, candidate.label.clone()))
        .collect();
    // Not the value that nothing reads, and not the formula.
    assert_eq!(named, [(cell(20), Some("Unit price".to_owned()))]);
    // A list of choices is the stronger sign, and the cell keeps its name.
    let mut list = batch(2, vec![Change::Model(ModelChange::SetValidation {
        selected: Area(cell(20), cell(20)),
        settings: ValidationSettings::List { source: "120,240".into() },
    })]);
    list.workbook = Some(answer.stamp.workbook);
    list.base = Some(answer.stamp.model);
    connection.commit(list).unwrap();
    while host.advance() {}
    let answer = query::InputCandidates::decode(connection.ask(query.request(), BUDGET).unwrap()).unwrap();
    let listed: Vec<_> = answer.body.into_iter().map(|candidate| (candidate.at, candidate.signal, candidate.label)).collect();
    assert_eq!(listed, [(cell(20), calc_skin::InputSignal::ValidationList, Some("Unit price".to_owned()))]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn formula_name_links_respect_utf16_spans_and_lexical_shadowing() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let anchor = Key(sheet.0, sheet.1, 10, 1);
    let linked = Key(sheet.0, sheet.1, 2, 5);
    let local = Key(sheet.0, sheet.1, 3, 5);
    let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let mut edit = batch(1, vec![
        enter(anchor, "=SEQUENCE(3,2)"),
        enter(linked, "=LET(emoji,\"🙂\",SUM(outputRows)+LEN(emoji))"),
        enter(local, "=LET(outputRows,4,outputRows+1)"),
        Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "outputRows".into(), formula: "=Sheet1!$A$10#".into(), comment: None },
        }),
    ]);
    edit.base = Some(stamp.model);
    connection.commit(edit).unwrap();
    while host.advance() {}
    let request = query::FormulaNames { cells: vec![linked, local] };
    let answer = query::FormulaNames::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    let [entry] = answer.body.as_slice() else { panic!("expected one linked formula") };
    assert_eq!(entry.at, linked);
    let [link] = entry.links.as_slice() else { panic!("expected one workbook name link") };
    let encoded = entry.text.encode_utf16().collect::<Vec<_>>();
    assert_eq!(String::from_utf16(&encoded[link.start..link.end]).unwrap(), "outputRows");
    assert_eq!(link.source, SourceRef::Spill { anchor });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn page_inputs_require_both_binding_identities_and_preserve_formulas() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let anchor = AnchorId(NonZeroU128::new(10).unwrap());
    connection
        .commit(batch(1, vec![Change::Presentation(PresentationChange::Bind {
            anchor,
            source: target(at),
        })]))
        .unwrap();
    let page_input = |id, address| {
        batch(id, vec![serde_json::from_value(serde_json::json!({
            "Model": {"EnterBound": {"bound": {"anchor": anchor, "address": address}, "text": "42"}}
        })).expect("the skin wire accepts bound input entries")])
    };
    let address = "Sheet1!A1";
    for (id, wrong) in [(2, "Sheet1!B1"), (3, "A1")] {
        assert_eq!(
            connection.preview(&page_input(id, wrong), PreviewDepth::WritesOnly).unwrap().refusal,
            Some(Refusal::Invalid { reason: "Source missing".into() }),
        );
    }
    let edit = page_input(4, address);
    assert_eq!(connection.preview(&edit, PreviewDepth::WritesOnly).unwrap().writes[0].at, at);
    connection.commit(edit).unwrap();

    let stale = page_input(5, address);
    connection.preview(&stale, PreviewDepth::WritesOnly).unwrap();
    connection.commit(batch(6, vec![enter(at, "=21*2")])).unwrap();
    assert!(connection.commit(stale).is_err());
    let formula = query::Formula { at };
    let answer = query::Formula::decode(connection.ask(formula.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.input, "=21*2");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn calculation_changes_report_previous_and_published_formula_values() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let input = Key(sheet.0, sheet.1, 1, 1);
    let output = Key(sheet.0, sheet.1, 1, 2);
    let unchanged = Key(sheet.0, sheet.1, 1, 3);
    let read = || {
        query::CalcChanges::decode(port.ask(query::CalcChanges.request(), BUDGET).unwrap())
            .unwrap()
    };
    assert!(matches!(read().body, Evidence::Unavailable { .. }));
    port.commit(batch(
        1,
        vec![
            enter(input, "5"),
            enter(output, "=A1*2"),
            enter(unchanged, "=A1*0"),
        ],
    ))
    .unwrap();
    while host.advance() {}
    port.commit(batch(2, vec![enter(input, "7")])).unwrap();
    while host.advance() {}

    let answer = read();
    let Evidence::Observed { at, body, .. } = answer.body else {
        panic!("the published result differences must be available");
    };
    assert_eq!(at, answer.stamp);
    assert_eq!(answer.coverage, Coverage::Complete);
    assert_eq!(body.len(), 1);
    let change = &body[0];
    assert_eq!(change.at, output);
    assert_eq!(change.before.value, Some(RawValue::Number { bits: 10f64.to_bits() }));
    assert_eq!(change.after.value, Some(RawValue::Number { bits: 14f64.to_bits() }));
    assert!(matches!(
        (&change.before.origin, &change.after.origin),
        (query::ResultOrigin::Calculated { tick: before }, query::ResultOrigin::Calculated { tick: after })
            if before < after
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn spill_blockers_report_the_current_attempted_extent_and_authored_obstruction() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let anchor = at(10, 1);
    let obstruction = at(12, 1);
    connection.commit(batch(1, vec![
        enter(obstruction, "Review"),
        enter(at(2, 2), "4"),
        enter(anchor, "=SEQUENCE(B2,2)"),
    ])).unwrap();
    while host.advance() {}
    let query = query::SpillBlockers { anchor };
    let answer = query::SpillBlockers::decode(connection.ask(query.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.desired, Area(anchor, at(13, 2)));
    assert_eq!(answer.body.blockers, vec![SpillBlocker {
        area: Area(obstruction, obstruction),
        cell_to_move: Some(obstruction),
    }]);
    assert!(!answer.body.more);
    connection.commit(batch(2, vec![enter(at(2, 2), "1")])).unwrap();
    while host.advance() {}
    assert!(connection.ask(query.request(), BUDGET).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_entry_over_a_spilled_value_is_taken_and_blocks_the_spill() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let (anchor, spilled) = (at(10, 1), at(11, 1));
    let blockers = || {
        while host.advance() {}
        let query = query::SpillBlockers { anchor };
        connection.ask(query.request(), BUDGET).map(|answer| query::SpillBlockers::decode(answer).unwrap().body.blockers.len())
    };
    connection.commit(batch(1, vec![enter(anchor, "=SEQUENCE(3)")])).unwrap();
    assert!(blockers().is_err(), "nothing is in its way yet");
    connection.commit(batch(2, vec![enter(spilled, "text")])).unwrap();
    assert_eq!(blockers().unwrap(), 1);
    connection.run(Operation::Undo).unwrap();
    assert!(blockers().is_err(), "it spills again");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn row_watches_refresh_for_a_spill_change_in_their_read_footprint() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    port.commit(batch(
        1,
        vec![enter(at(1, 11), "3"), enter(at(1, 1), "=SEQUENCE(K1,2)")],
    ))
    .unwrap();
    while host.advance() {}
    let watch = port
        .watch(
            query::Rows {
                // This range reads a spill follower and excludes its formula anchor.
                source: target(at(3, 2)),
                filter: vec![],
                sort: vec![],
                window: RowWindow {
                    offset: 0,
                    limit: 1,
                },
            }
            .request(),
            BUDGET,
        )
        .unwrap();
    let first = port.next_frame().unwrap().unwrap();
    let value = |frame: Frame| {
        frame.updates.into_iter().find_map(|update| match update {
            Update::Ready {
                watch: id,
                body,
                coverage,
            } if id == watch => {
                let answer = query::Rows::decode(Answer {
                    stamp: frame.stamp,
                    coverage,
                    body,
                })
                .unwrap();
                Some(answer.body.rows[0].cells[0].text.clone())
            }
            _ => None,
        })
    };
    assert_eq!(value(first).as_deref(), Some("6"));

    port.commit(batch(2, vec![enter(at(1, 4), "=5+5")]))
        .unwrap();
    while host.advance() {}
    let unrelated = port.next_frame().unwrap().unwrap();
    assert_eq!(value(unrelated), None);

    port.commit(batch(3, vec![enter(at(1, 11), "2")])).unwrap();
    while host.advance() {}
    let shortened = port.next_frame().unwrap().unwrap();
    assert_eq!(value(shortened).as_deref(), Some(""));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rows_filter_and_sort_the_whole_source_before_windowing() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let stamp = port
        .commit(batch(
            1,
            vec![
                enter(at(1, 1), "West"),
                enter(at(1, 2), "10"),
                enter(at(2, 1), "East"),
                enter(at(2, 2), "100"),
                enter(at(4, 1), "West"),
                enter(at(4, 2), "30"),
                enter(at(5, 1), "West"),
                enter(at(5, 2), "30"),
            ],
        ))
        .unwrap();
    let query = query::Rows {
        source: SourceRef::Cells {
            sheet,
            areas: vec![Area(at(1, 1), at(5, 2))],
        },
        filter: vec![RowFilter {
            column: 0,
            equals: RawValue::Text("West".encode_utf16().collect()),
        }],
        sort: vec![RowSort {
            column: 1,
            descending: true,
        }],
        window: RowWindow {
            offset: 1,
            limit: 1,
        },
    };
    let answer = query::Rows::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.stamp, stamp);
    assert_eq!(
        answer.coverage,
        Coverage::Partial {
            done: 1,
            total: Some(3),
            why: PartialWhy::Window
        }
    );
    assert_eq!(answer.body.source_rows, 5);
    assert_eq!(answer.body.matched_rows, 3);
    assert_eq!(answer.body.rows[0].row, 5);
    assert_eq!(answer.body.rows[0].cells[1].text, "30");
    assert!(matches!(
        port.ask(query.request(), Budget { cells: 9, ..BUDGET }),
        Err(Refusal::OverBudget { counts, .. }) if counts.cells >= 10
    ));
    for budget in [
        Budget { nodes: 4, ..BUDGET },
        Budget { bytes: 1, ..BUDGET },
        Budget {
            millis: 0,
            ..BUDGET
        },
    ] {
        assert!(matches!(
            port.ask(query.request(), budget),
            Err(Refusal::OverBudget { .. })
        ));
    }
    let raw = port
        .ask(
            WorkbookQuery::Cells {
                interest: Interest::Area(Area(at(1, 1), at(5, 2))),
            },
            BUDGET,
        )
        .unwrap();
    assert_eq!(raw.stamp, stamp);
    let cells: CellWindow = serde_json::from_value(raw.body).unwrap();
    assert_eq!(cells.cells[1].text, "10");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn notebook_workbook_lambda_has_a_typed_definition_and_signature() {
    let (host, _) = workbook();
    let port = port(&host);
    let summary = query::Summary::decode(port.ask(query::Summary.request(), BUDGET).unwrap()).unwrap();
    let definition = query::DefinedName {
        scope: NameScope::Workbook,
        name: "DoubleIt".into(),
    };
    let declare = |id, formula: &str| {
        let mut edit = batch(id, vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::DefineFunction {
                name: "DoubleIt".into(),
                formula: formula.into(),
            },
        })]);
        edit.base = Some(summary.stamp.model);
        edit
    };
    let invoked = declare(1, "=LAMBDA(amount,amount*2)(21)");
    assert!(port.preview(&invoked, PreviewDepth::WritesOnly).unwrap().refusal.is_some());
    let authored = declare(2, "=LAMBDA(amount,amount*2)");
    let preview = port.preview(&authored, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.kind(), Some(ChangeKind::Model));
    assert!(port.ask(definition.request(), BUDGET).is_err());
    port.commit(authored).unwrap();

    let answer = query::DefinedName::decode(port.ask(definition.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.definition.name, "DoubleIt");
    assert_eq!(answer.body.definition.formula, "=LAMBDA(amount,amount*2)");
    assert_eq!(answer.body.parameters, Some(vec!["amount".into()]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn new_sheet_placement_is_typed_and_does_not_create_the_sheet() {
    let (host, original) = workbook();
    let port = port(&host);
    let proposal = query::NewSheetPlacement {
        name: "Notebook".into(),
        kind: PlacementKind::Array,
        shape: Some(PlacementShape { rows: 5, columns: 7 }),
    };
    let answer = query::NewSheetPlacement::decode(port.ask(proposal.request(), BUDGET).unwrap()).unwrap();
    let at = answer.body.at;
    assert_ne!(Sheet(at.0, at.1), original);
    assert_eq!((at.2, at.3), (10, 1));
    assert_eq!(answer.body.lane.unwrap().1.3, 7);
    let summary = query::Summary::decode(port.ask(query::Summary.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(summary.stamp, answer.stamp);
    assert_eq!(summary.body.sheets.len(), 1);
    assert_eq!(summary.body.sheets[0].sheet, original);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn placement_leaves_a_spacer_and_accounts_for_cells_far_below_the_spill() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let ask = |kind, shape, budget| {
        let query = query::Placement {
            sheet,
            kind,
            shape,
            reserved: vec![],
        };
        port.ask(query.request(), budget)
            .and_then(query::Placement::decode)
    };
    let initial = ask(PlacementKind::Scalar, None, BUDGET).unwrap();
    assert_eq!(initial.body.at, at(2, 2));
    assert_eq!(initial.body.label, Some(at(2, 1)));
    port.commit(batch(
        1,
        vec![
            enter(at(10, 1), "=SEQUENCE(3,2)"),
            enter(at(30_000, 5), "review"),
            enter(at(2, 1), "Label"),
        ],
    ))
    .unwrap();
    while host.advance() {}
    let shape = Some(PlacementShape {
        rows: 4,
        columns: 2,
    });
    let array = ask(PlacementKind::Array, shape, BUDGET).unwrap();
    assert_eq!(array.body.at, at(10, 7));
    assert_eq!(array.body.footprint, Area(at(10, 6), at(1_048_576, 9)));
    let scalar = ask(PlacementKind::Scalar, None, BUDGET).unwrap();
    assert_eq!(scalar.body.at, at(3, 2));
    assert_eq!(scalar.stamp, array.stamp);
    assert!(matches!(
        ask(PlacementKind::Array, shape, Budget { cells: 1, ..BUDGET }),
        Err(Refusal::OverBudget { .. })
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn placement_preserves_a_declared_lane_while_its_formula_is_narrower() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    port.commit(batch(1, vec![enter(at(10, 1), "=SEQUENCE(3)")]))
        .unwrap();
    while host.advance() {}
    let placement = ask(
        &port,
        query::Placement {
            sheet,
            kind: PlacementKind::Array,
            shape: Some(PlacementShape {
                rows: 3,
                columns: 2,
            }),
            reserved: vec![Area(at(10, 1), at(1_048_576, 3))],
        },
    );
    assert_eq!(placement.at, at(10, 5));
    assert_eq!(placement.lane, Some(Area(at(10, 5), at(1_048_576, 6))));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mixed_preview_commit_retry_and_undo_use_one_transaction() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let anchor = AnchorId(NonZeroU128::new(3).unwrap());
    let edit = batch(
        1,
        vec![
            enter(a1, "=SEQUENCE(3)"),
            Change::Presentation(PresentationChange::Bind {
                anchor,
                source: SourceRef::Spill { anchor: a1 },
            }),
        ],
    );
    let preview = port.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.kind(), Some(ChangeKind::Both));
    assert_eq!(preview.writes.len(), 1);
    assert_eq!(preview.writes[0].at, a1);
    let initial = port.ask(WorkbookQuery::History, BUDGET).unwrap();
    assert_eq!(initial.stamp, preview.base);

    let committed = port.commit(edit.clone()).unwrap();
    assert!(committed.model > preview.base.model);
    assert!(committed.view > preview.base.view);
    assert_eq!(port.commit(edit).unwrap(), committed);
    let watches = port
        .watch(
            WorkbookQuery::Cells {
                interest: Interest::Anchors(vec![anchor]),
            },
            BUDGET,
        )
        .unwrap();
    let first = port.next_frame().unwrap().unwrap();
    assert!(
        first
            .updates
            .iter()
            .any(|update| matches!(update, Update::Ready { watch, .. } if *watch == watches))
    );

    let undone = port.run(Operation::Undo).unwrap();
    assert!(undone.view > committed.view);
    assert_eq!(
        port.ask(WorkbookQuery::Formula { at: a1 }, BUDGET)
            .unwrap()
            .body["input"],
        ""
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn stale_reader_conflicts_on_touched_cells_and_allows_an_unrelated_edit() {
    let (host, sheet) = workbook();
    let first = port(&host);
    let second = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let b1 = Key(sheet.0, sheet.1, 1, 2);
    let c1 = Key(sheet.0, sheet.1, 1, 3);
    let initial = first.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    first.commit(batch(1, vec![enter(a1, "2")])).unwrap();

    let mut edit = batch(1, vec![enter(b1, "3")]);
    edit.base = Some(initial.model);
    edit.expects = vec![target(a1)];
    assert!(
        matches!(second.commit(edit), Err(Refusal::Conflict { conflicts, .. }) if conflicts == vec![Target::Source(target(a1))])
    );

    let mut edit = batch(2, vec![enter(b1, "3")]);
    edit.base = Some(initial.model);
    edit.expects = vec![target(c1)];
    assert!(second.commit(edit).is_ok());
}

/// Another program writes cells while a person types: the entry was refused, whatever cell the program wrote (dc-rzbl7).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_entry_stands_when_another_program_writes_other_cells() {
    let (host, sheet) = workbook();
    let person = port(&host);
    let program = |cells: &[(u32, u32)]| {
        for (row, column) in cells {
            let at = calc_host::value::CellKey::new(sheet.id(), *row, *column).unwrap();
            let entered = host.with_session(SelectionCause::Open, |session| {
                session.dispatch(calc_host::SkinIntent::EnterCell { at, text: "1".into() }).accepted()
            });
            assert!(entered);
        }
    };
    let typed = |id, base, at: Key| {
        let mut edit = batch(id, vec![enter(at, "3")]);
        edit.base = Some(base);
        person.commit(edit)
    };
    let now = || person.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model;
    let (c3, c4) = (Key(sheet.0, sheet.1, 3, 3), Key(sheet.0, sheet.1, 4, 3));
    let begun = now();
    program(&[(1, 1), (2, 1)]);
    typed(1, begun, c3).unwrap();
    let begun = now();
    program(&[(1, 1), (4, 3)]);
    assert!(matches!(typed(2, begun, c4), Err(Refusal::Conflict { .. })), "the same cell");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binary_windows_wait_for_ack_and_republish_the_live_anchor_extent() {
    use calc_skin::tiles::{TileBatch, decode_tiles};

    let (host, sheet) = workbook();
    let origin = Origin::User {
        view: ViewId("classic".into()),
    };
    let port = host.connect(origin, WritePolicy::Commit);
    port.welcome().unwrap();
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let anchor = AnchorId(NonZeroU128::new(7).unwrap());
    port.commit(batch(
        1,
        vec![
            enter(a1, "=SEQUENCE(4)"),
            Change::Presentation(PresentationChange::Bind {
                anchor,
                source: SourceRef::Spill { anchor: a1 },
            }),
        ],
    ))
    .unwrap();
    while host.advance() {}
    let watch = port
        .watch(
            WorkbookQuery::Cells {
                interest: Interest::Anchors(vec![anchor]),
            },
            BUDGET,
        )
        .unwrap();
    let (transport, client) = InProcess::pair(8);
    let publish = || {
        for packet in port.next_packets().unwrap() {
            transport.send(&packet).unwrap();
        }
    };
    publish();
    let first = client.receive().unwrap().unwrap();
    let tile: TileBatch<WorkbookCell, Area> =
        decode_tiles(first.bytes.as_deref().unwrap()).unwrap();
    assert_eq!(tile.cells.len(), 4);
    assert_eq!(tile.geometry[0].1.1.2, 4);
    assert!(matches!(
        client.receive().unwrap().unwrap().envelope.message,
        Message::Frame(Frame { updates, .. })
            if matches!(&updates[0], Update::Tiles { watch: id, barrier, .. }
                if *id == watch && *barrier == tile.stamp.barrier())
    ));
    port.commit(batch(2, vec![enter(a1, "=SEQUENCE(2)")]))
        .unwrap();
    while host.advance() {}
    publish();
    assert!(client.receive().unwrap().is_none());
    client
        .send(&Packet {
            envelope: Envelope::new(
                3,
                Message::WorkbookRequest(WorkbookRequest::AcknowledgeTiles {
                    transaction: tile.stamp.transaction,
                }),
            ),
            bytes: None,
        })
        .unwrap();
    let reply = port.handle(transport.receive().unwrap().unwrap());
    assert_eq!(
        reply.envelope.message,
        Message::WorkbookReply(WorkbookReply::Accepted)
    );
    publish();
    let updated = client.receive().unwrap().unwrap();
    let tile: TileBatch<WorkbookCell, Area> =
        decode_tiles(updated.bytes.as_deref().unwrap()).unwrap();
    assert_eq!(tile.cells.len(), 2);
    assert_eq!(tile.geometry[0].1.1.2, 2);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn replacements_refuse_previous_workbook_drafts_and_old_history() {
    let (host, sheet) = workbook();
    let port = host.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    );
    port.welcome().unwrap();
    let at = Key(sheet.0, sheet.1, 1, 1);
    let before = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let open = port.handle(Packet {
        envelope: Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::Open {
                name: "Example.xlsx".into(),
            }),
        ),
        bytes: Some(blank_package()),
    });
    assert!(
        matches!(open.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(stamp)) if stamp.workbook != before.workbook)
    );
    let mut draft = batch(1, vec![enter(at, "19")]);
    draft.workbook = Some(before.workbook);
    assert!(matches!(port.commit(draft), Err(Refusal::Invalid { .. })));
    assert_eq!(
        port.ask(WorkbookQuery::History, BUDGET).unwrap().body["undo_depth"],
        0
    );
}

/// A script's workbook (openpyxl, which writes no values) calculates as the page opens it, chosen in the browser
/// (`staged` false) or in the desktop app, which knows its folder.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_workbook_written_by_a_script_is_calculated_as_the_page_opens_it() {
    let bytes = include_bytes!("../../calc-host/tests/fixtures/uncalculated/openpyxl.xlsx").to_vec();
    for staged in [false, true] {
        let (host, _) = workbook();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        port.welcome().unwrap();
        if staged {
            host.stage_desktop_file(
                "Script.xlsx".into(),
                "/home/someone/Script.xlsx".into(),
                bytes.clone(),
                calc_host_vba::FileOrigin::Local,
            );
        }
        let open = port.handle(Packet {
            envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name: "Script.xlsx".into() })),
            bytes: Some(bytes.clone()),
        });
        assert!(matches!(open.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
        assert!(host.has_pending_calculation(), "staged {staged}");
        while host.advance() {}
        assert_eq!(ask(&port, query::CalcState).activity, query::CalcActivity::Done);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn suspended_screen_updates_resume_as_one_frame() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    port.watch(WorkbookQuery::Summary, BUDGET).unwrap();
    port.watch(WorkbookQuery::History, BUDGET).unwrap();
    port.next_frame().unwrap().unwrap();
    host.with_session(SelectionCause::Open, |session| {
        session.set_screen_updating(false)
    });
    port.commit(batch(1, vec![enter(a1, "1")])).unwrap();
    assert!(port.next_frame().unwrap().is_none());
    port.commit(batch(2, vec![enter(a1, "2")])).unwrap();
    assert!(port.next_frame().unwrap().is_none());
    host.with_session(SelectionCause::Open, |session| {
        session.set_screen_updating(true)
    });
    let frame = port.next_frame().unwrap().unwrap();
    assert_eq!(frame.updates.len(), 2);
    assert!(port.next_frame().unwrap().is_none());
}

/// Asks through the port and decodes the answer as the query's own type.
fn ask<Q: query::Query>(port: &impl WorkbookPort, query: Q) -> Q::Answer {
    Q::decode(port.ask(query.request(), BUDGET).unwrap())
        .unwrap()
        .body
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_answer_decodes_as_its_query_type() {
    use query::{CalcActivity, CalcMode};
    let (host, sheet) = workbook();
    let port = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let a2 = Key(sheet.0, sheet.1, 2, 1);
    port.commit(batch(1, vec![enter(a1, "2"), enter(a2, "=A1*21")]))
        .unwrap();

    let history = ask(&port, query::History);
    assert_eq!((history.undo_depth, history.redo_depth), (1, 0));
    assert_eq!(history.undo.len(), 1);
    assert_eq!(history.undo[0].kind, ChangeKind::Model);
    assert!(history.redo.is_empty());
    port.run(Operation::Undo).unwrap();
    let history = ask(&port, query::History);
    assert_eq!((history.undo.len(), history.redo.len()), (0, 1));
    port.run(Operation::Redo).unwrap();

    let calc = ask(&port, query::CalcState);
    assert_eq!(calc.mode, CalcMode::Automatic);
    assert_eq!(calc.circular, None);
    assert!(matches!(
        calc.activity,
        CalcActivity::Done | CalcActivity::Pending
    ));

    let census = ask(
        &port,
        query::CensusOf {
            scope: SourceRef::Sheet(sheet),
        },
    );
    assert_eq!((census.formulas, census.literals), (1, 1));

    let formula = ask(&port, query::Formula { at: a2 });
    assert!(formula.formula);
    assert_eq!(formula.input, "=A1*21");
    assert_eq!(formula.authored.as_deref(), Some("=A1*21"));
    assert_eq!(formula.as_saved, None);
    assert_eq!(formula.precedents, [Area(a1, a1)]);

    let rules = ask(&port, query::Rules { at: a2 });
    assert_eq!((rules.refusal, rules.validation), (None, None));

    assert_eq!(ask(&port, query::Summary).sheets[0].sheet, sheet);
    assert_eq!(
        ask(
            &port,
            query::Resolve {
                address: "A2".into()
            }
        ),
        target(a2)
    );
    assert!(ask(&port, query::Geometry { sheet }).default_row_height > 0.);
    let window = ask(
        &port,
        query::Cells {
            interest: Interest::Area(Area(a1, a2)),
        },
    );
    assert_eq!(window.cells.len(), 2);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn census_counts_sparse_scopes_and_current_errors_without_calculating() {
    use calc_skin::query::{CensusOf, Query};

    let (host, sheet) = workbook();
    host.with_session(SelectionCause::Open, |session| {
        session.dispatch(calc_host::SkinIntent::SetCalcMode(
            calc_host::CalcMode::Manual,
        ));
    });
    let port = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let a2 = Key(sheet.0, sheet.1, 2, 1);
    let a3 = Key(sheet.0, sheet.1, 3, 1);
    let z9 = Key(sheet.0, sheet.1, 9, 26);
    port.commit(batch(
        1,
        vec![enter(a1, "7"), enter(a3, "=1/0"), enter(z9, "=NA()")],
    ))
    .unwrap();
    let query = CensusOf {
        scope: SourceRef::Cells {
            sheet,
            areas: vec![Area(a1, a3), Area(a2, a3)],
        },
    };
    let budget = Budget { cells: 2, ..BUDGET };
    let pending = CensusOf::decode(port.ask(query.request(), budget).unwrap()).unwrap();
    assert_eq!(pending.coverage, Coverage::Complete);
    assert_eq!(pending.body.formulas, 1);
    assert_eq!(pending.body.literals, 1);
    // An entry shows its value at once under Manual calculation too (dc-v3ikr.52).
    assert_eq!(pending.body.sheets[0].errors.len(), 1);

    port.run(Operation::Calculate {
        scope: SourceRef::Workbook,
    })
    .unwrap();
    while host.advance() {}
    let calculated = CensusOf::decode(port.ask(query.request(), budget).unwrap()).unwrap();
    assert!(calculated.stamp.calc > pending.stamp.calc);
    assert_eq!(calculated.body.sheets[0].used, Some(Area(a1, a3)));
    assert_eq!(
        calculated.body.sheets[0].errors,
        [("#DIV/0!".into(), 1)].into()
    );

    assert!(matches!(
        port.ask(query.request(), Budget { cells: 1, ..BUDGET }),
        Err(Refusal::OverBudget { counts, .. }) if counts.cells == 2
    ));
    assert!(matches!(
        port.ask(
            query.request(),
            Budget {
                millis: 0,
                ..BUDGET
            }
        ),
        Err(Refusal::OverBudget { .. })
    ));

    let workbook = CensusOf { scope: SourceRef::Workbook };
    let read_workbook = || CensusOf::decode(port.ask(workbook.request(), BUDGET).unwrap()).unwrap();
    let full = read_workbook();
    assert_eq!(full.body.formulas, 2);
    assert_eq!(read_workbook(), full);
    assert!(matches!(
        port.ask(workbook.request(), Budget { cells: 1, ..BUDGET }),
        Err(Refusal::OverBudget { counts, .. }) if counts.cells == 2
    ));

    port.commit(batch(2, vec![enter(z9, "17")])).unwrap();
    port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
    while host.advance() {}
    let updated = read_workbook();
    assert!(updated.stamp.model > full.stamp.model);
    assert_eq!(updated.body.formulas, 1);
    assert_eq!(updated.body.literals, 2);
    assert_eq!(updated.body.sheets[0].errors, [("#DIV/0!".into(), 1)].into());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn inventory_preserves_visibility_and_named_scope_with_a_node_budget() {
    use calc_skin::query::{Inventory, Query};

    let (host, sheet) = workbook();
    let notes = host.with_session(SelectionCause::Open, |session| {
        use calc_host::{CellEdit, SheetEdit, SheetKey, SheetName, SkinIntent};
        let insert = session.dispatch(SkinIntent::Edit {
            edits: vec![CellEdit::Sheet(SheetEdit::Insert {
                key: SheetKey::new(2),
                name: SheetName::new(calc_host::value::ExcelText::from_utf16_code_units(
                    "Notes".encode_utf16().collect(),
                ))
                .unwrap(),
                position: std::num::NonZeroU32::new(2).unwrap(),
            })],
        });
        assert!(insert.error.is_none(), "{:?}", insert.error);
        let other = session.host().sheets()[1].id();
        let visibility = session.dispatch(SkinIntent::Edit {
            edits: vec![CellEdit::Sheet(SheetEdit::SetVisibility {
                sheet: other,
                visibility: calc_host::SheetVisibility::VeryHidden,
            })],
        });
        assert!(visibility.error.is_none(), "{:?}", visibility.error);
        let name = session.dispatch(SkinIntent::Edit {
            edits: vec![CellEdit::SetName {
                name: "RevenueWindow".into(),
                scope: calc_host::NameScope::Sheet(other),
                formula: Some("#REF!".into()),
            }],
        });
        assert!(name.error.is_none(), "{:?}", name.error);
        Sheet::of(other)
    });
    let port = port(&host);
    let query = Inventory {
        kinds: vec![InventoryKind::Sheets, InventoryKind::Names],
    };
    let entries = Inventory::decode(port.ask(query.request(), BUDGET).unwrap())
        .unwrap()
        .body;
    assert_eq!(entries.len(), 3);
    assert!(matches!(
        &entries[0], InventoryItem::Sheet { sheet: id, visibility: SheetVisibility::Visible, .. }
        if *id == sheet
    ));
    assert!(matches!(
        &entries[1], InventoryItem::Sheet { sheet: id, visibility: SheetVisibility::VeryHidden, .. }
        if *id == notes
    ));
    assert!(matches!(
        &entries[2], InventoryItem::Name { scope: NameScope::Sheet(id), name, formula, .. }
        if *id == notes && name == "RevenueWindow" && formula == "=#REF!"
    ));
    assert!(matches!(
        port.ask(query.request(), Budget { nodes: 2, ..BUDGET }),
        Err(Refusal::OverBudget { counts, .. }) if counts.nodes == 3
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn structure_reports_exact_run_members_around_an_override() {
    use calc_skin::query::{Query, StructureOf};

    let (host, sheet) = workbook();
    let port = port(&host);
    let key = |row| Key(sheet.0, sheet.1, row, 2);
    let b1 = key(1);
    let b2 = key(2);
    let b3 = key(3);
    let b4 = key(4);
    let b5 = key(5);
    port.commit(batch(
        1,
        vec![
            enter(b1, "=A1*2"),
            enter(b2, "=A2*2"),
            enter(b3, "100"),
            enter(b4, "=A4*2"),
            enter(b5, "=A5*2"),
        ],
    ))
    .unwrap();
    let answer = port
        .ask(
            (StructureOf {
                scope: SourceRef::Sheet(sheet),
            })
            .request(),
            BUDGET,
        )
        .unwrap();
    let answer = StructureOf::decode(answer).unwrap();
    assert_eq!(
        answer.body,
        Evidence::Derived {
            from: Derivation::Structure,
            at: answer.stamp,
            body: Structure {
                tables: Vec::new(),
                formulas: 4,
                standalone: Vec::new(),
                ports: Vec::new(),
                port_count: 0,
                values: Vec::new(),
                value_count: 0,
                runs: vec![FormulaRun {
                    extent: Area(b1, b5),
                    r1c1: "=RC[-1]*2".into(),
                    members: vec![Area(b1, b2), Area(b4, b5)],
                    exceptions: vec![b3],
                }],
            },
        }
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_formula_filled_across_is_one_run() {
    use calc_skin::query::StructureOf;

    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    port.commit(batch(1, vec![
        enter(at(2, 2), "=$A$1"), enter(at(2, 3), "=$A$1"), enter(at(2, 4), "=$A$1"),
        enter(at(3, 2), "=B2*2"), enter(at(3, 3), "=C2*2"), enter(at(3, 4), "=D2*3"),
        enter(at(2, 6), "=$A$1"),
    ])).unwrap();
    let answer = StructureOf::decode(port.ask(StructureOf { scope: SourceRef::Sheet(sheet) }.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body, .. } = answer.body else { panic!("the structure is derived") };
    let runs: Vec<_> = body.runs.iter().map(|run| (run.extent, run.members.clone(), run.r1c1.as_str())).collect();
    let (first, second) = (Area(at(2, 2), at(2, 4)), Area(at(3, 2), at(3, 3)));
    assert_eq!(runs, [(first, vec![first], "=R1C1"), (second, vec![second], "=R[-1]C*2")]);
    assert_eq!(body.standalone, [at(2, 6), at(3, 4)]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn source_watch_tracks_rtd_admission_without_calculating() {
    use calc_skin::query::{Query, SourceInventory};

    let (host, _) = workbook();
    let port = port(&host);
    let query = SourceInventory;
    let watch = port.watch(query.request(), BUDGET).unwrap();
    let original = port.next_frame().unwrap().unwrap();
    let topic = calc_host::TopicKey::new("DnaCalc.Price", "", &["LARK".into(), "last".into()]);
    let lease = calc_host::RtdLease(1);
    host.with_session(SelectionCause::Open, |session| {
        assert_eq!(
            session.update_rtd(
                topic.clone(),
                lease,
                3,
                calc_host::value::CalcValue::number(42.0)
            ),
            calc_host::RtdDisposition::Accepted
        );
    });
    let updated = port
        .next_frame()
        .unwrap()
        .expect("source observation frame");
    assert_eq!(updated.stamp, original.stamp);
    assert!(matches!(&updated.updates[..], [Update::Ready { watch: id, .. }] if *id == watch));
    let answer = SourceInventory::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.topics[0].sequence, 3);
    assert_eq!(
        answer.body.topics[0].last.value,
        RawValue::Number {
            bits: 42.0f64.to_bits()
        }
    );
    assert!(matches!(
        answer.body.topics[0].last.provenance,
        Provenance::External { .. }
    ));
    host.with_session(SelectionCause::Open, |session| {
        assert_eq!(
            session.retire_rtd(topic, lease),
            calc_host::RtdDisposition::Accepted
        );
    });
    let retired = port.next_frame().unwrap().expect("source retirement frame");
    assert_eq!(retired.stamp, original.stamp);
    assert!(
        SourceInventory::decode(port.ask(query.request(), BUDGET).unwrap())
            .unwrap()
            .body
            .topics
            .is_empty()
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dependency_atlas_counts_cross_sheet_readers_at_sheet_granularity() {
    let (host, report) = workbook();
    let connection = port(&host);
    let placement = query::NewSheetPlacement { name: "Inputs".into(), kind: PlacementKind::Scalar, shape: None };
    let placed = query::NewSheetPlacement::decode(connection.ask(placement.request(), BUDGET).unwrap()).unwrap();
    let data = Sheet(placed.body.at.0, placed.body.at.1);
    let a1 = Key(data.0, data.1, 1, 1);
    let b1 = Key(data.0, data.1, 1, 2);
    let c1 = Key(report.0, report.1, 1, 3);
    let c2 = Key(report.0, report.1, 2, 3);
    let mut new_sheet = batch(1, vec![
        Change::Model(ModelChange::InsertWorksheet { name: "Inputs".into(), sheet: data, hidden: false }),
    ]);
    new_sheet.base = Some(placed.stamp.model);
    connection.commit(new_sheet).unwrap();
    connection.commit(batch(2, vec![enter(a1, "3"), enter(b1, "4"), enter(c1, "=Inputs!A1+Inputs!B1"), enter(c2, "=C1+1")])).unwrap();
    while host.advance() {}
    let request = query::DependencyAtlasOf;
    let answer = query::DependencyAtlasOf::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.coverage, Coverage::Complete);
    let Evidence::Derived { from: Derivation::Dependencies, body, .. } = answer.body else {
        panic!("the sheet atlas is derived from the dependency graph");
    };
    assert_eq!(body.sheets.len(), 2);
    let [link] = body.links.as_slice() else { panic!("one cross-sheet link") };
    assert_eq!(link.consumer, report);
    assert_eq!(link.precedent, data);
    assert_eq!((link.readers, link.placed, link.dynamic), (1, 2, 0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cell_comparison_uses_current_numeric_values_and_bound_coverage() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let left = key(1, 3);
    let right = key(1, 4);
    connection.commit(batch(1, vec![
        enter(key(1, 1), "10"),
        enter(key(2, 1), "20"),
        enter(key(3, 1), "4"),
        enter(left, "=SUM(A1:A3)"),
        enter(right, "=SUM(A1:A2)"),
    ])).unwrap();
    while host.advance() {}

    let compare = || {
        let request = query::CompareCells { left, right };
        let answer = query::CompareCells::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
        let Evidence::Derived { body, .. } = answer.body else { panic!("currently bound comparison") };
        body
    };
    let compared = compare();
    assert_eq!(compared.difference, Some(4f64.to_bits()));
    assert_eq!(compared.common, 0);
    for (reads, end) in [(compared.left_only, 3), (compared.right_only, 2)] {
        let [read] = reads.as_slice() else { panic!("one differing placed area") };
        assert_eq!(read.kind, DependencyKind::Placed);
        assert_eq!(read.target, DependencyTarget::Source(SourceRef::Cells {
            sheet, areas: vec![Area(key(1, 1), key(end, 1))],
        }));
    }

    host.with_session(SelectionCause::Open, |session| {
        assert!(session.dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual)).accepted());
    });
    connection.commit(batch(2, vec![enter(key(1, 1), "11")])).unwrap();
    let pending = compare();
    assert_eq!(pending.difference, None);
    assert!(matches!(pending.left.provenance, Provenance::Stale { .. }));
    assert!(matches!(pending.right.provenance, Provenance::Stale { .. }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dependency_query_preserves_dynamic_edges_and_bounds_both_directions() {
    use calc_skin::query::{Deps, Query};

    let (host, sheet) = workbook();
    let port = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let b1 = Key(sheet.0, sheet.1, 1, 2);
    let c1 = Key(sheet.0, sheet.1, 1, 3);
    port.commit(batch(
        1,
        vec![
            enter(a1, "4"),
            enter(b1, "=INDIRECT(\"A1\")"),
            enter(c1, "=B1+1"),
        ],
    ))
    .unwrap();
    while host.advance() {}
    let upstream = Deps {
        of: target(c1),
        dir: DependencyDirection::Precedents,
        depth: 2,
        group: DependencyGrouping::Sheet,
    };
    let upstream = Deps::decode(port.ask(upstream.request(), BUDGET).unwrap()).unwrap();
    let at = upstream.stamp;
    assert_eq!(
        upstream.body,
        Evidence::Derived {
            from: Derivation::Dependencies,
            at,
            body: Dependencies {
                roots: vec![0],
                nodes: vec![c1, b1, a1]
                    .into_iter()
                    .map(|cell| DependencyTarget::Source(target(cell)))
                    .collect(),
                edges: vec![
                    DependencyEdge {
                        from: 0,
                        to: 1,
                        kind: DependencyKind::Placed
                    },
                    DependencyEdge {
                        from: 1,
                        to: 2,
                        kind: DependencyKind::Dynamic
                    },
                ],
                references: Vec::new(),
                sheets: vec![DependencySheetGroup {
                    sheet,
                    members: vec![0, 1, 2]
                }],
                unbound: Vec::new(),
            },
        }
    );

    let downstream = Deps {
        of: target(a1),
        dir: DependencyDirection::Dependents,
        depth: 2,
        group: DependencyGrouping::Reference,
    };
    let answer = Deps::decode(port.ask(downstream.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body, .. } = answer.body else {
        panic!("derived dependencies");
    };
    assert_eq!(
        body.nodes,
        vec![a1, b1, c1]
            .into_iter()
            .map(|cell| DependencyTarget::Source(target(cell)))
            .collect::<Vec<_>>()
    );
    assert_eq!(body.edges.len(), 2);
    assert!(matches!(
        port.ask(downstream.request(), Budget { edges: 1, ..BUDGET }),
        Err(Refusal::OverBudget { counts, .. }) if counts.edges == 2
    ));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dependency_query_preserves_spill_reference_identity() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let a1 = key(1, 1);
    let c1 = key(1, 3);
    connection
        .commit(batch(
            1,
            vec![enter(a1, "=SEQUENCE(3)"), enter(c1, "=SUM(A1#)")],
        ))
        .unwrap();
    while host.advance() {}

    let deps = |at, dir| {
        let request = query::Deps {
            of: target(at),
            dir,
            depth: 1,
            group: DependencyGrouping::Reference,
        };
        let answer =
            query::Deps::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
        let Evidence::Derived { body, .. } = answer.body else {
            panic!("dependency graph")
        };
        body
    };
    let forwards = deps(c1, DependencyDirection::Precedents);
    assert!(
        forwards
            .edges
            .iter()
            .any(|edge| edge.kind == DependencyKind::Dynamic
                && forwards.nodes[edge.to]
                    == DependencyTarget::Source(SourceRef::Cells {
                        sheet,
                        areas: vec![Area(a1, key(3, 1))],
                    }))
    );
    let backwards = deps(key(2, 1), DependencyDirection::Dependents);
    for (graph, kind) in [
        (forwards, DependencyKind::Placed),
        (backwards, DependencyKind::Reader),
    ] {
        let [reference] = graph.references.as_slice() else {
            panic!("one explicit spill operand")
        };
        assert_eq!(reference.edge.kind, kind);
        assert_eq!(reference.spelling, "A1#");
        assert_eq!(reference.source, SourceRef::Spill { anchor: a1 });
        assert_eq!(reference.published_extent, Some(Area(a1, key(3, 1))));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_n5u9c__a_spill_does_not_read_the_cells_it_fills_or_wants() {
    for blocked in [false, true] {
        let (host, sheet) = workbook();
        let connection = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let mut entries = vec![enter(at(1, 1), "2"), enter(at(3, 3), "=SEQUENCE(A1,2)")];
        if blocked {
            entries.push(enter(at(4, 3), "7"));
        }
        connection.commit(batch(1, entries)).unwrap();
        while host.advance() {}
        let query = query::Deps {
            of: target(at(3, 3)),
            dir: DependencyDirection::Precedents,
            depth: 1,
            group: DependencyGrouping::Reference,
        };
        let answer = query::Deps::decode(connection.ask(query.request(), BUDGET).unwrap()).unwrap();
        let Evidence::Derived { body, .. } = answer.body else { panic!("the graph is derived") };
        let read: Vec<_> = body.edges.iter().map(|edge| &body.nodes[edge.to]).collect();
        assert_eq!(read, [&DependencyTarget::Source(target(at(1, 1)))], "blocked: {blocked}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dependency_query_retains_bound_table_selectors() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    connection
        .commit(batch(
            1,
            vec![
                enter(key(1, 1), "Region"),
                enter(key(1, 2), "Amount"),
                enter(key(2, 1), "West"),
                enter(key(2, 2), "10"),
                enter(key(3, 1), "East"),
                enter(key(3, 2), "20"),
            ],
        ))
        .unwrap();
    while host.advance() {}
    host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let change = calc_host::TableChange::Create {
            area: Area(key(1, 1), key(3, 2)).area().unwrap(),
            name: "Orders".into(),
        };
        let receipt = session.dispatch(calc_host::SkinIntent::Command(
            calc_host::WorkbookCommand::Table { revision, change },
        ));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    let report = key(1, 4);
    connection
        .commit(batch(
            2,
            vec![enter(
                report,
                r#"=SUMIFS(Orders[Amount],Orders[Region],"West")"#,
            )],
        ))
        .unwrap();
    while host.advance() {}
    let request = query::Deps {
        of: SourceRef::Cells {
            sheet,
            areas: vec![Area(report, report)],
        },
        dir: DependencyDirection::Precedents,
        depth: 1,
        group: DependencyGrouping::Reference,
    };

    let answer = query::Deps::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body: graph, .. } = answer.body else {
        panic!("dependency graph")
    };
    assert_eq!(graph.edges.len(), 2);
    assert_eq!(graph.references.len(), 2);
    for (spelling, column) in [("Orders[Amount]", 2), ("Orders[Region]", 1)] {
        let reference = graph
            .references
            .iter()
            .find(|reference| reference.spelling == spelling)
            .unwrap();
        assert_eq!(reference.edge.kind, DependencyKind::Placed);
        assert_eq!(
            reference.source,
            SourceRef::Cells {
                sheet,
                areas: vec![Area(key(2, column), key(3, column))],
            }
        );
        assert_eq!(reference.published_extent, None);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn issues_retain_distinct_error_origins_and_count_possible_affected_cells() {
    use calc_skin::query::{IssuesIn, Query};

    let (host, sheet) = workbook();
    let port = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let a2 = Key(sheet.0, sheet.1, 2, 1);
    let a3 = Key(sheet.0, sheet.1, 3, 1);
    let b1 = Key(sheet.0, sheet.1, 1, 2);
    port.commit(batch(
        1,
        vec![
            enter(a1, "=1/0"),
            enter(a2, "=A1"),
            enter(a3, "=A2+1"),
            enter(b1, "=NA()"),
        ],
    ))
    .unwrap();
    while host.advance() {}
    let query = IssuesIn {
        scope: SourceRef::Workbook,
    };
    let reply = IssuesIn::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body, .. } = reply.body else {
        panic!("derived issue roots");
    };
    assert_eq!(
        body.roots,
        vec![
            ErrorRoot {
                at: a1,
                affected: 2
            },
            ErrorRoot {
                at: b1,
                affected: 0
            }
        ]
    );
    assert_eq!(
        body.errors[0],
        ErrorIssue {
            at: a1,
            code: "#DIV/0!".into(),
            origin: ErrorOrigin::RootCandidate,
            exact_root: Some(a1),
            named_errors: Vec::new(),
        }
    );
    for at in [a2, a3] {
        assert!(body.errors.contains(&ErrorIssue {
            at,
            code: "#DIV/0!".into(),
            origin: ErrorOrigin::CandidatePropagation { roots: vec![a1] },
            exact_root: (at == a2).then_some(a1),
            named_errors: Vec::new(),
        }));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn issues_report_only_names_that_produced_the_error_during_evaluation() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let direct = Key(sheet.0, sheet.1, 1, 1);
    let independent = Key(sheet.0, sheet.1, 2, 1);
    let stamp = connection
        .ask(WorkbookQuery::Summary, BUDGET)
        .unwrap()
        .stamp;
    let mut changes = batch(
        1,
        vec![
            Change::Model(ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::Define {
                    comment: None,
                    name: "Broken".into(),
                    formula: "=#REF!".into(),
                },
            }),
            enter(direct, "=Broken"),
            enter(independent, "=IF(FALSE,Broken,#REF!)"),
        ],
    );
    changes.base = Some(stamp.model);
    connection.commit(changes).unwrap();
    while host.advance() {}
    let request = query::IssuesIn {
        scope: SourceRef::Workbook,
    };
    let answer =
        query::IssuesIn::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body, .. } = answer.body else {
        panic!("worksheet error evidence")
    };
    assert_eq!(body.errors.len(), 2);
    let error = &body.errors[0];
    assert_eq!(error.at, direct);
    assert_eq!(error.code, "#REF!");
    let [name] = error.named_errors.as_slice() else {
        panic!("one executed definition")
    };
    assert_eq!(name.name, "Broken");
    assert_eq!(name.scope, NameScope::Workbook);
    assert_eq!(body.errors[1].at, independent);
    assert!(body.errors[1].named_errors.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn contributions_scan_every_position_and_use_the_formula_kernels_matches() {
    use calc_skin::query::{ContributionsAt, Query};

    let (host, sheet) = workbook();
    let port = port(&host);
    let key = |row, col| Key(sheet.0, sheet.1, row, col);
    let mut writes = Vec::new();
    for (row, region, status, amount) in [
        (1, "West", "Paid", "10"),
        (2, "East", "Paid", "17"),
        (3, "West", "Pending", "42"),
        (4, "East", "Pending", "99"),
    ] {
        writes.extend([
            enter(key(row, 1), region),
            enter(key(row, 2), status),
            enter(key(row, 3), amount),
        ]);
    }
    let at = key(1, 5);
    writes.push(enter(at, r#"=SUMIFS(C1:C5,A1:A5,"West",B1:B5,"Paid")"#));
    let committed = port.commit(batch(1, writes)).unwrap();
    while host.advance() {}
    let query = ContributionsAt { at };
    assert!(matches!(
        port.ask(query.request(), Budget { cells: 14, ..BUDGET }),
        Err(Refusal::OverBudget { counts, .. }) if counts.cells == 15
    ));
    let answer = ContributionsAt::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body, .. } = answer.body else {
        panic!("derived contributions");
    };
    assert_eq!(body.inspected, 5);
    assert_eq!(body.source, Area(key(1, 3), key(5, 3)));
    assert_eq!(
        body.result,
        RawValue::Number {
            bits: 10.0f64.to_bits()
        }
    );
    assert_eq!(body.matching_count, 1);
    assert_eq!(body.matching, vec![Area(key(1, 3), key(1, 3))]);
    assert_eq!(body.criteria[0].matching, 2);
    assert_eq!(
        body.criteria[0].failing_only_this,
        vec![Area(key(2, 3), key(2, 3))]
    );
    assert_eq!(
        body.criteria[1].failing_only_this,
        vec![Area(key(3, 3), key(3, 3))]
    );
    assert_eq!(body.undetermined, 0);
    assert_eq!(answer.stamp.model, committed.model);
    assert_eq!(answer.stamp.calc, committed.calc);
}

fn contribution_fixture() -> (SkinHost, Sheet) {
    let (host, sheet) = workbook();
    let port = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let changes = [
        (key(1, 1), "5"),
        (key(2, 1), "8"),
        (key(3, 1), "5"),
        (key(4, 1), "7"),
        (key(1, 2), "10"),
        (key(2, 2), "20"),
        (key(3, 2), "30"),
        (key(4, 2), "40"),
        (key(1, 4), "=FILTER(B1:B4,A1:A4=5)"),
        (key(1, 5), "=XLOOKUP(5,A1:A4,B1:B4,,0,-1)"),
        (key(6, 1), "5"),
        (key(6, 2), "7"),
        (key(6, 3), "5"),
        (key(6, 4), "8"),
        (key(7, 1), "10"),
        (key(7, 2), "20"),
        (key(7, 3), "30"),
        (key(7, 4), "40"),
        (key(8, 1), "=FILTER(A7:D7,A6:D6=5)"),
    ];
    port.commit(batch(
        1,
        changes
            .into_iter()
            .map(|(at, text)| enter(at, text))
            .collect(),
    ))
    .unwrap();
    while host.advance() {}

    (host, sheet)
}

fn contribution_at(host: &SkinHost, at: Key) -> Contributions {
    let query = query::ContributionsAt { at };
    let reply =
        query::ContributionsAt::decode(port(host).ask(query.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Derived { body, .. } = reply.body else {
        panic!("a kernel contribution report")
    };
    body
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn filter_contributions_report_the_kernel_mask() {
    let (host, sheet) = contribution_fixture();
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let filter = contribution_at(&host, key(1, 4));
    assert_eq!(filter.function, "FILTER");
    assert_eq!(filter.selected, None);
    assert_eq!((filter.inspected, filter.matching_count), (4, 2));
    assert_eq!(
        filter.matching,
        [Area(key(1, 2), key(1, 2)), Area(key(3, 2), key(3, 2))]
    );
    let column_filter = contribution_at(&host, key(8, 1));
    assert_eq!(column_filter.source, Area(key(7, 1), key(7, 4)));
    assert_eq!(
        column_filter.matching,
        [Area(key(7, 1), key(7, 1)), Area(key(7, 3), key(7, 3))]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lookup_contributions_distinguish_matches_and_the_selected_position() {
    let (host, sheet) = contribution_fixture();
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let lookup = contribution_at(&host, key(1, 5));
    assert_eq!(lookup.function, "XLOOKUP");
    assert_eq!(lookup.selected, Some(Area(key(3, 2), key(3, 2))));
    assert_eq!((lookup.inspected, lookup.matching_count), (4, 2));
    assert_eq!(
        lookup.matching,
        [Area(key(1, 2), key(1, 2)), Area(key(3, 2), key(3, 2))]
    );
    assert_eq!(
        lookup.result,
        RawValue::Number {
            bits: 30f64.to_bits()
        }
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn anchored_note_uses_one_undo_entry_and_round_trips_as_presentation() {
    use calc_skin::query::{NotesOf, Query};

    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let anchor = AnchorId(NonZeroU128::new(101).unwrap());
    let note = NoteId(NonZeroU128::new(102).unwrap());
    let text = "Check <West> & \"Paid\"\r\nbefore sign-off. _x0020_";
    let edit = batch(
        1,
        vec![
            Change::Presentation(PresentationChange::Bind {
                anchor,
                source: target(at),
            }),
            Change::Presentation(PresentationChange::PutNote {
                id: note,
                anchor,
                text: text.into(),
            }),
        ],
    );
    let preview = connection.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.kind(), Some(ChangeKind::Presentation));
    assert!(preview.writes.is_empty());
    let added = connection.commit(edit).unwrap();
    assert_eq!(added.model, preview.base.model);
    assert!(added.view > preview.base.view);

    let query = NotesOf {
        anchor: Some(anchor),
    };
    let read = |connection: &dyn WorkbookPort| {
        NotesOf::decode(connection.ask(query.request(), BUDGET).unwrap())
            .unwrap()
            .body
    };
    assert_eq!(
        read(&connection),
        vec![AnchoredNote {
            id: note,
            anchor,
            text: text.into(),
            source: Some(target(at)),
        }]
    );
    connection.run(Operation::Undo).unwrap();
    assert!(read(&connection).is_empty());
    connection.run(Operation::Redo).unwrap();
    assert_eq!(read(&connection)[0].text, text);

    host.with_session(SelectionCause::History, |session| {
        use calc_host::{Axis, AxisChange, AxisEdit, SkinIntent};
        let change = AxisEdit::new(sheet.id(), Axis::Rows, AxisChange::Insert, 1, 1).unwrap();
        let result = session.dispatch(SkinIntent::EditAxis(change));
        assert!(result.error.is_none(), "{:?}", result.error);
    });
    let moved = Key(sheet.0, sheet.1, 2, 1);
    assert_eq!(read(&connection)[0].source, Some(target(moved)));

    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session
            .save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap();
        bytes
    });
    let opened = SkinHost::new(
        HostSession::open(
            Arc::new(MemorySource::new(saved)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    );
    let reopened_connection = port(&opened);
    let reopened = read(&reopened_connection);
    assert_eq!(reopened.len(), 1);
    assert_eq!(reopened[0].id, note);
    assert_eq!(reopened[0].text, text);
    assert!(
        matches!(&reopened[0].source, Some(SourceRef::Cells { areas, .. }) if areas[0].0.2 == 2 && areas[0].0.3 == 1)
    );

    reopened_connection
        .commit(batch(
            2,
            vec![Change::Presentation(PresentationChange::RemoveAnchor {
                anchor,
            })],
        ))
        .unwrap();
    assert_eq!(read(&reopened_connection)[0].source, None);
    reopened_connection
        .commit(batch(
            3,
            vec![Change::Presentation(PresentationChange::RemoveNote {
                id: note,
            })],
        ))
        .unwrap();
    assert!(read(&reopened_connection).is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_view_part_answer_decodes_to_its_query_type() {
    use calc_skin::query::{AnchorFacts, Query, ViewPartOf};

    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = Key(sheet.0, sheet.1, 3, 2);
    let anchor = AnchorId(NonZeroU128::new(7).unwrap());
    connection
        .commit(batch(
            1,
            vec![Change::Presentation(PresentationChange::Bind {
                anchor,
                source: target(at),
            })],
        ))
        .unwrap();
    let part = ViewPartOf::decode(connection.ask(ViewPartOf.request(), BUDGET).unwrap())
        .unwrap()
        .body;
    assert!(!part.opaque);
    assert_eq!(
        part.anchors,
        vec![AnchorFacts {
            id: anchor,
            source: Some(target(at)),
            area: Some(Area(at, at)),
        }]
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_first_entry_on_a_new_sheet_keeps_its_apostrophe() {
    let (host, _) = workbook();
    let connection = port(&host);
    let placement = query::NewSheetPlacement { name: "Notebook".into(), kind: PlacementKind::Scalar, shape: None };
    let placed = query::NewSheetPlacement::decode(connection.ask(placement.request(), BUDGET).unwrap()).unwrap();
    let (at, label) = (placed.body.at, placed.body.label.unwrap());
    let mut edit = batch(1, vec![
        Change::Model(ModelChange::InsertWorksheet { name: "Notebook".into(), sheet: Sheet(at.0, at.1), hidden: false }),
        enter(label, "'2026"),
        enter(at, "12"),
    ]);
    edit.base = Some(placed.stamp.model);
    connection.commit(edit).unwrap();
    let cells = query::Cells { interest: Interest::Area(Area(label, at)) };
    let cells = query::Cells::decode(connection.ask(cells.request(), BUDGET).unwrap()).unwrap().body.cells;
    let text = |at| cells.iter().find(|cell| cell.at == at).unwrap().text.clone();
    assert_eq!((text(label).as_str(), text(at).as_str()), ("2026", "12"));
}

/// The page sends the view revision of the last answer back with its next edit of a view document.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_change_of_the_sheet_view_renews_the_revision_of_the_view_part() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let watch = port.watch(query::ViewPartOf.request(), BUDGET).unwrap();
    let first = port.next_frame().unwrap().unwrap();
    let workbook = first.stamp.workbook;
    let changed = port.run(Operation::ToggleGridlines { workbook, sheet }).unwrap();
    assert!(changed.view > first.stamp.view);
    let next = port.next_frame().unwrap().unwrap();
    assert_eq!(next.stamp.view, changed.view);
    assert!(next.updates.iter().any(|update| matches!(update, Update::Ready { watch: of, .. } if *of == watch)));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_view_document_round_trips_without_editing_the_workbook_model() {
    use calc_skin::query::ViewPartOf;

    let (host, _) = workbook();
    let connection = port(&host);
    let doc = DocId(NonZeroU128::new(121).unwrap());
    let body = serde_json::json!({"prose": "# West & East\n\n<Notes> ]]> _x0020_\r\n"});
    let edit = batch(
        1,
        vec![Change::Presentation(PresentationChange::CreateDoc {
            doc,
            expect_view_rev: None,
            view: ViewId("notebook".into()),
            sheet: None,
            schema: 1,
            body: body.clone(),
        })],
    );
    let preview = connection.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(
        preview.kind(),
        Some(ChangeKind::Presentation),
        "{preview:?}"
    );
    let committed = connection.commit(edit).unwrap();
    assert_eq!(committed.model, preview.base.model);
    assert!(committed.view > preview.base.view);

    let read = |connection: &dyn WorkbookPort| {
        ViewPartOf::decode(connection.ask(ViewPartOf.request(), BUDGET).unwrap())
            .unwrap()
            .body
    };
    assert_eq!(read(&connection).documents[0].body, body);
    let patch = |id, expect_view_rev| {
        batch(
            id,
            vec![Change::Presentation(PresentationChange::PatchDoc {
                doc,
                expect_view_rev,
                body: serde_json::json!({"prose": "Updated"}),
            })],
        )
    };
    assert!(connection.commit(patch(2, preview.base.view)).is_err());
    let patched = connection.commit(patch(3, committed.view)).unwrap();
    assert_eq!(patched.model, committed.model);
    assert!(patched.view > committed.view);

    let before = read(&connection);
    assert_eq!(
        before.documents[0].body,
        serde_json::json!({"prose": "Updated"})
    );
    connection.run(Operation::Undo).unwrap();
    assert_eq!(read(&connection).documents[0].body, body);
    connection.run(Operation::Undo).unwrap();
    assert!(read(&connection).documents.is_empty());
    connection.run(Operation::Redo).unwrap();

    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session
            .save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap();
        bytes
    });
    let reopened = SkinHost::new(
        HostSession::open(
            Arc::new(MemorySource::new(saved)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    );
    let reopened_port = port(&reopened);
    assert_eq!(read(&reopened_port).documents[0].body, body);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_vvu5q_a_workbook_holds_one_readable_suggestion() {
    let (host, _) = workbook();
    let connection = port(&host);
    let mut id = 0;
    let mut create = |tag: &str, schema, body: serde_json::Value| {
        id += 1;
        connection.commit(batch(id, vec![Change::Presentation(PresentationChange::CreateDoc {
            doc: DocId(NonZeroU128::new(id.into()).unwrap()),
            expect_view_rev: None,
            view: ViewId(tag.into()),
            sheet: None,
            schema,
            body,
        })]))
    };
    let arrangement = serde_json::to_value(calc_skin::Arrangement::classic_only()).unwrap();
    let view = serde_json::json!({
        "schema": "dna.view/1", "id": "custom.ledger", "name": "Ledger", "stage": { "id": "main", "block": "grid" }
    });
    assert!(create("arrangement", 2, arrangement.clone()).is_err());
    assert!(create("arrangement", 1, serde_json::json!({})).is_err());
    assert!(create("custom.other", 1, view.clone()).is_err());
    create("arrangement", 1, arrangement.clone()).unwrap();
    assert!(create("arrangement", 1, arrangement).is_err());
    create("custom.ledger", 1, view.clone()).unwrap();
    assert!(create("custom.ledger", 1, view).is_err());
}

/// The parts of the formula at `at` with their values, and the note under them.
fn parts(port: &impl WorkbookPort, at: Key) -> (Vec<(String, String)>, String) {
    let Evidence::Derived { body, .. } = ask(port, query::ExpressionTree { at }) else { panic!("no parts") };
    (body.steps.into_iter().map(|step| (step.text, step.value)).collect(), body.note)
}

fn shown_text(port: &impl WorkbookPort, at: Key) -> String {
    ask(port, query::Cells { interest: Interest::Area(Area(at, at)) }).cells[0].text.clone()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_random_formulas_parts_show_the_numbers_its_cell_shows() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    port.commit(batch(1, vec![
        enter(at(1), "=RANDARRAY(3)"),
        enter(at(10), "=ROUND(RAND()*1000000,0)+RANDBETWEEN(1,9)"),
        enter(at(11), "=IF(A10>0,RAND(),RAND())"),
    ]))
    .unwrap();
    while host.advance() {}
    for _ in 0..2 {
        let (steps, note) = parts(&port, at(1));
        let [(text, value)] = steps.as_slice() else { panic!("{steps:?}") };
        assert_eq!(text, "RANDARRAY(3)");
        let drawn: Vec<f64> = value.trim_matches(['{', '}']).split(';').map(|n| n.parse().unwrap()).collect();
        for (row, number) in (1..).zip(&drawn) {
            let shown: f64 = shown_text(&port, at(row)).parse().unwrap();
            assert!((shown - number).abs() < 1e-8, "{shown} {number}");
        }
        assert_eq!(drawn.len(), 3);
        assert!(note.contains("Together they give the result shown"), "{note}");

        let (steps, note) = parts(&port, at(10));
        assert_eq!(steps.last().unwrap().1, shown_text(&port, at(10)), "{steps:?}");
        assert!(note.contains("Together they give the result shown"), "{note}");
        let (steps, _) = parts(&port, at(11));
        assert!(steps.contains(&("RAND()".into(), "not evaluated".into())), "{steps:?}");
        // A new calculation draws new numbers, and the parts follow the cell.
        port.commit(batch(2, vec![enter(at(20), "1")])).unwrap();
        while host.advance() {}
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_formulas_parts_show_under_manual_calculation() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    port.commit(batch(1, vec![enter(at(1), "2"), enter(at(2), "=A1*10+1"), enter(at(3), "=IF(A2>5,A1*2,1)")])).unwrap();
    while host.advance() {}
    let (steps, _) = parts(&port, at(3));
    assert!(steps.contains(&("A1*2".into(), "4".into())), "{steps:?}");
    host.with_session(SelectionCause::Open, |session| {
        let receipt = session.dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        assert!(receipt.accepted(), "{:?}", receipt.error);
    });
    port.commit(batch(2, vec![enter(at(1), "3")])).unwrap();
    while host.advance() {}
    assert_eq!(shown_text(&port, at(2)), "21");
    let (steps, note) = parts(&port, at(2));
    assert_eq!(steps.last().unwrap(), &("A1*10+1".to_string(), "31".to_string()));
    assert!(note.contains("not calculated yet"), "{note}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn expression_structure_reads_live_let_bindings_through_the_workbook() {
    use calc_skin::query::ExpressionTree;

    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |column| Key(sheet.0, sheet.1, 1, column);
    port.commit(batch(
        1,
        vec![enter(at(1), "2"), enter(at(2), "=LET(q,A1*3,q+1)")],
    ))
    .unwrap();
    while host.advance() {}
    let query = ExpressionTree { at: at(2) };
    let read = || {
        let answer = ExpressionTree::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
        let Evidence::Derived {
            from: Derivation::ExpressionStructure,
            body,
            ..
        } = answer.body
        else {
            panic!("authoritative LET expression structure is missing");
        };
        body.steps
            .iter()
            .find(|step| step.text == "q+1")
            .unwrap_or_else(|| panic!("{body:?}"))
            .value
            .clone()
    };
    assert_eq!(read(), "7");
    port.commit(batch(2, vec![enter(at(1), "4")])).unwrap();
    while host.advance() {}
    assert_eq!(read(), "13");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn opening_an_automatic_workbook_publishes_calculated_spills() {
    let (source, sheet) = workbook();
    let anchor = Key(sheet.0, sheet.1, 1, 1);
    port(&source)
        .commit(batch(1, vec![enter(anchor, "=SEQUENCE(3)")]))
        .unwrap();
    while source.advance() {}
    let saved = source.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session
            .save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap();
        bytes
    });

    let (host, _) = workbook();
    let connection = host.connect(
        Origin::User {
            view: ViewId("notebook".into()),
        },
        WritePolicy::Commit,
    );
    connection.welcome().unwrap();
    let opened = connection.handle(Packet {
        envelope: Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::Open {
                name: "Opened spill.xlsx".into(),
            }),
        ),
        bytes: Some(saved),
    });
    assert!(matches!(
        opened.envelope.message,
        Message::WorkbookReply(WorkbookReply::Stamp(_))
    ));
    while host.advance() {}
    host.with_session(SelectionCause::Open, |session| {
        let selection = session.selection().clone();
        assert_eq!(
            session.dispatch(calc_host::SkinIntent::Select(selection)).seq,
            1,
            "opening a file preserves its automatic scheduling and does not issue Calculate Now"
        );
    });
    let query = query::Rows {
        source: SourceRef::Spill { anchor },
        filter: vec![],
        sort: vec![],
        window: RowWindow {
            offset: 0,
            limit: 3,
        },
    };
    let answer = query::Rows::decode(connection.ask(query.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.source_rows, 3);
    let cell = &answer.body.rows[2].cells[0];
    assert_eq!(cell.text, "3");
    assert!(matches!(
        cell.shown.provenance,
        Provenance::Calculated { .. }
    ));
}
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn local_rtd_clock_starts_paused_with_the_calculated_opening_tick() {
    use std::time::Duration;

    let (host, sheet) = workbook();
    host.enable_model_clock();
    let port = port(&host);
    let at = |column| Key(sheet.0, sheet.1, 1, column);
    port.commit(batch(
        1,
        vec![
            enter(at(2), "2"),
            enter(at(3), "FALSE"),
            enter(at(4), "0"),
            enter(at(5), "0"),
            enter(at(6), "TRUE"),
            enter(
                at(1),
                r#"=RTD("DnaCalc.Clock",,"stock","tick",B1,AND(C1,F1),D1,E1)"#,
            ),
        ],
    ))
    .unwrap();
    while host.advance() {}

    let read = query::Rows {
        source: target(at(1)),
        filter: Vec::new(),
        sort: Vec::new(),
        window: RowWindow {
            offset: 0,
            limit: 1,
        },
    };
    let read = || query::Rows::decode(port.ask(read.request(), BUDGET).unwrap()).unwrap();
    let opening = read();
    let actual = &opening.body.rows[0].cells[0].shown;
    assert_eq!(
        actual.value,
        RawValue::Number {
            bits: 0.0f64.to_bits()
        }
    );
    assert!(matches!(actual.provenance, Provenance::Calculated { .. }));
    let value = |n: f64| RawValue::Number { bits: n.to_bits() };
    let tick = || read().body.rows[0].cells[0].shown.value.clone();
    assert!(!host.advance_model_clock(Duration::from_secs(1)));
    assert_eq!(read().stamp, opening.stamp);

    port.commit(batch(2, vec![enter(at(3), "TRUE")])).unwrap();
    while host.advance() {}
    let running = read().stamp;
    assert!(!host.advance_model_clock(Duration::from_millis(499)));
    assert!(host.advance_model_clock(Duration::from_millis(1)));
    while host.advance() {}
    assert_eq!(tick(), value(1.0));
    assert_eq!(read().stamp.model, running.model);
    assert!(read().stamp.calc.0 > running.calc.0);

    port.commit(batch(3, vec![enter(at(6), "FALSE")])).unwrap();
    while host.advance() {}
    assert!(!host.advance_model_clock(Duration::from_secs(1)));
    assert_eq!(tick(), value(1.0));

    port.commit(batch(4, vec![enter(at(3), "FALSE"), enter(at(4), "1")]))
        .unwrap();
    while host.advance() {}
    assert_eq!(tick(), value(2.0));
    assert!(!host.advance_model_clock(Duration::from_secs(1)));

    port.commit(batch(5, vec![enter(at(5), "1")])).unwrap();
    while host.advance() {}
    assert_eq!(tick(), value(0.0));
}

/// dc-9v55h: a clock whose formula was cleared ticked on for as long as the workbook was open, and its model belonged to that
/// cell for good.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_clock_ends_soon_after_its_formula_is_cleared() {
    use std::time::Duration;

    let (host, sheet) = workbook();
    host.enable_model_clock();
    let port = port(&host);
    let at = |column| Key(sheet.0, sheet.1, 1, column);
    let clock = r#"=RTD("DnaCalc.Clock",,"stock","tick",10,TRUE)"#;
    let second = Duration::from_secs(1);
    let shown = |column| {
        host.with_session(SelectionCause::Open, |session| {
            let page = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at(column).cell().unwrap()] }).unwrap();
            match page.cells().iter().next().unwrap().value() {
                calc_host::ProjectedValue::Calculated { value, .. } => value.as_number(),
                _ => None,
            }
        })
    };
    port.commit(batch(1, vec![enter(at(1), clock)])).unwrap();
    while host.advance() {}
    assert!(host.advance_model_clock(second));
    while host.advance() {}
    assert_eq!(shown(1), Some(1.0));

    port.commit(batch(2, vec![enter(at(1), "")])).unwrap();
    while host.advance() {}
    host.advance_model_clock(second);
    for _ in 0..3 {
        assert!(!host.advance_model_clock(second), "nothing ticks any more");
    }
    port.commit(batch(3, vec![enter(at(2), clock)])).unwrap();
    while host.advance() {}
    assert_eq!(shown(2), Some(0.0), "another cell can have the model, which starts anew");
    assert!(host.advance_model_clock(second));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binding_snapshot_reads_calculated_outputs_at_one_workbook_generation() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |column| Key(sheet.0, sheet.1, 1, column);
    let mut changes = vec![enter(at(1), "2"), enter(at(2), "=A1*3")];
    let reads = (1..=2)
        .map(|column| {
            let anchor = AnchorId(NonZeroU128::new(u128::from(column)).unwrap());
            changes.push(Change::Presentation(PresentationChange::Bind {
                anchor,
                source: target(at(column)),
            }));
            BindingRead {
                bound: Bound {
                    anchor,
                    address: format!("Sheet1!{}1", char::from(b'A' + column as u8 - 1)),
                },
                kind: BindingKind::Value,
            }
        })
        .collect();
    port.commit(batch(1, changes)).unwrap();
    while host.advance() {}
    let query = query::ConsistentBindings { reads };
    let read = |budget| {
        query::ConsistentBindings::decode(port.ask(query.request(), budget).unwrap()).unwrap()
    };
    let values = |answer: &Answer<BindingSnapshot>| {
        answer.body.items.iter()
            .map(|item| {
                let BindingValue::Cell(cell) = item.value.as_ref().unwrap() else {
                    panic!("expected a cell");
                };
                cell.shown.value.clone()
            })
            .collect::<Vec<_>>()
    };
    let value = |n: f64| RawValue::Number { bits: n.to_bits() };
    let opening = read(BUDGET);
    assert_eq!(opening.coverage, Coverage::Complete);
    assert!(opening.body.captured_unix_ms.is_some());
    assert_eq!(values(&opening), [value(2.0), value(6.0)]);
    let limited = read(Budget { cells: 1, ..BUDGET });
    assert_eq!(limited.stamp, opening.stamp);
    assert!(matches!(limited.body.items[0].value, Ok(BindingValue::Cell(_))));
    assert!(matches!(limited.body.items[1].value, Err(Refusal::OverBudget { .. })));
    port.commit(batch(2, vec![enter(at(1), "5")])).unwrap();
    while host.advance() {}
    let current = read(BUDGET);
    assert!(current.stamp.calc.0 > opening.stamp.calc.0);
    assert_eq!(values(&current), [value(5.0), value(15.0)]);
    assert_eq!(values(&opening), [value(2.0), value(6.0)]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_agent_look_reaches_the_operator_without_editing_the_workbook() {
    let (host, _) = workbook();
    let operator = port(&host);
    let before = operator.next_frame().unwrap().unwrap().stamp;
    let agent = host.connect(
        Origin::Agent {
            agent: "audit assistant".into(),
            proposal: "calm-classic".into(),
        },
        WritePolicy::Propose,
    );
    agent.welcome().unwrap();
    let skin = serde_json::from_value(serde_json::json!({
        "schema": "dna.skin/1",
        "id": "calm-classic",
        "name": "Calm Classic",
        "theme": {
            "base": "cockpit-dark",
            "density": "working",
            "overrides": { "formula.font.size": "15.5px" }
        }
    })).unwrap();
    let look = TryOnPayload::Skin(Box::new(skin));
    let request = Operation::TryOn {
        expected: before,
        look: look.clone(),
    };
    let reply = agent.handle(Packet {
        envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Run(request.clone()))),
        bytes: None,
    });
    assert_eq!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(before)));
    assert_eq!(operator.run(request), Err(Refusal::PolicyRefused));
    let frame = operator.next_frame().unwrap().expect("operator receives the look");
    assert_eq!(frame.stamp, before);
    assert!(frame.events.contains(&Event::TryOn(LookOffer {
        at: before,
        agent: "audit assistant".into(),
        proposal: "calm-classic".into(),
        look: look.clone(),
    })));
    assert!(operator.next_frame().unwrap().is_none());

    let history = query::History::decode(operator.ask(query::History.request(), BUDGET).unwrap())
        .unwrap().body;
    assert!(history.undo.is_empty());

    let joined = port(&host);
    assert!(joined.next_frame().unwrap().unwrap().events.iter()
        .all(|event| !matches!(event, Event::TryOn(_))));
    let TryOnPayload::Skin(mut malformed) = look else { panic!("expected a skin") };
    malformed.pages.insert("unbound".into(), Page {
        schema: PageSchema::V1,
        title: "Unbound page".into(),
        input: InputPolicy::Live,
        root: PageNode::Part {
            id: "unbound".into(),
            component: "value".into(),
            bind: [("value".into(), Bound {
                anchor: AnchorId(NonZeroU128::new(991).unwrap()),
                address: "Sheet1!A1".into(),
            })].into(),
            props: Default::default(),
        },
    });
    assert!(agent.run(Operation::TryOn {
        expected: before,
        look: TryOnPayload::Skin(malformed),
    }).is_err());
    assert!(operator.next_frame().unwrap().is_none());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preview_effects_calculate_the_candidate_in_isolation() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let assumption = Key(sheet.0, sheet.1, 1, 1);
    let output = Key(sheet.0, sheet.1, 1, 2);
    connection.commit(batch(1, vec![enter(assumption, "3"), enter(output, "=A1*2")])).unwrap();
    while host.advance() {}
    let before = connection.next_frame().unwrap().unwrap().stamp;
    let candidate = batch(2, vec![enter(assumption, "4")]);
    let agent = host.connect(
        Origin::Agent { agent: "Planner assistant".into(), proposal: "assumption".into() },
        WritePolicy::Propose,
    );
    agent.welcome().unwrap();
    let preview = agent.preview(&candidate, PreviewDepth::WithEffects { budget: BUDGET }).unwrap();
    assert_eq!(agent.commit(candidate), Err(Refusal::PolicyRefused));
    assert!(preview.refusal.is_none(), "{preview:?}");
    let effect = preview.effects.iter().find(|effect| effect.at == output).unwrap();
    assert_eq!(effect.before.value, RawValue::Number { bits: 6.0f64.to_bits() });
    assert_eq!(effect.after.value, RawValue::Number { bits: 8.0f64.to_bits() });
    assert!(matches!(effect.before.provenance, Provenance::Calculated { .. }));
    assert!(matches!(effect.after.provenance, Provenance::Calculated { .. }));
    let live = ask(&connection, query::Cells { interest: Interest::Area(Area(output, output)) });
    assert_eq!(live.cells[0].shown.value, RawValue::Number { bits: 6.0f64.to_bits() });
    assert_eq!(preview.base, before);
    assert!(connection.next_frame().unwrap().is_none());
    assert_eq!(ask(&connection, query::History).undo.len(), 1);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preview_effects_refuses_volatile_dependencies_and_enforces_the_budget() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let input = Key(sheet.0, sheet.1, 1, 1);
    let output = Key(sheet.0, sheet.1, 1, 2);
    let volatile = Key(sheet.0, sheet.1, 1, 3);
    connection.commit(batch(1, vec![enter(input, "3"), enter(output, "=A1+C1"), enter(volatile, "=RAND()")])).unwrap();
    while host.advance() {}
    let before = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let candidate = batch(2, vec![enter(input, "4")]);
    let preview = connection.preview(&candidate, PreviewDepth::WithEffects { budget: BUDGET }).unwrap();
    assert!(matches!(&preview.refusal, Some(Refusal::NotModelled { owner, what })
        if owner == "dc-zh096" && what.contains("volatile")), "{preview:?}");
    assert_eq!(preview.writes.len(), 1);
    assert!(preview.effects.is_empty());
    let preview = connection.preview(&candidate, PreviewDepth::WithEffects {
        budget: Budget { cells: 0, ..BUDGET },
    }).unwrap();
    assert!(matches!(&preview.refusal, Some(Refusal::OverBudget { .. })), "{preview:?}");
    assert_eq!(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp, before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preview_effects_can_leave_an_unrelated_volatile_formula_outside_the_trial() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let input = Key(sheet.0, sheet.1, 1, 1);
    let output = Key(sheet.0, sheet.1, 1, 2);
    let unrelated = Key(sheet.0, sheet.1, 1, 26);
    connection.commit(batch(1, vec![
        enter(input, "3"),
        enter(output, "=A1*2"),
        enter(unrelated, "=RAND()"),
    ])).unwrap();
    while host.advance() {}
    let volatile = || ask(&connection, query::Cells {
        interest: Interest::Area(Area(unrelated, unrelated))
    }).cells[0].shown.clone();
    let before = volatile();
    let preview = connection.preview(&batch(2, vec![enter(input, "4")]),
        PreviewDepth::WithEffects { budget: BUDGET }).unwrap();
    assert!(preview.refusal.is_none(), "{preview:?}");
    assert_eq!(preview.effects.iter().map(|item| item.at).collect::<Vec<_>>(), [output]);
    assert_eq!(volatile(), before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preview_effects_include_new_spill_members() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let input = Key(sheet.0, sheet.1, 1, 1);
    let anchor = Key(sheet.0, sheet.1, 1, 2);
    let new_member = Key(sheet.0, sheet.1, 3, 2);
    connection.commit(batch(1, vec![enter(input, "2"), enter(anchor, "=SEQUENCE(A1,1)")])).unwrap();
    while host.advance() {}
    let candidate = batch(2, vec![enter(input, "3")]);
    let preview = connection.preview(&candidate, PreviewDepth::WithEffects { budget: BUDGET }).unwrap();
    assert!(preview.refusal.is_none(), "{preview:?}");
    let member = preview.effects.iter().find(|effect| effect.at == new_member).unwrap();
    assert_eq!(member.before.value, RawValue::Blank);
    assert_eq!(member.after.value, RawValue::Number { bits: 3.0f64.to_bits() });
    assert!(matches!(member.after.provenance, Provenance::Calculated { .. }));
    let live = ask(&connection, query::Cells { interest: Interest::Area(Area(new_member, new_member)) });
    assert!(live.cells.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn agent_proposal_accepts_only_the_reviewed_subset_and_undoes_each_unit() {
    let (host, sheet) = workbook();
    let operator = host.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    );
    operator.welcome().unwrap();
    let agent = host.connect(
        Origin::Agent {
            agent: "Jo".into(),
            proposal: "loan-assumptions".into(),
        },
        WritePolicy::Propose,
    );
    agent.welcome().unwrap();
    let principal = Key(sheet.0, sheet.1, 2, 2);
    let rate = Key(sheet.0, sheet.1, 3, 2);
    let term = Key(sheet.0, sheet.1, 4, 2);
    let output = Key(sheet.0, sheet.1, 6, 2);
    operator
        .commit(batch(
            1,
            vec![
                enter(principal, "30"),
                enter(rate, "2"),
                enter(term, "1"),
                enter(output, "=B2*B3/B4"),
            ],
        ))
        .unwrap();
    while host.advance() {}
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let watch = operator.watch(WorkbookQuery::Proposals, BUDGET).unwrap();
    operator.next_frame().unwrap().unwrap();
    let unit = |id: &str, need: Option<&str>, at, text: &str| {
        let mut batch = batch(1, vec![enter(at, text)]);
        batch.expects = vec![target(at)];
        ProposalUnit {
            id: UnitId(id.into()),
            needs: need.into_iter().map(|name| UnitId(name.into())).collect(),
            batch,
        }
    };
    agent
        .run(Operation::Propose(Proposal {
            at: stamp,
            intent: "Review planner assumptions".into(),
            units: vec![
                unit("principal", None, principal, "40"),
                unit("rate", Some("principal"), rate, "3"),
                unit("term", None, term, "2"),
            ],
        }))
        .unwrap();
    assert_eq!(
        operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp,
        stamp
    );
    assert_eq!(ask(&operator, query::Proposals).len(), 1);
    let offered = operator.next_frame().unwrap().unwrap();
    assert_eq!(offered.stamp, stamp);
    assert!(offered.updates.iter().any(|update| matches!(update,
        Update::Ready { watch: id, .. } if *id == watch
    )));
    let request = |name: &str| UnitId(name.into());
    let proposal = ProposalId("loan-assumptions".into());
    let decide = |accept: Vec<UnitId>, reject: Vec<UnitId>| Operation::Decide {
        proposal: proposal.clone(),
        accept,
        reject,
    };
    assert!(
        operator
            .run(decide(vec![request("rate")], Vec::new()))
            .is_err()
    );
    assert_eq!(
        operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp,
        stamp
    );
    let packet = operator.handle(Packet {
        envelope: Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::PreviewProposal {
                proposal: proposal.clone(),
                units: vec![request("rate"), request("principal")],
                depth: PreviewDepth::WithEffects { budget: BUDGET },
            }),
        ),
        bytes: None,
    });
    let Message::WorkbookReply(WorkbookReply::Preview(preview)) = packet.envelope.message else {
        panic!("expected a preview");
    };
    assert!(preview.refusal.is_none(), "{preview:?}");
    assert_eq!(
        preview
            .writes
            .iter()
            .map(|write| write.at)
            .collect::<Vec<_>>(),
        [principal, rate]
    );
    assert_eq!(
        preview
            .effects
            .iter()
            .find(|effect| effect.at == output)
            .unwrap()
            .after
            .value,
        RawValue::Number {
            bits: 120.0f64.to_bits()
        }
    );
    operator
        .run(decide(
            vec![request("rate"), request("principal")],
            vec![request("term")],
        ))
        .unwrap();
    while host.advance() {}
    let value = |at| {
        ask(
            &operator,
            query::Cells {
                interest: Interest::Area(Area(at, at)),
            },
        )
        .cells[0]
            .shown
            .value
            .clone()
    };
    assert_eq!(
        value(term),
        RawValue::Number {
            bits: 1.0f64.to_bits()
        }
    );
    assert_eq!(
        value(output),
        RawValue::Number {
            bits: 120.0f64.to_bits()
        }
    );
    let history = ask(&operator, query::History);
    assert_eq!(history.undo.len(), 3);
    assert!(matches!(history.undo[0].origin, Origin::Agent { .. }));
    assert_eq!(history.undo[0].group, history.undo[1].group);
    assert!(history.undo[0].group.is_some());
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(
        value(output),
        RawValue::Number {
            bits: 80.0f64.to_bits()
        }
    );
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(
        value(output),
        RawValue::Number {
            bits: 60.0f64.to_bits()
        }
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn stale_proposal_refuses_every_unit_and_returns_reviewed_and_current_inputs() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let agent = host.connect(
        Origin::Agent {
            agent: "Jo".into(),
            proposal: "shared-assumptions".into(),
        },
        WritePolicy::Propose,
    );
    agent.welcome().unwrap();
    let a = Key(sheet.0, sheet.1, 1, 1);
    let b = Key(sheet.0, sheet.1, 1, 2);
    let c = Key(sheet.0, sheet.1, 1, 3);
    operator
        .commit(batch(1, vec![enter(a, "1"), enter(b, "2"), enter(c, "3")]))
        .unwrap();
    let exposed = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let unit = |id: &str, at, text: &str| {
        let mut batch = batch(1, vec![enter(at, text)]);
        batch.expects = vec![target(at)];
        ProposalUnit {
            id: UnitId(id.into()),
            needs: Vec::new(),
            batch,
        }
    };
    let proposal = ProposalId("shared-assumptions".into());
    agent
        .run(Operation::Propose(Proposal {
            at: exposed,
            intent: "Review three inputs".into(),
            units: vec![unit("a", a, "10"), unit("b", b, "20"), unit("c", c, "30")],
        }))
        .unwrap();
    operator.commit(batch(2, vec![enter(b, "25"), enter(c, "35")])).unwrap();
    let before_decide = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let decision = Operation::Decide {
        proposal,
        accept: vec![UnitId("a".into()), UnitId("b".into())],
        reject: Vec::new(),
    };
    assert_eq!(agent.run(decision.clone()), Err(Refusal::PolicyRefused));
    let Err(Refusal::Conflict {
        base,
        conflicts,
        diffs,
    }) = operator.run(decision)
    else {
        panic!("expected both units to be refused for an intervening cell edit");
    };
    assert_eq!(base, exposed.model);
    assert_eq!(conflicts, vec![Target::Source(target(b))]);
    assert_eq!(
        diffs,
        vec![ModelWriteDiff {
            at: b,
            before: Some("2".into()),
            after: Some("25".into())
        }]
    );
    let first = ask(
        &operator,
        query::Cells {
            interest: Interest::Area(Area(a, a)),
        },
    );
    assert_eq!(first.cells[0].input, "1");
    assert_eq!(
        operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp,
        before_decide
    );
    assert_eq!(ask(&operator, query::History).undo.len(), 2);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn proposal_trail_records_decisions_and_undo_in_the_saved_view_part() {
    let intent = "Check revised\nassumptions \"<xml>\" _x0041_ \u{0001}";
    let (host, sheet) = workbook();
    let operator = port(&host);
    let agent = host.connect(
        Origin::Agent {
            agent: "Planner assistant".into(),
            proposal: "adjust-inputs".into(),
        },
        WritePolicy::Propose,
    );
    agent.welcome().unwrap();
    let a = Key(sheet.0, sheet.1, 1, 1);
    let b = Key(sheet.0, sheet.1, 1, 2);
    operator
        .commit(batch(1, vec![enter(a, "3"), enter(b, "4")]))
        .unwrap();
    let at = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let unit = |name: &str, at, text: &str| ProposalUnit {
        id: UnitId(name.into()),
        needs: Vec::new(),
        batch: batch(1, vec![enter(at, text)]),
    };
    agent
        .run(Operation::Propose(Proposal {
            at,
            intent: intent.into(),
            units: vec![unit("first", a, "10"), unit("second", b, "11")],
        }))
        .unwrap();
    operator
        .run(Operation::Decide {
            proposal: ProposalId("adjust-inputs".into()),
            accept: vec![UnitId("first".into())],
            reject: vec![UnitId("second".into())],
        })
        .unwrap();
    host.with_session(SelectionCause::Open, |session| {
        let receipt = session.dispatch(calc_host::SkinIntent::Edit {
            edits: vec![calc_host::CellEdit::Clear {
                area: calc_host::value::GridArea::cell(b.cell().unwrap()),
            }],
        });
        assert!(receipt.error.is_none());
    });
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, query::ViewPartOf).trail.events.len(), 2);
    operator.run(Operation::Undo).unwrap();
    let view = ask(&operator, query::ViewPartOf);
    assert!(view.trail.enabled);
    assert_eq!(
        view.trail
            .events
            .iter()
            .map(|item| item.outcome)
            .collect::<Vec<_>>(),
        [
            TrailOutcome::Accepted,
            TrailOutcome::Rejected,
            TrailOutcome::Undone
        ]
    );
    assert_eq!(view.trail.events[2].unit, UnitId("first".into()));
    assert_eq!(view.trail.events[2].agent, "Planner assistant");
    assert_eq!(view.trail.events[2].intent, intent);
    assert!(!view.trail.events[2].targets.is_empty());
    assert!(
        view.trail
            .events
            .iter()
            .all(|item| item.timestamp_millis > 0)
    );

    let released = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session
            .save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap();
        bytes
    });
    let reopened = SkinHost::new(
        HostSession::open(
            Arc::new(MemorySource::new(released)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap(),
    );
    assert_eq!(ask(&port(&reopened), query::ViewPartOf).trail, view.trail);
    reopened.with_session(SelectionCause::Open, |session| {
        let source = session.host().model().view_part().source().unwrap();
        assert!(!source.contains(&1), "The saved XML contains U+0001");
        assert!(std::str::from_utf8(source).unwrap().contains("_x0001_"));
    });

    operator
        .commit(batch(
            2,
            vec![Change::Presentation(PresentationChange::Trail {
                enabled: false,
            })],
        ))
        .unwrap();
    let at = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let second = host.connect(
        Origin::Agent {
            agent: "Planner assistant".into(),
            proposal: "disabled".into(),
        },
        WritePolicy::Propose,
    );
    second.welcome().unwrap();
    second
        .run(Operation::Propose(Proposal {
            at,
            intent: "Try a later input".into(),
            units: vec![unit("later", a, "5")],
        }))
        .unwrap();
    operator
        .run(Operation::Decide {
            proposal: ProposalId("disabled".into()),
            accept: vec![UnitId("later".into())],
            reject: Vec::new(),
        })
        .unwrap();
    let disabled = ask(&operator, query::ViewPartOf).trail;
    assert!(!disabled.enabled);
    assert_eq!(disabled.events, view.trail.events);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn view_trail_caps_records_and_counts_the_earliest_evictions() {
    use calc_doc_model::{TRAIL_LIMIT, ViewTrail, ViewTrailEvent, ViewTrailOutcome};
    let event = |i: usize| ViewTrailEvent {
        timestamp_millis: i as u64 + 1,
        agent: "Planner assistant".into(),
        proposal: "adjust-inputs".into(),
        unit: i.to_string(),
        intent: "Check revised assumptions".into(),
        targets: vec!["Sheet1!A1".into()],
        outcome: ViewTrailOutcome::Accepted,
    };
    let mut trail = ViewTrail::default();
    trail.record((0..=TRAIL_LIMIT).map(event));
    assert_eq!(trail.dropped, 1);
    assert_eq!(trail.events().len(), TRAIL_LIMIT);
    assert_eq!(trail.events().first().unwrap().unit, "1");
    trail.enabled = false;
    trail.record([event(TRAIL_LIMIT + 1)]);
    assert_eq!(trail.dropped, 1);
    assert_eq!(trail.events().last().unwrap().unit, TRAIL_LIMIT.to_string());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn iteration_reports_actual_pass_count_and_terminal_residual() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let peer = Key(sheet.0, sheet.1, 1, 2);
    host.with_session(SelectionCause::Open, |session| {
        let receipt = session.dispatch(calc_host::SkinIntent::Edit {
            edits: vec![calc_host::CellEdit::SetIteration(calc_host::IterationSettings::new(true, 3, 0.01))],
        });
        assert!(receipt.accepted(), "{receipt:?}");
    });
    connection.commit(batch(1, vec![enter(at, "=(B1+1)/2"), enter(peer, "=A1")])).unwrap();
    while host.advance() {}
    let q = query::Cells { interest: Interest::Area(Area(at, at)) };
    let answer = query::Cells::decode(connection.ask(q.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body.cells[0].shown.value, RawValue::Number { bits: 0.875f64.to_bits() });
    let request = query::CalcIteration;
    let answer = query::CalcIteration::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    let Evidence::Observed { body, .. } = answer.body else { panic!("observed iteration") };
    assert_eq!(body.passes, 3);
    assert_eq!(body.residual_bits, Some(0.125f64.to_bits()));
    assert_eq!(body.max_change_bits, 0.01f64.to_bits());
    assert_eq!(body.stop, IterationStop::MaximumIterations);
    assert_eq!(body.members, [at, peer]);
    assert!(body.reads.contains(&IterationRead { reader: at, source: peer, current_pass: false }));
    assert!(body.reads.contains(&IterationRead { reader: peer, source: at, current_pass: true }));
    // Excel's status bar then says Calculate for as long as the cycle stands: nothing runs any more.
    let status = ask(&connection, query::CalcState);
    assert_eq!((status.word(), status.running), ("Calculate", None));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn execution_is_observed_only_when_requested_on_the_recalculation_route() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    connection.commit(batch(1, vec![
        enter(at(1, 1), "2"),
        enter(at(1, 2), "=A1*2"),
        enter(at(1, 3), "=B1+1"),
    ])).unwrap();
    while host.advance() {}

    let read = || {
        let request = query::CalcExecution;
        query::CalcExecution::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap().body
    };
    assert!(matches!(read(), Evidence::Unavailable { .. }));
    connection.run(Operation::CalculateObserved).unwrap();
    while host.advance() {}
    let Evidence::Observed { body, .. } = read() else { panic!("observed dispatch evidence") };
    assert!(body.finished);
    assert_eq!(body.total_entries, 2);
    assert_eq!(body.bands.len(), 2);
    assert_eq!(body.bands.iter().map(|band| band.cells[0]).collect::<Vec<_>>(), [at(1, 2), at(1, 3)]);
    assert!(body.bands.iter().all(|band| !band.workers));

    connection.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
    while host.advance() {}
    assert!(matches!(read(), Evidence::Unavailable { .. }));
}

fn changed_cells_fixture() -> (Vec<query::FormulaResultChange>, Sheet) {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let mut initial = batch(1, vec![
        enter(at(1, 1), "2"), enter(at(1, 2), "=A1*2"), enter(at(1, 4), "=SEQUENCE(2,1,A1)"),
        Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "AliasValue".into(), formula: "=Sheet1!$B$1".into(), comment: None },
        }),
    ]);
    initial.base = Some(stamp.model);
    connection.commit(initial).unwrap();
    while host.advance() {}
    connection.commit(batch(2, vec![enter(at(1, 1), "3")])).unwrap();
    while host.advance() {}
    let answers = connection.ask(query::CalcChanges.request(), BUDGET).unwrap();
    let Evidence::Observed { body, .. } = query::CalcChanges::decode(answers).unwrap().body else {
        panic!("latest publication must carry changes");
    };
    (body, sheet)
}


#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn calculation_changes_report_a_published_spill_follower() {
    let (changes, sheet) = changed_cells_fixture();
    let follower = Key(sheet.0, sheet.1, 2, 4);
    let change = changes.iter().find(|change| change.at == follower)
        .expect("the evaluated spill follower changed");
    assert_eq!(change.spill_anchor, Some(Key(sheet.0, sheet.1, 1, 4)));
    assert_eq!(change.before.value, Some(RawValue::Number { bits: 3f64.to_bits() }));
    assert_eq!(change.after.value, Some(RawValue::Number { bits: 4f64.to_bits() }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn calculation_changes_identify_a_stable_workbook_name_for_the_changed_cell() {
    let (changes, sheet) = changed_cells_fixture();
    let cell = Key(sheet.0, sheet.1, 1, 2);
    let change = changes.iter().find(|change| change.at == cell).unwrap();
    assert_eq!(change.before.value, Some(RawValue::Number { bits: 4f64.to_bits() }));
    assert_eq!(change.after.value, Some(RawValue::Number { bits: 6f64.to_bits() }));
    assert_eq!(change.aliases, [query::ResultAlias { name: "AliasValue".into(), scope: NameScope::Workbook }]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn live_topics_count_host_admissions_independently_of_the_provider_sequence() {
    let (host, _) = workbook();
    let connection = port(&host);
    let topic = calc_host::TopicKey::new("DnaCalc.Price", "", &["LARK".into(), "last".into()]);
    let lease = calc_host::RtdLease(1);
    host.with_session(SelectionCause::Open, |session| {
        for (sequence, disposition) in [
            (3, calc_host::RtdDisposition::Accepted),
            (5, calc_host::RtdDisposition::Accepted),
            (4, calc_host::RtdDisposition::StaleSequence),
        ] {
            let update = session.update_rtd(topic.clone(), lease, sequence, calc_host::value::CalcValue::number(sequence as f64));
            assert_eq!(update, disposition);
        }
    });
    host.with_session(SelectionCause::Open, |session| {
        assert_eq!(session.retire_rtd(topic.clone(), calc_host::RtdLease(0)), calc_host::RtdDisposition::Accepted);
    });
    let request = query::SourceInventory;
    let answer = query::SourceInventory::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap();
    let [source] = answer.body.topics.as_slice() else { panic!("one connected topic") };
    assert_eq!(source.sequence, 5);
    let receipt = source.receipt.unwrap();
    assert_eq!(receipt.received, 2);
    assert_eq!(receipt.timed_received, 2);
    assert!(receipt.first_unix_ms.unwrap() <= receipt.last_unix_ms.unwrap());
    host.with_session(SelectionCause::Open, |session| {
        let accepted = session.take_rtd_admissions();
        assert_eq!(accepted.iter().map(|record| record.sequence).collect::<Vec<_>>(), [3, 5]);
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn preview_effects_scope_an_edited_formula_and_reject_an_unread_spill_cell() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let edited = at(1, 2);
    connection.commit(batch(1, vec![
        enter(at(1, 1), "3"),
        enter(edited, "=A1*2"),
        enter(at(1, 4), "=SEQUENCE(2)"),
        enter(at(1, 5), "=RAND()"),
    ])).unwrap();
    while host.advance() {}
    let before = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let trial = |formula| connection.preview(
        &batch(2, vec![enter(edited, formula)]),
        PreviewDepth::WithEffects { budget: BUDGET },
    ).unwrap();
    let scoped = trial("=A1*3");
    assert!(scoped.refusal.is_none(), "{scoped:?}");
    assert!(scoped.warnings.iter().any(|warning| warning.contains("scoped to the edited formulas")));
    let [effect] = scoped.effects.as_slice() else { panic!("one observed edited formula") };
    assert_eq!(effect.at, edited);
    assert_eq!(effect.before.value, RawValue::Number { bits: 6f64.to_bits() });
    assert_eq!(effect.after.value, RawValue::Number { bits: 9f64.to_bits() });
    let uncertain = trial("=A1*3+D2");
    assert!(matches!(uncertain.refusal, Some(Refusal::NotModelled { .. })), "{uncertain:?}");
    assert!(uncertain.effects.is_empty());
    let expanding = trial("=SEQUENCE(2)");
    assert!(matches!(expanding.refusal, Some(Refusal::NotModelled { .. })), "{expanding:?}");
    assert!(expanding.effects.is_empty());
    assert_eq!(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp, before);
}
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pivot_cache_freshness_tracks_source_changes_and_refresh() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    connection.commit(batch(1, vec![
        enter(at(1, 1), "Region"), enter(at(1, 2), "Amount"),
        enter(at(2, 1), "West"), enter(at(2, 2), "2"),
        enter(at(3, 1), "East"), enter(at(3, 2), "5"),
        enter(at(4, 1), "West"), enter(at(4, 2), "7"),
    ])).unwrap();
    while host.advance() {}
    let name = host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let source = Area(at(1, 1), at(4, 2)).area().unwrap();
        let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::PivotCreate {
            revision, source, destination: "M3".into(), row: 0, value: 1, subtotal: "sum".into(),
        }));
        assert!(receipt.accepted(), "{receipt:?}");
        session.host().model().definitions().pivots().tables().next().unwrap().name.clone()
    });
    let inventory = query::Inventory { kinds: vec![InventoryKind::PivotTables] };
    let answer = query::Inventory::decode(connection.ask(inventory.request(), BUDGET).unwrap()).unwrap();
    assert!(matches!(&answer.body[..], [InventoryItem::PivotTable { name: held, .. }] if held == &name));
    let compare = || {
        let request = query::PivotFreshnessAt { at: at(3, 13) };
        query::PivotFreshnessAt::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap().body
    };
    let initial = compare();
    assert_eq!(initial.freshness, PivotFreshness::Current);
    let read_at = initial.observed_refresh_unix_ms.expect("measured creation time");
    connection.commit(batch(2, vec![enter(at(2, 2), "3")])).unwrap();
    while host.advance() {}
    let stale = compare();
    assert_eq!(stale.freshness, PivotFreshness::Stale);
    assert_eq!(stale.observed_refresh_unix_ms, Some(read_at));
    let before = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let mut request = batch(3, vec![Change::Model(ModelChange::RefreshPivot { at: at(3, 13), expected: before })]);
    request.base = Some(before.model);
    request.workbook = Some(before.workbook);
    request.label = Some("Refresh PivotTable".into());
    let review = connection.preview(&request, PreviewDepth::WritesOnly).unwrap();
    assert!(review.refusal.is_none(), "{review:?}");
    assert_eq!(review.base, before);
    assert!(review.properties.iter().any(|change| matches!(change, ModelPropertyDiff::Scope {
        source: SourceRef::Cells { areas, .. }, property: ModelProperty::PivotCache,
    } if areas.iter().any(|area| area.0 == at(3, 13)))));
    assert_eq!(compare(), stale);
    assert_eq!(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp, before);
    let committed = connection.commit(request.clone()).unwrap();
    assert!(committed.model > before.model);
    assert_eq!(connection.commit(request).unwrap(), committed);
    while host.advance() {}
    let refreshed = compare();
    assert_eq!(refreshed.freshness, PivotFreshness::Current);
    assert!(refreshed.observed_refresh_unix_ms.unwrap() >= read_at);
    connection.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(compare(), stale);
    connection.run(Operation::Redo).unwrap();
    while host.advance() {}
    assert_eq!(compare(), refreshed);
}

/// Data > Refresh All: two PivotTables with a cache each read their sources again, and Undo takes them back one by one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__refresh_all_has_every_pivot_table_read_its_source() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut entries = Vec::new();
    for column in [1, 4] {
        entries.extend([
            enter(at(1, column), "Region"), enter(at(1, column + 1), "Amount"),
            enter(at(2, column), "West"), enter(at(2, column + 1), "2"),
            enter(at(3, column), "East"), enter(at(3, column + 1), "5"),
        ]);
    }
    connection.commit(batch(1, entries)).unwrap();
    while host.advance() {}
    host.with_session(SelectionCause::Open, |session| {
        for (column, destination) in [(1, "M3"), (4, "R3")] {
            let revision = session.host().revision().get();
            let source = Area(at(1, column), at(3, column + 1)).area().unwrap();
            let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::PivotCreate {
                revision, source, destination: destination.into(), row: 0, value: 1, subtotal: "sum".into(),
            }));
            assert!(receipt.accepted(), "{receipt:?}");
        }
    });
    let compare = |column| {
        let request = query::PivotFreshnessAt { at: at(3, column) };
        query::PivotFreshnessAt::decode(connection.ask(request.request(), BUDGET).unwrap()).unwrap().body.freshness
    };
    connection.commit(batch(2, vec![enter(at(2, 2), "3"), enter(at(2, 5), "4")])).unwrap();
    while host.advance() {}
    assert_eq!([compare(13), compare(18)], [PivotFreshness::Stale; 2]);
    let workbook = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    connection.run(Operation::RefreshAll { workbook }).unwrap();
    while host.advance() {}
    assert_eq!([compare(13), compare(18)], [PivotFreshness::Current; 2]);
    // The newest PivotTable is the first of its worksheet, so the older one was read last.
    connection.run(Operation::Undo).unwrap();
    assert_eq!([compare(13), compare(18)], [PivotFreshness::Stale, PivotFreshness::Current]);
}

/// The field list: what it is told of a PivotTable, and the arrangements it asks for.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__a_pivot_tables_fields_are_told_and_moved() {
    use calc_skin::{PivotArrangement, PivotPlace::{Field, Values}, PivotSummary, PivotValue};
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut entries = Vec::new();
    for (row, texts) in [["Region", "Product", "Amount"], ["West", "Tea", "2"], ["East", "Tea", "5"], ["West", "Milk", "7"]].iter().enumerate() {
        entries.extend(texts.iter().enumerate().map(|(column, text)| enter(at(row as u32 + 1, column as u32 + 1), text)));
    }
    connection.commit(batch(1, entries)).unwrap();
    while host.advance() {}
    host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let source = Area(at(1, 1), at(4, 3)).area().unwrap();
        let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::PivotCreate {
            revision, source, destination: "F5".into(), row: 0, value: 2, subtotal: "sum".into(),
        }));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    let facts = |row, column| ask(&connection, query::PivotAt { at: at(row, column) });
    assert_eq!(facts(1, 1), None);
    let held = facts(6, 6).unwrap();
    assert_eq!(held.source.as_deref(), Some("Sheet1!A1:C4"));
    assert_eq!(held.fields.iter().map(|field| (field.name.as_str(), field.numeric)).collect::<Vec<_>>(),
        [("Region", false), ("Product", false), ("Amount", true)]);
    let sum = PivotValue { held: Some(0), field: 2, summary: PivotSummary::Sum, caption: "Sum of Amount".into() };
    assert_eq!(held.arrangement, PivotArrangement { rows: vec![Field(0)], values: vec![sum.clone()], ..Default::default() });

    let mut arrange = |id, arrangement: PivotArrangement| {
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(ModelChange::ArrangePivot { at: at(5, 6), arrangement })]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        connection.commit(request).map(|_| while host.advance() {})
    };
    let max = PivotValue { held: None, field: 2, summary: PivotSummary::Max, caption: "Highest".into() };
    let wanted = PivotArrangement { rows: vec![Field(1)], columns: vec![Values], filters: vec![0], values: vec![sum, max.clone()] };
    arrange(2, wanted.clone()).unwrap();
    let held = facts(6, 6).unwrap();
    assert_eq!(held.arrangement, PivotArrangement { values: vec![wanted.values[0].clone(), PivotValue { held: Some(1), ..max }], ..wanted });
    // A report filter stands two rows above the table, and the table is found from there too.
    assert_eq!(facts(held.area.0.2 - 2, 6).map(|facts| facts.name), Some(held.name.clone()));
    let text = |row, column| ask(&connection, query::Cells { interest: Interest::Area(Area(at(row, column), at(row, column))) }).cells.first().map(|cell| cell.text.clone());
    let top = held.area.0.2;
    assert_eq!([text(top, 8), text(top + 1, 6), text(top + 1, 7), text(top + 1, 8)].map(Option::unwrap_or_default), ["Highest", "Milk", "7", "7"]);

    // Move PivotTable gives it another first cell. Its report filters go along.
    let mut change = |id, change| {
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(change)]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        connection.commit(request).map(|_| while host.advance() {})
    };
    let top = held.area.0;
    change(3, ModelChange::MovePivot { at: top, to: at(30, 2) }).unwrap();
    let moved = facts(30, 2).unwrap();
    assert_eq!((moved.area.0, moved.arrangement.filters.as_slice()), (at(30, 2), &[0][..]));
    assert_eq!((facts(28, 2).map(|facts| facts.name), facts(top.2, top.3)), (Some(moved.name), None));
    let top = moved.area.0;
    change(4, ModelChange::ArrangePivot { at: top, arrangement: PivotArrangement { filters: Vec::new(), ..held.arrangement } }).unwrap();
    change(5, ModelChange::MovePivot { at: top, to: at(20, 2) }).unwrap();
    assert_eq!(facts(20, 2).map(|facts| facts.area.0), Some(at(20, 2)));
    assert_eq!(facts(top.2, top.3), None);

    // The Design tab's changes, and one style option without the others.
    use calc_skin::{PivotEdit, PivotForm, PivotOption};
    let top = at(20, 2);
    let options = facts(20, 2).unwrap().options;
    let bands = PivotEdit::Option { option: PivotOption::BandedRows, on: true };
    for (id, edit) in [(6, PivotEdit::Name("Totals".into())), (7, PivotEdit::Style(Some("PivotStyleMedium9".into()))), (8, bands),
        (9, PivotEdit::Form(PivotForm::Tabular)), (10, PivotEdit::GrandTotals { rows: true, columns: false })] {
        change(id, ModelChange::ChangePivot { at: top, change: edit }).unwrap();
    }
    let held = facts(20, 2).unwrap();
    assert_eq!((held.name.as_str(), held.style.as_deref()), ("Totals", Some("PivotStyleMedium9")));
    // The gallery: every style with a sample of a header, an item, two within it and the grand total.
    let gallery = ask(&connection, query::PivotStylesAt { at: top });
    assert_eq!((gallery.styles.len(), gallery.chosen.as_deref()), (84, Some("PivotStyleMedium9")));
    let medium = gallery.styles.iter().find(|style| Some(&style.name) == gallery.chosen.as_ref()).unwrap();
    assert_eq!((medium.label.as_str(), medium.heading.as_str()), ("Pivot Style Medium 9", "Medium"));
    assert_eq!(medium.samples.iter().map(|row| (row.fill.is_some(), row.bold)).collect::<Vec<_>>(),
        [(true, true), (true, true), (false, false), (false, false), (false, true)]);
    assert_eq!(held.options.len(), options.len() + 1);
    assert!(held.options.contains(&PivotOption::BandedRows) && options.iter().all(|option| held.options.contains(option)));

    // Field Settings: a name of its own, and what is refused leaves the field as it was.
    use calc_skin::{PivotFieldSettings, PivotFieldSubtotals};
    let field = |settings| ModelChange::ChangePivot { at: top, change: PivotEdit::Field { field: 1, settings } };
    let own = held.fields[1].settings.clone();
    assert_eq!((own.caption.as_str(), &own.subtotals, own.form), ("Product", &PivotFieldSubtotals::Automatic, PivotForm::Tabular));
    let goods = PivotFieldSettings { caption: "Goods".into(), subtotals: PivotFieldSubtotals::None, blank_rows: true, ..own.clone() };
    change(11, field(goods.clone())).unwrap();
    let named = facts(20, 2).unwrap().fields[1].clone();
    assert_eq!((named.name.as_str(), named.source_name(), &named.settings), ("Goods", "Product", &goods));
    assert!(change(12, field(PivotFieldSettings { caption: "amount".into(), ..own.clone() })).is_err());
    assert_eq!(facts(20, 2).unwrap().fields[1], named);
    change(13, field(own)).unwrap();
    assert_eq!(facts(20, 2).unwrap().fields, held.fields);

    // From a value: what it shows, a sort from it, and Value Field Settings.
    use calc_skin::{PivotBase, PivotCalculation, PivotCellSort, PivotShown};
    let cell = |row, column| ask(&connection, query::PivotCellAt { at: at(row, column) });
    let value = |row| at(row, held.area.1.3);
    let first = (20..30).find(|&row| cell(row, held.area.1.3).is_some_and(|cell| cell.value.is_some() && !cell.heading)).unwrap();
    change(31, ModelChange::SortPivotFrom { at: value(first), descending: true, across: false }).unwrap();
    let sorted = cell(first, held.area.1.3).unwrap();
    assert_eq!(sorted.sort, Some(PivotCellSort { field: 1, content: calc_skin::FilterContent::Number, sorted: Some(true) }));
    assert_eq!([first, first + 1].map(|row| text(row, held.area.0.3).unwrap()), ["Milk", "Tea"]);
    assert_eq!((sorted.label, cell(first, held.area.0.3).map(|cell| (cell.value, cell.label))), (None, Some((None, Some(1)))));
    let settings = || ask(&connection, query::PivotValueAt { at: value(first), value: sorted.value.unwrap() }).unwrap();
    assert_eq!((settings().shown, settings().bases.len()), (PivotShown::default(), 1));
    let shown = PivotShown { calculation: PivotCalculation::Difference, field: Some(1), item: Some(PivotBase::Previous) };
    let edit = PivotEdit::Value { value: sorted.value.unwrap(), summary: Some(PivotSummary::Max), caption: Some("Step".into()), shown: Some(shown), number_format: Some("0.0".into()) };
    change(32, ModelChange::ChangePivot { at: top, change: edit }).unwrap();
    assert_eq!((settings().shown, settings().number_format.as_str()), (shown, "0.0"));
    let step = facts(20, 2).unwrap().arrangement.values[sorted.value.unwrap() as usize].clone();
    assert_eq!((step.summary, step.caption.as_str()), (PivotSummary::Max, "Step"));
    // The value's name in the header says the same of its field, and is no total.
    let heading = (held.area.0.2..first).find_map(|row| cell(row, held.area.1.3).filter(|cell| cell.heading)).unwrap();
    // The name of one of several values puts these in order: here they stand from Z to A.
    let values = Some(PivotCellSort { field: 2, content: calc_skin::FilterContent::Number, sorted: Some(true) });
    assert_eq!((heading.value, heading.shown, heading.sort), (sorted.value, Some(PivotCalculation::Difference), values));
    assert_eq!(cell(first, held.area.1.3).map(|cell| (cell.heading, cell.shown)), Some((false, Some(PivotCalculation::Difference))));
    // Change Data Source: without the last record.
    change(33, ModelChange::ChangePivot { at: top, change: PivotEdit::Source(Area(at(1, 1), at(3, 3))) }).unwrap();
    assert_eq!(facts(20, 2).unwrap().source.as_deref(), Some("Sheet1!A1:C3"));
    assert_eq!(cell(1, 1), None);
    // With a field in the columns no filter arrow stands in the first cell, which names the table all the same.
    let values = facts(20, 2).unwrap().arrangement.values;
    change(34, ModelChange::ArrangePivot { at: top, arrangement: PivotArrangement { rows: vec![Field(1)], columns: vec![Field(0)], filters: Vec::new(), values: vec![values[0].clone()] } }).unwrap();
    let crossed = facts(20, 2).unwrap();
    change(35, ModelChange::ChangePivot { at: crossed.area.0, change: PivotEdit::Option { option: PivotOption::BandedRows, on: false } }).unwrap();
    assert!(!facts(20, 2).unwrap().options.contains(&PivotOption::BandedRows));

    // An empty PivotTable on a sheet of its own, which is the one shown.
    change(36, ModelChange::InsertPivot { source: Area(at(1, 1), at(4, 3)), to: None }).unwrap();
    let summary = ask(&connection, query::Summary);
    assert_eq!(summary.sheets.len(), 2);
    let first = Key(summary.sheets[0].sheet.0, summary.sheets[0].sheet.1, 3, 1);
    let held = ask(&connection, query::PivotAt { at: first }).unwrap();
    assert_eq!((held.fields.len(), held.arrangement), (3, PivotArrangement::default()));
    // What the grid needs for the empty frame: the area, the name, and that no field stands in the table yet.
    let shown = |sheet: &SheetSummary| {
        let geometry = ask(&connection, query::Geometry { sheet: sheet.sheet });
        (geometry.pivot_tables, geometry.pivot_names)
    };
    let name = |name: &str, empty| calc_skin::PivotName { name: name.into(), empty };
    assert_eq!(shown(&summary.sheets[0]), (vec![held.area], vec![name(&held.name, true)]));
    assert_eq!(shown(&summary.sheets[1]).1, [name("Totals", false)]);
    let arrangement = PivotArrangement { rows: vec![Field(0)], ..Default::default() };
    change(37, ModelChange::ArrangePivot { at: first, arrangement }).unwrap();
    assert_eq!(shown(&summary.sheets[0]).1, [name(&held.name, false)]);

    // Move PivotTable to a new worksheet, before its own, and a source by its name.
    let own = |sheet: calc_skin::grid::Sheet| Key(sheet.0, sheet.1, 3, 1);
    change(38, ModelChange::MovePivotToNewSheet { at: first }).unwrap();
    let moved = ask(&connection, query::Summary);
    assert_eq!((moved.sheets.len(), moved.sheets[1].sheet), (3, summary.sheets[0].sheet));
    let at_new = own(moved.sheets[0].sheet);
    assert_eq!(ask(&connection, query::PivotAt { at: at_new }).map(|facts| facts.name), Some(held.name));
    assert_eq!(ask(&connection, query::PivotAt { at: first }), None);
    let by_name = |text: &str| ModelChange::ChangePivot { at: at_new, change: PivotEdit::SourceText(text.into()) };
    assert!(change(39, by_name("Nowhere")).is_err());
    change(40, ModelChange::CreateTable { selected: Area(at(1, 1), at(4, 3)), headers: true, style: None, name: None }).unwrap();
    let table = String::from("Table1");
    change(41, by_name(&table.to_uppercase())).unwrap();
    assert_eq!(ask(&connection, query::PivotAt { at: at_new }).unwrap().source, Some(table.clone()));
    change(42, ModelChange::InsertPivotFrom { source: table.clone(), at: at_new, to: None }).unwrap();
    let last = ask(&connection, query::Summary);
    assert_eq!(ask(&connection, query::PivotAt { at: own(last.sheets[0].sheet) }).unwrap().source, Some(table));
    change(43, ModelChange::DeletePivot { at: at_new }).unwrap();
    assert_eq!(ask(&connection, query::PivotAt { at: at_new }), None);
    assert!(change(44, ModelChange::DeletePivot { at: at_new }).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn close_summary_counts_distinct_inputs_and_added_native_scenarios() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let principal = Key(sheet.0, sheet.1, 2, 2);
    let rate = Key(sheet.0, sheet.1, 3, 2);
    assert_eq!(ask(&operator, query::CloseSummaryOf), CloseSummary::default());
    operator.commit(batch(1, vec![enter(principal, "90000"), enter(rate, "0.1")])).unwrap();
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(Batch {
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        ..batch(2, vec![Change::Model(ModelChange::SaveScenarioCells {
            scenario: ScenarioRef { sheet, name: "Audit assumptions".into() },
            areas: vec![Area(principal, rate)],
        })])
    }).unwrap();
    assert_eq!(ask(&operator, query::CloseSummaryOf), CloseSummary {
        has_changes: true,
        changed_inputs: 2,
        added_scenarios: 1,
        layout_edited: false,
    });

    operator.commit(batch(3, vec![enter(rate, "0.12")])).unwrap();
    assert_eq!(ask(&operator, query::CloseSummaryOf).changed_inputs, 2);
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, query::CloseSummaryOf), CloseSummary {
        has_changes: true,
        changed_inputs: 2,
        added_scenarios: 0,
        layout_edited: false,
    });
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, query::CloseSummaryOf), CloseSummary::default());

    operator.commit(batch(4, vec![enter(principal, "=40+2")])).unwrap();
    assert_eq!(ask(&operator, query::CloseSummaryOf), CloseSummary {
        has_changes: true,
        ..CloseSummary::default()
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn worksheet_objects_include_the_host_chart_and_its_data() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-host/tests/fixtures/dc_6yw/charts.xlsx"));
    let connection = port(&host);
    let objects = read_objects(&connection, sheet);
    assert_eq!(objects.unread_charts, 0);
    let column = objects.charts.iter().find(|chart| chart.image.label == "Column").unwrap();
    assert_eq!(column.image, ask(&connection, query::ChartImageOf { object: column.source.clone(), comparison: None }));
    let plot = &column.data.plots[0];
    assert_eq!(plot.kind, ChartPlotKind::Column);
    assert_eq!(plot.series[0].name, "North");
    assert_eq!(plot.series[0].categories[0], Some(RawValue::Text("Jan".encode_utf16().collect())));
    assert_eq!(plot.series[0].values,
        [12., 18., 9., 22., 15., 27.].map(|value: f64| Some(value.to_bits())));
    assert!(!plot.series[0].uses_saved_values);
    assert!(matches!(column.frame, ObjectFrame::Cells { from, to }
        if from.cell == Key(sheet.0, sheet.1, 1, 7) && to.cell == Key(sheet.0, sheet.1, 15, 13)));
    assert!(matches!(connection.ask(query::Objects { sheet }.request(), Budget { nodes: 0, ..BUDGET }),
        Err(Refusal::OverBudget { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn worksheet_shapes_carry_their_appearance_and_print() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/shapes-paint.xlsx"));
    let connection = port(&host);
    let objects = read_objects(&connection, sheet);
    let drawn = |name: &str| {
        let object = objects.drawings.iter().find(|drawing| drawing.name == name).unwrap();
        object.appearance.as_deref().unwrap_or_else(|| panic!("{name} has no appearance"))
    };
    let rectangle = drawn("Rectangle 1");
    assert_eq!((rectangle.geometry.as_str(), rectangle.fill.as_deref()), ("rect", Some("#FFC000")));
    assert_eq!(drawn("Rounded 2").fill, None);
    assert_eq!(drawn("Straight Connector 5").kind, "connector");
    assert!(drawn("Line 4").line.is_some());
    assert_eq!(drawn("TextBox 7").fill, None);
    assert!(drawn("TextBox 7").text.is_some());
    // The size of an appearance counts toward the answer.
    assert!(matches!(connection.ask(query::Objects { sheet }.request(), Budget { bytes: 64, ..BUDGET }),
        Err(Refusal::OverBudget { .. })));
    let preview = ask(&connection, query::PrintPreviewOf { sheet });
    assert_eq!(preview.pictures.len(), objects.drawings.len());
}

/// dc-zjsg.11: an equation is drawn in its place in the text. One that DNA Calc cannot draw, and all of them on paper,
/// are the line of text that Excel wrote for them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__equations_are_drawn_among_the_words_and_print() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/equations.xlsx"));
    let connection = port(&host);
    let objects = read_objects(&connection, sheet);
    let text = |name: &str| objects.drawings.iter().find(|drawing| drawing.name == name).unwrap().appearance.as_ref().unwrap().text.clone().unwrap();
    let runs = |name: &str, paragraph: usize| -> Vec<(String, bool)> {
        text(name).paragraphs[paragraph].runs.iter().map(|run| (run.text.clone(), run.math.is_some())).collect()
    };
    let run = |text: &str, math| (text.to_owned(), math);
    assert_eq!((text("TextBox 1").paragraphs[0].align.as_str(), runs("TextBox 1", 0)), ("l", vec![run("(𝑎+𝑏)/2", true)]));
    assert!(text("TextBox 1").paragraphs[0].runs[0].math.as_deref().unwrap().starts_with("<math class=\"dna-math-line\"><mrow><mfrac>"));
    assert_eq!(runs("TextBox 2", 0), [run("Above", false)]);
    assert_eq!(runs("TextBox 2", 1), [
        run("The mean ", false), run("(𝑎+𝑏)/2", true), run(" and the square ", false), run("𝑥^2", true), run(".", false),
    ]);
    let square = &text("TextBox 2").paragraphs[1].runs[3];
    assert_eq!((square.colour.as_str(), square.size), ("#C00000", 14.0 * 96.0 / 72.0));
    assert_eq!(runs("TextBox 3", 0), [run("𝐱=▭𝑦", false)]);
    let group = objects.drawings.iter().find(|drawing| drawing.name == "Group 4").unwrap().appearance.as_ref().unwrap();
    // Alone in its box it has the line to itself, in the middle, also when the file doesn't say so.
    let alone = &group.children[1].shape.text.as_ref().unwrap().paragraphs[0];
    assert_eq!(alone.align, "ctr");
    assert!(alone.runs[0].math.as_deref().unwrap().starts_with("<math class=\"dna-math-line\">"));
    let preview = ask(&connection, query::PrintPreviewOf { sheet });
    assert_eq!(preview.pictures.len(), objects.drawings.len());
}

/// dc-zjsg.11: an equation of Office's old Equation Editor shows its metafile, on the sheet and on paper. A sheet with one
/// whose picture isn't drawn still says so instead of printing without it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_11__old_equations_show_and_print_their_metafiles() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/old-equations.xlsx"));
    let connection = port(&host);
    let shown = |sheet| -> Vec<(String, bool)> {
        let objects = read_objects(&connection, sheet);
        objects.drawings.iter().map(|drawing| {
            let url = drawing.picture.as_ref().unwrap().data_url.as_deref();
            assert!(url.is_none_or(|url| url.starts_with("data:image/svg+xml;base64,")));
            (drawing.name.clone(), url.is_some())
        }).collect()
    };
    assert_eq!(shown(sheet), [("Object 1".to_owned(), true), ("Object 2".to_owned(), true)]);
    assert_eq!(ask(&connection, query::PrintPreviewOf { sheet }).pictures.len(), 2);
    let other = ask(&connection, query::Summary).sheets[1].sheet;
    assert_eq!(shown(other), [("Object 1025".to_owned(), false)]);
    assert!(matches!(connection.ask(query::PrintPreviewOf { sheet: other }.request(), BUDGET), Err(Refusal::NotModelled { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn charts_and_shapes_share_the_order_the_file_stacks_them_in() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/layers.xlsx"));
    let objects = read_objects(&port(&host), sheet);
    let shapes: Vec<_> = objects.drawings.iter().map(|shape| (shape.name.as_str(), shape.layer)).collect();
    assert_eq!(shapes, [("Panel", 0), ("Badge", 3)]);
    assert_eq!(objects.charts.iter().map(|chart| chart.layer).collect::<Vec<_>>(), [1, 2]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn worksheet_objects_keep_pictures_sparklines_and_linked_controls() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/pictures-paint.xlsx"));
    let connection = port(&host);
    let pictures = read_objects(&connection, sheet);
    let cropped = pictures.drawings.iter().find(|drawing| drawing.name == "Pic PNG crop").unwrap();
    assert_eq!(cropped.kind, DrawingKind::Picture);
    assert!(cropped.frame.is_some());
    let picture = cropped.picture.as_ref().unwrap();
    assert_eq!(picture.crop, [25_000, 10_000, 25_000, 40_000]);
    assert!(picture.data_url.as_ref().unwrap().starts_with("data:image/png;base64,iVBORw0KGgo"));
    assert!(matches!(connection.ask(query::Objects { sheet }.request(), Budget { bytes: 64, ..BUDGET }),
        Err(Refusal::OverBudget { .. })));

    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/sparklines.xlsx"));
    let objects = read_objects(&port(&host), sheet);
    assert_eq!(objects.sparklines.len(), 7);
    let line = objects.sparklines.iter().find(|line| line.at == Key(sheet.0, sheet.1, 2, 6)).unwrap();
    assert_eq!(line.kind, "line");
    assert!(line.marker_points);
    assert_eq!(line.values, [3., 5., 2., 8., 6.].map(|value: f64| Some(value.to_bits())));

    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/form-controls.xlsx"));
    let objects = read_objects(&port(&host), sheet);
    let check = objects.controls.iter().find(|control| control.id == 1026).unwrap();
    assert_eq!(check.kind, "CheckBox");
    assert_eq!(check.caption.as_deref(), Some("Include tax"));
    assert_eq!(check.linked_cell, Some(Key(sheet.0, sheet.1, 2, 2)));
    assert_eq!(check.linked_value, Some(RawValue::Logical(true)));
    // The file's hidden shape of a control says the same once more and is no object of its own.
    assert!(objects.drawings.iter().all(|shape| objects.controls.iter().all(|control| control.name != shape.name)));
    let list = objects.controls.iter().find(|control| control.id == 1029).unwrap();
    assert_eq!(list.items.len(), 4);
    assert_eq!(list.selected, Some(2));
    assert_eq!(objects.controls.len(), 12);
    assert!(objects.controls.iter().all(|control| control.frame.is_some()));
    let checked = objects.controls.iter().filter(|c| c.checked == "Checked")
        .map(|c| c.name.as_str()).collect::<Vec<_>>();
    assert_eq!(checked, ["Check Box 2", "Option Button 4", "Option Button 12"]);
    let scroll = objects.controls.iter().find(|c| c.kind == "Scroll").unwrap();
    assert!(scroll.horizontal);
    assert_eq!(scroll.value, 30);
    assert!(objects.controls.iter().any(|control| control.id == 1025 && control.has_macro));
}

fn object_fixture(bytes: &[u8]) -> (SkinHost, Sheet) {
    fixture_with(bytes, HostOptions::default())
}

fn fixture_with(bytes: &[u8], options: HostOptions) -> (SkinHost, Sheet) {
    let book = HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec())),
        &OpenPolicy::default(),
        options,
    ).unwrap();
    let sheet = Sheet::of(book.host().sheets()[0].id());
    let host = SkinHost::new(book);
    while host.advance() {}
    (host, sheet)
}

fn read_objects(port: &impl WorkbookPort, sheet: Sheet) -> WorksheetObjects {
    let budget = Budget { bytes: 8 * 1024 * 1024, millis: 2_000, ..BUDGET };
    let reply = port.ask(query::Objects { sheet }.request(), budget).unwrap();
    query::Objects::decode(reply).unwrap().body
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn validation_settings_round_trip_and_require_an_exact_scope_and_revision() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let (first, last) = (Key(sheet.0, sheet.1, 2, 2), Key(sheet.0, sheet.1, 3, 2));
    let request = query::ValidationFor { selected: Area(first, last) };
    let author = |id, stamp: Stamp, settings| {
        let mut edit = batch(id, vec![Change::Model(ModelChange::SetValidation {
            selected: request.selected,
            settings,
        })]);
        edit.workbook = Some(stamp.workbook);
        edit.base = Some(stamp.model);
        edit
    };
    let settings = ValidationSettings::List { source: r#"Red,Blue & "Green""#.into() };
    let original = operator.ask(request.request(), BUDGET).unwrap().stamp;
    let edit = author(1, original, settings.clone());
    let preview = operator.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.refusal.is_none(), "{preview:?}");
    operator.commit(edit).unwrap();
    assert_eq!(ask(&operator, request.clone()), settings);
    assert!(matches!(operator.ask(
        query::ValidationFor { selected: Area(first, first) }.request(), BUDGET,
    ), Err(Refusal::NotModelled { .. })));
    let stale = author(2, original, ValidationSettings::AnyValue);
    assert!(matches!(operator.commit(stale), Err(Refusal::Conflict { .. })));
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });

    let (reopened, reopened_sheet) = object_fixture(&bytes);
    assert_eq!(reopened_sheet, sheet);
    let operator = port(&reopened);
    assert_eq!(ask(&operator, request.clone()), settings);
    assert!(matches!(operator.commit(batch(1, vec![enter(last, "Purple")])),
        Err(Refusal::Validation { .. })));
    let current = operator.ask(request.request(), BUDGET).unwrap().stamp;
    operator.commit(author(2, current, ValidationSettings::AnyValue)).unwrap();
    assert_eq!(ask(&operator, request.clone()), ValidationSettings::AnyValue);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, request), settings);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn input_editors_follow_linked_controls_and_excel_validation() {
    use query::{InputChoice, InputEditor};

    let (host, sheet) =
        object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/form-controls.xlsx"));
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let editor = |at| ask(&operator, query::Rules { at }).input_editor;
    assert_eq!(editor(at(2, 2)), InputEditor::Checkbox);
    assert_eq!(editor(at(3, 2)), InputEditor::Field);
    assert_eq!(
        editor(at(5, 2)),
        InputEditor::Slider { min: 0, max: 100, step: 1 }
    );
    assert_eq!(
        editor(at(6, 2)),
        InputEditor::Stepper { min: 1, max: 10, step: 1 }
    );
    assert_eq!(
        editor(at(7, 2)),
        InputEditor::Choices(["North", "South", "East", "West"].iter().enumerate()
            .map(|(index, label)| InputChoice {
                label: (*label).into(),
                entry: (index + 1).to_string(),
            })
            .collect())
    );
    host.with_session(SelectionCause::History, |session| {
        let receipt = session.dispatch(calc_host::SkinIntent::Edit {
            edits: vec![calc_host::CellEdit::Validations {
                sheet: sheet.id(),
                rules: vec![calc_doc_model::Validation {
                    areas: vec![(9, 2, 9, 2)],
                    kind: "list".into(),
                    in_cell_dropdown: true,
                    show_error: true,
                    error_style: "stop".into(),
                    formula1: Some(r#""North,001,=East""#.into()),
                    authored_copy: false,
                    source: None,
                    operator: "between".into(),
                    allow_blank: false,
                    show_input: false,
                    error_title: None,
                    error: None,
                    prompt_title: None,
                    prompt: None,
                    ime_mode: None,
                    formula2: None,
                }],
            }],
        });
        assert!(receipt.accepted(), "{receipt:?}");
    });
    assert_eq!(
        editor(at(9, 2)),
        InputEditor::Choices(["North", "001", "=East"].iter().map(|label| InputChoice {
            label: (*label).into(),
            entry: (*label).into(),
        }).collect())
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_9d7pp__the_files_document_properties_are_told_as_it_states_them() {
    let (host, _) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/properties/properties.xlsx"));
    let some = |text: &str| Some(text.to_owned());
    let custom = |name: &str, kind, value: &str| CustomWorkbookProperty { name: name.into(), kind, value: value.into() };
    let stated = WorkbookProperties {
        title: some("Budget & plan"),
        subject: None,
        author: some("Ada Example"),
        manager: some("Cy Example"),
        company: some("Example Ltd"),
        category: some("Planning"),
        tags: some("budget; 2026"),
        comments: some("First line\nSecond line"),
        status: some("Draft"),
        last_modified_by: some("Ben Example"),
        created: some("2026-01-02T08:30:00Z"),
        modified: some("2026-12-01T16:05:00Z"),
        last_printed: None,
        program: some("Microsoft Excel"),
        custom: vec![
            custom("Client", WorkbookPropertyKind::Text, "North"),
            custom("Checked", WorkbookPropertyKind::YesNo, "true"),
            custom("Pages", WorkbookPropertyKind::Number, "12"),
            custom("Due", WorkbookPropertyKind::Date, "2026-12-24T10:00:00Z"),
        ],
    };
    assert_eq!(ask(&port(&host), query::PropertiesOf {}), stated);
    // A saved copy still has them.
    let mut bytes = Vec::new();
    host.save_as("Copy.xlsx", calc_host::SpreadsheetFormat::Xlsx, |saved| {
        bytes = saved.to_vec();
        Ok(())
    }).unwrap();
    assert_eq!(ask(&port(&object_fixture(&bytes).0), query::PropertiesOf {}), stated);
    // A new workbook states nothing of the kind.
    assert_eq!(ask(&port(&workbook().0), query::PropertiesOf {}), WorkbookProperties::default());
}

/// Excel 16.0.20625 (dc-w8t2e): a choice from a list written in the rule is entered as if typed, and one from a
/// list of cells brings the cell's value with its type.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_w8t2e__a_validation_choice_is_typed_or_copied_as_in_excel() {
    let (host, sheet) = localized_workbook();
    host.set_wall_clock(|| Some(46_378.75));
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(at(1, 8), "2"), enter(at(2, 8), "'4"), enter(at(3, 8), "'001"), enter(at(4, 8), "50%"),
    ])).unwrap();
    let rule = |areas: Vec<(u32, u32, u32, u32)>, source: &str| calc_doc_model::Validation {
        areas, kind: "list".into(), in_cell_dropdown: true, show_error: true, error_style: "stop".into(),
        formula1: Some(source.into()), authored_copy: false, source: None, operator: "between".into(),
        allow_blank: false, show_input: false, error_title: None, error: None, prompt_title: None, prompt: None, ime_mode: None,
        formula2: None,
    };
    host.with_session(SelectionCause::History, |session| {
        let receipt = session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Validations {
            sheet: sheet.id(),
            rules: vec![
                rule(vec![(1, 1, 9, 1)], r#""2,4,6,001,1/2,TRUE,=East,50%""#),
                rule(vec![(1, 2, 9, 2)], "$H$1:$H$4"),
            ],
        }] });
        assert!(receipt.accepted(), "{receipt:?}");
    });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let list = |key| ask(&operator, query::ColumnEntries { at: key, use_validation: true });
    let text = |text: &str| RawValue::Text(text.encode_utf16().collect());
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };
    let shown = |key| ask(&operator, query::Rows {
        source: target(key), filter: Vec::new(), sort: Vec::new(), window: RowWindow { offset: 0, limit: 1 },
    }).rows[0].cells[0].shown.value.clone();

    let typed = list(at(1, 1));
    assert!(typed.validation && typed.typed);
    // The rule lets every one of its own items through, in the form typing gives it.
    for (row, choice) in typed.entries.iter().enumerate() {
        let RawValue::Text(units) = choice else { panic!("a typed list has text items") };
        let key = at(row as u32 + 1, 1);
        let entered = String::from_utf16(units).unwrap();
        operator.commit(revised(row as u64 + 10, stamp(), ModelChange::Enter { at: key, text: entered, over: false })).unwrap();
    }
    while host.advance() {}
    // 1/2 is 2 January of the clock's year.
    for (row, value) in [(2, number(4.0)), (4, number(1.0)), (5, number(46_024.0)), (6, RawValue::Logical(true)),
        (7, RawValue::Error("#NAME?".into())), (8, number(0.5))] {
        assert_eq!(shown(at(row, 1)), value, "row {row}");
    }
    host.with_session(SelectionCause::History, |session| {
        for (row, format) in [(2, "General"), (5, "d-mmm"), (8, "0%")] {
            let cell = calc_host::value::CellKey::new(sheet.id(), row, 1).unwrap();
            assert_eq!(session.host().number_format(cell).map(|code| code.replace("dd", "d")), Some(format.into()));
        }
    });
    let outside = |id, words: &str| operator.commit(revised(id, stamp(), ModelChange::Enter { at: at(9, 1), text: words.into(), over: false }));
    assert!(matches!(outside(30, "5"), Err(Refusal::Validation { .. })));
    assert!(matches!(outside(31, "FALSE"), Err(Refusal::Validation { .. })));

    let copied = list(at(1, 2));
    assert!(copied.validation && !copied.typed);
    assert_eq!(copied.entries, [number(2.0), text("4"), text("001"), number(0.5)]);
    for (row, value) in copied.entries.into_iter().enumerate() {
        let key = at(row as u32 + 1, 2);
        operator.commit(revised(row as u64 + 40, stamp(), ModelChange::EnterLiteral {
            at: key, areas: vec![Area(key, key)], value: value.clone(),
        })).unwrap();
        assert_eq!(shown(key), value);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn map_overview_counts_local_cross_sheet_and_unattributed_references() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    connection.commit(batch(1, vec![
        enter(at(1, 1), "2"),
        enter(at(2, 1), "=A1+1"),
        enter(at(2, 2), "=A2*2"),
    ])).unwrap();
    while host.advance() {}
    let answer = connection.ask(query::DependencyAtlasOf.request(), BUDGET).unwrap();
    let atlas = query::DependencyAtlasOf::decode(answer).unwrap();
    let Evidence::Derived { body, .. } = atlas.body else { panic!("expected derived dependencies") };
    assert_eq!(body.local_references, 2);
    assert_eq!(body.total_references, 2);
    assert!(body.links.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn replace_reference_rewrites_only_the_chosen_utf16_operand_and_undoes() {
    use calc_skin::query::{Formula, ReferenceOperandsOf};

    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let caller = at(3, 3);
    let before = r#"=IF("🌍"="🌍",$A1+$A1,$B$2)"#;
    let after = r#"=IF("🌍"="🌍",$A1+$B$1,$B$2)"#;
    connection.commit(batch(1, vec![
        enter(at(1, 1), "2"), enter(at(1, 2), "5"), enter(at(2, 2), "10"),
        enter(caller, before),
    ])).unwrap();
    while host.advance() {}
    let operands = ReferenceOperandsOf::decode(
        connection.ask(ReferenceOperandsOf { at: caller }.request(), BUDGET).unwrap(),
    ).unwrap();
    assert_eq!(operands.body.formula, before);
    assert_eq!(operands.body.operands.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(),
        ["$A1", "$A1", "$B$2"]);
    let occurrence = operands.body.operands[1].span;
    let set = |id, occurrence, with: &str| Batch {
        base: Some(operands.stamp.model),
        ..batch(id, vec![Change::Model(ModelChange::ReplaceReference {
            at: caller, expected_old: before.into(), occurrence, with: with.into(),
        })])
    };
    let edit = set(2, occurrence, "$B$1");
    let preview = connection.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.writes.len(), 1);
    assert_eq!(preview.writes[0].at, caller);
    assert!(connection.preview(&set(3, occurrence, "0"), PreviewDepth::WritesOnly).unwrap().refusal.is_some());
    assert!(connection.preview(&set(4, OperandSpan {start: 0, end: 1}, "$B$1"), PreviewDepth::WritesOnly).unwrap().refusal.is_some());
    let formula = || Formula::decode(connection.ask(Formula { at: caller }.request(), BUDGET).unwrap())
        .unwrap().body.authored.unwrap();
    assert_eq!(formula(), before);
    connection.commit(edit).unwrap();
    assert_eq!(formula(), after);
    assert!(matches!(
        connection.preview(&set(5, occurrence, "$B$2"), PreviewDepth::WritesOnly).unwrap().refusal,
        Some(Refusal::Conflict { .. }),
    ));
    connection.run(Operation::Undo).unwrap();
    assert_eq!(formula(), before);
}

fn format_cells(id: u64, stamp: Stamp, areas: Vec<Area>, format: CellFormatting) -> Batch {
    let mut edit = batch(id, vec![Change::Model(ModelChange::FormatCells { areas, format: Box::new(format) })]);
    edit.workbook = Some(stamp.workbook);
    edit.base = Some(stamp.model);
    edit
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn format_cells_shrink_and_number_format_use_the_new_alignment_in_one_edit() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let area = Area(at, at);
    let geometry = || ask(&operator, query::Geometry { sheet }).columns;
    let format = |id, shrink, code: &str| {
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(format_cells(id, stamp, vec![area], CellFormatting {
            number_format: Some(code.into()), shrink: Some(shrink), ..Default::default()
        })).unwrap();
        while host.advance() {}
    };
    operator.commit(batch(1, vec![enter(at, "=1234.5")])).unwrap();
    while host.advance() {}
    let shrink = || ask(&operator, query::Cells { interest: Interest::Area(area) }).cells[0].alignment.shrink;
    let original = geometry();
    assert!(!shrink());
    format(2, true, "$#,##0.0000000000");
    assert_eq!(geometry(), original, "shrink the ink and keep the standard width");
    assert!(shrink());
    format(3, false, "$#,##0.00000000000");
    assert!(!shrink());
    assert_ne!(geometry(), original, "switching off shrink allows the new format to grow");
    operator.run(Operation::Undo).unwrap();
    assert!(shrink());
    assert_eq!(geometry(), original);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn format_cells_sizes_calculated_numbers_together_with_the_format() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let key = |col| Key(sheet.0, sheet.1, 1, col);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let widths = || ask(&operator, query::Geometry { sheet }).columns;
    let format = |id, col, code: &str| {
        operator.commit(format_cells(id, stamp(), vec![Area(key(col), key(col))], CellFormatting {
            number_format: Some(code.into()),
            ..Default::default()
        })).unwrap();
        while host.advance() {}
    };
    operator.commit(batch(1, vec![
        enter(key(1), "=1234.5"), enter(key(2), "=45322+J1"), enter(key(3), "=\"123456789012\""),
    ])).unwrap();
    while host.advance() {}
    let original = widths();
    format(2, 1, "$#,##0.00");
    assert_eq!(widths(), original, "currency fits the standard column");
    assert_eq!(worksheet_metrics(&ask(&operator, query::Geometry { sheet })).width(1), 64.);
    format(3, 2, "yyyy-mm-dd");
    let dated = widths();
    assert!(dated.iter().any(|&(first, last, size, hidden)| {
        first == 2 && last == 2 && !hidden && size.is_some_and(|width| width >= 10.)
    }), "{dated:?}");
    operator.run(Operation::Undo).unwrap();
    assert_eq!(widths(), original);
    operator.run(Operation::Redo).unwrap();
    assert_eq!(widths(), dated);
    while host.advance() {}
    format(4, 3, "0.0000000000");
    assert_eq!(widths(), dated, "text results do not resize a column");
    operator.commit(revised(5, stamp(), ModelChange::SetAxisSize {
        sheet, rows: false, bands: vec![(1, 1)], size: 3.,
    })).unwrap();
    while host.advance() {}
    let narrow = widths();
    format(6, 1, "$#,##0.0000000000");
    assert_eq!(widths(), narrow, "preserve an explicit column width");

    operator.commit(batch(7, vec![enter(key(4), "45351.5625")])).unwrap();
    let geometry = ask(&operator, query::Geometry { sheet });
    assert!(worksheet_metrics(&geometry).width(4) >= 72., "reserve the final fractional pixel");
    let before_manual = widths();
    host.with_session(SelectionCause::Open, |session| {
        assert!(session.dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual)).accepted());
    });
    operator.commit(batch(8, vec![enter(key(10), "1")])).unwrap();
    format(9, 2, "0.000000000000000");
    assert_eq!(widths(), before_manual, "a stale formula result must not drive resizing");
    // Excel calculates a formula as it is entered, under manual calculation too, so its result is not stale.
    operator.commit(batch(10, vec![enter(key(2), "=1")])).unwrap();
    format(11, 2, "0.0000000000000000");
    assert_ne!(widths(), before_manual, "a formula just entered has its result");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__default_width_reaches_every_column_without_its_own_and_is_saved() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    fn width(operator: &impl WorkbookPort, sheet: Sheet, column: u32) -> f64 {
        worksheet_metrics(&ask(operator, query::Geometry { sheet })).width(column)
    }
    operator.commit(revised(1, stamp(), ModelChange::SetAxisSize { sheet, rows: false, bands: vec![(2, 2)], size: 12.0 })).unwrap();
    let own = width(&operator, sheet, 2);
    assert_eq!(width(&operator, sheet, 1), 64.0);
    operator.commit(revised(2, stamp(), ModelChange::DefaultColumnWidth { sheet, width: 20.0 })).unwrap();
    // 20 characters of 7 pixels and 5 of padding.
    assert_eq!([width(&operator, sheet, 1), width(&operator, sheet, 2), width(&operator, sheet, 900)], [145.0, own, 145.0]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(width(&operator, sheet, 1), 64.0);
    operator.run(Operation::Redo).unwrap();
    for (id, refused) in [(3, 0.0), (4, 256.0)] {
        assert!(operator.commit(revised(id, stamp(), ModelChange::DefaultColumnWidth { sheet, width: refused })).is_err());
    }
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (reopened, _) = object_fixture(&bytes);
    let reopened = port(&reopened);
    assert_eq!([width(&reopened, sheet, 1), width(&reopened, sheet, 2), width(&reopened, sheet, 900)], [145.0, own, 145.0]);
}

// A stored format code keeps "." and "," whatever the region: only what it writes is regional. A cell under
// en-ZA shows an ordinary space between thousands, U+0020, as TEXT and typed entries have it (Excel 16.0.20625,
// docs/research/locale-regions-2026-12-23, regions.tsv: the entry "1 234.5" shows "1 234.50").
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn stored_number_formats_read_the_same_under_every_region() {
    for (culture, shown) in [
        ("en-US", ["45234.57", "45,234.57", "4523456.70%"]),
        ("en-ZA", ["45234,57", "45 234,57", "4523456,70%"]),
        ("de-DE", ["45234,57", "45.234,57", "4523456,70%"]),
    ] {
        let locale = calc_host::FormatProfile::for_culture(culture);
        let (host, sheet) = workbook_with_options(HostOptions { locale, ..Default::default() });
        let operator = port(&host);
        let at = |col| Key(sheet.0, sheet.1, 1, col);
        for (index, code) in ["0.00", "#,##0.00", "0.00%"].into_iter().enumerate() {
            let (id, col) = (2 * index as u64 + 1, index as u32 + 1);
            operator.commit(batch(id, vec![enter(at(col), "=45234567/1000")])).unwrap();
            while host.advance() {}
            let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            operator.commit(format_cells(id + 1, stamp, vec![Area(at(col), at(col))], CellFormatting {
                number_format: Some(code.into()),
                ..Default::default()
            })).unwrap();
            let sample = ask(&operator, query::FormatSampleFor { at: at(col), number_format: code.into() });
            assert_eq!(sample.text, shown[index], "{culture} {code}");
        }
        let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(1), at(3))) }).cells;
        assert_eq!(cells.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>(), shown, "{culture}");
    }
}

// dc-edciq, Excel 16.0.20625 at 96 dpi. Entering a number in the grid
// and applying Format Cells to an existing formula are separate operations.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_numeric_entry_and_format_cells_use_the_measured_column_widths() {
    let mut profile = calc_host::FormatProfile::for_culture("en-ZA").unwrap();
    profile = profile.with_separators(".", ",").unwrap();
    let (host, sheet) = workbook_with_options(HostOptions { locale: Some(profile), ..Default::default() });
    host.set_wall_clock(|| Some(46_006.5));
    let operator = port(&host);
    let at = |col| Key(sheet.0, sheet.1, 1, col);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let widths = || {
        let geometry = ask(&operator, query::Geometry { sheet });
        let layout = worksheet_metrics(&geometry);
        [1, 2, 3, 4, 5].map(|c| layout.width(c))
    };
    operator.commit(batch(1, vec![enter(at(1), "123456789012")])).unwrap();
    operator.commit(batch(2, vec![enter(at(2), "=NOW()")])).unwrap();
    operator.commit(batch(3, vec![
        enter(at(3), "=45322"), enter(at(4), "=1234.5"), enter(at(5), "=1234.5"),
    ])).unwrap();
    while host.advance() {}
    let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(2), at(2))) }).cells;
    assert_eq!(cells[0].text, "2025/12/15 12:00");
    operator.commit(revised(4, stamp(), ModelChange::SetAxisSize {
        sheet, rows: false, bands: vec![(5, 5)], size: 8.43,
    })).unwrap();
    for (id, col, code) in [
        (5, 3, "yyyy-mm-dd"),
        (6, 4, "$#,##0.00"),
        (7, 5, "$#,##0.0000000000"),
        (8, 4, "$#,##0.0000000000"),
    ] {
        while host.advance() {}
        operator.commit(format_cells(id, stamp(), vec![Area(at(col), at(col))], CellFormatting {
            number_format: Some(code.into()),
            ..Default::default()
        })).unwrap();
        if id == 6 {
            assert_eq!(widths()[3], 64.);
        }
    }
    assert_eq!(widths(), [84., 109., 73., 122., 122.]);
    let geometry = ask(&operator, query::Geometry { sheet });
    assert!(geometry.columns.contains(&(1, 1, Some(12.), false)));
    operator.run(Operation::Undo).unwrap();
    assert_eq!(widths(), [84., 109., 73., 64., 122.]);
    operator.run(Operation::Redo).unwrap();
    assert_eq!(widths(), [84., 109., 73., 122., 122.]);
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let book = HostSession::open(
        Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(),
        HostOptions { locale: Some(profile), ..Default::default() },
    ).unwrap();
    let geometry = book.host().loaded().sheet(book.host().sheets()[0].id()).unwrap().geometry();
    for col in 1..=5 {
        let span = geometry.column(col).unwrap();
        assert!(span.custom_width, "column {col} still uses the standard width");
        assert!(span.best_fit, "column {col} lost automatic growth");
    }
    assert!(geometry.column(6).is_none());
    let host = SkinHost::new(book);
    while host.advance() {}
    let reopened = port(&host);
    let stamp = || reopened.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let width = || worksheet_metrics(&ask(&reopened, query::Geometry { sheet })).width(1);
    let grow = |id| {
        reopened.commit(format_cells(id, stamp(), vec![Area(at(1), at(1))], CellFormatting {
            number_format: Some("0.0000000000".into()), ..Default::default()
        })).unwrap();
    };
    assert_eq!(width(), 84.);
    grow(9);
    assert!(width() > 84., "a saved automatic width can grow again");
    reopened.run(Operation::Undo).unwrap();
    assert_eq!(width(), 84.);
    reopened.commit(revised(10, stamp(), ModelChange::SetAxisSize {
        sheet, rows: false, bands: vec![(1, 1)], size: 11.29,
    })).unwrap();
    assert_eq!(width(), 84.);
    grow(11);
    assert_eq!(width(), 84., "manually setting the same width stops automatic growth");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_a5pyx__a_number_under_the_text_format_lies_left_unless_it_is_aligned() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let area = Area(Key(sheet.0, sheet.1, 2, 2), Key(sheet.0, sheet.1, 2, 2));
    operator.commit(batch(1, vec![enter(area.0, "1234.5")])).unwrap();
    let align = || ask(&operator, query::Cells { interest: Interest::Area(area) }).cells[0].alignment.horizontal;
    let set = |id, format| {
        let stamp = operator.ask(query::Cells { interest: Interest::Area(area) }.request(), BUDGET).unwrap().stamp;
        operator.commit(format_cells(id, stamp, vec![area], format)).unwrap();
    };
    assert_eq!(align(), HorizontalAlignment::General);
    set(2, CellFormatting { number_format: Some("@".into()), ..Default::default() });
    assert_eq!(align(), HorizontalAlignment::Left);
    set(3, CellFormatting { horizontal: Some(HorizontalAlignment::Right), ..Default::default() });
    assert_eq!(align(), HorizontalAlignment::Right);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn format_cells_applies_every_tab_in_one_undo_step_and_reads_back_mixed_properties() {
    // The Sample is the grid's text, which is formatted only under a locale.
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![enter(key(2, 2), "1234.5"), enter(key(3, 2), "=B2*2")])).unwrap();
    let selected = Area(key(2, 2), key(3, 3));
    let request = query::CellFormatFor { areas: vec![selected], active: key(2, 2) };
    let before = operator.ask(request.request(), BUDGET).unwrap();
    let facts = ask(&operator, request.clone());
    // Excel's defaults for an unformatted cell.
    assert_eq!(facts.common.number_format.as_deref(), Some("General"));
    assert_eq!(facts.common.horizontal, Some(HorizontalAlignment::General));
    assert_eq!(facts.common.vertical, Some(VerticalAlignment::Bottom));
    assert_eq!(facts.common.font_name.as_deref(), Some("Aptos Narrow"));
    assert_eq!(facts.common.font_size.as_deref(), Some("11"));
    assert_eq!(facts.common.underline, Some(UnderlineStyle::None));
    assert_eq!(facts.common.pattern, Some(FillPattern::None));
    assert_eq!((facts.common.locked, facts.common.hidden), (Some(true), Some(false)));
    assert_eq!(facts.common.merge, Some(false));
    assert_eq!(facts.common.borders.left, Some(EdgeStroke::NONE));
    assert_eq!(facts.sample_text, "1234.5");

    let red = FormatColor::Rgb([0xC0, 0x00, 0x00]);
    let thin = EdgeStroke { line: BorderLine::Thin, color: FormatColor::Automatic };
    let double = EdgeStroke { line: BorderLine::Double, color: red };
    let format = CellFormatting {
        number_format: Some("#,##0.00".into()),
        horizontal: Some(HorizontalAlignment::Center),
        vertical: Some(VerticalAlignment::Top),
        indent: Some(0),
        wrap: Some(true),
        orientation: Some(TextOrientation::Degrees(-45)),
        font_name: Some("Arial".into()),
        font_size: Some("12".into()),
        bold: Some(true),
        underline: Some(UnderlineStyle::DoubleAccounting),
        font_color: Some(red),
        strikethrough: Some(true),
        borders: RangeBorders {
            left: Some(double),
            right: Some(double),
            top: Some(double),
            bottom: Some(double),
            inside_horizontal: Some(thin),
            inside_vertical: Some(thin),
            ..Default::default()
        },
        fill_color: Some(FormatColor::Rgb([0xFF, 0xFF, 0x00])),
        locked: Some(false),
        hidden: Some(true),
        ..Default::default()
    };
    let edit = format_cells(2, before.stamp, vec![selected], format.clone());
    let preview = operator.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.refusal.is_none(), "{preview:?}");
    assert!(preview.writes.is_empty(), "formatting changes no cell entry: {:?}", preview.writes);
    assert!(preview.properties.contains(&ModelPropertyDiff::Scope {
        source: SourceRef::Workbook,
        property: ModelProperty::StyleTable,
    }));
    operator.commit(edit).unwrap();

    let facts = ask(&operator, request.clone());
    assert_eq!(facts.sample_text, "1,234.50");
    let grid = ask(&operator, query::Cells { interest: Interest::Area(selected) });
    assert_eq!(grid.cells.len(), 4);
    for cell in &grid.cells {
        assert_eq!(cell.alignment.horizontal, HorizontalAlignment::Center);
        assert_eq!(cell.alignment.vertical, VerticalAlignment::Top);
        assert!(!cell.general_number);
    }
    let common = &facts.common;
    assert_eq!(common.number_format.as_deref(), Some("#,##0.00"));
    assert_eq!((common.horizontal, common.vertical), (Some(HorizontalAlignment::Center), Some(VerticalAlignment::Top)));
    assert_eq!((common.wrap, common.shrink), (Some(true), Some(false)));
    assert_eq!(common.orientation, Some(TextOrientation::Degrees(-45)));
    assert_eq!((common.font_name.as_deref(), common.font_size.as_deref()), (Some("Arial"), Some("12")));
    assert_eq!((common.bold, common.italic, common.strikethrough), (Some(true), Some(false), Some(true)));
    assert_eq!(common.underline, Some(UnderlineStyle::DoubleAccounting));
    assert_eq!(common.font_color, Some(red));
    assert_eq!(common.fill_color, Some(FormatColor::Rgb([0xFF, 0xFF, 0x00])));
    assert_eq!(common.pattern, Some(FillPattern::Solid));
    assert_eq!((common.locked, common.hidden), (Some(false), Some(true)));
    assert_eq!(common.borders, format.borders.clone().with_diagonals(EdgeStroke::NONE));
    // The cell left of the range carries the matching edge, as the border commands leave it.
    let beside = ask(&operator, query::CellFormatFor { areas: vec![Area(key(2, 1), key(2, 1))], active: key(2, 1) });
    assert_eq!(beside.common.borders.right, Some(double));
    assert_eq!(beside.common.borders.left, Some(EdgeStroke::NONE));
    // The formula and the literal are untouched.
    let window = ask(&operator, query::Cells { interest: Interest::Area(selected) });
    let input = |at| window.cells.iter().find(|cell| cell.at == at).map(|cell| cell.input.clone());
    assert_eq!(input(key(3, 2)).as_deref(), Some("=B2*2"));
    assert_eq!(input(key(2, 2)).as_deref(), Some("1234.5"));

    // A second change over one cell of the range makes the selection mixed in that property only.
    let current = operator.ask(request.request(), BUDGET).unwrap().stamp;
    operator.commit(format_cells(3, current, vec![Area(key(3, 3), key(3, 3))], CellFormatting {
        italic: Some(true),
        number_format: Some("0%".into()),
        ..Default::default()
    })).unwrap();
    let mixed = ask(&operator, request.clone()).common;
    assert_eq!((mixed.italic, mixed.number_format, mixed.bold), (None, None, Some(true)));

    // The sample tries a code without applying it.
    let trial = ask(&operator, query::FormatSampleFor { at: key(2, 2), number_format: "0.0E+00".into() });
    assert_eq!(trial.text, "1.2E+03");

    // One undo per commit, and the whole dialog commit goes back at once.
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    let restored = ask(&operator, request);
    assert_eq!(restored.common.number_format.as_deref(), Some("General"));
    assert_eq!(restored.common.borders.top, Some(EdgeStroke::NONE));
    assert_eq!(restored.common.bold, Some(false));
    assert_eq!(restored.sample_text, "1234.5");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn format_cells_merges_clears_the_fill_and_refuses_what_the_style_model_lacks() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let selected = Area(key(1, 1), key(2, 2));
    let request = query::CellFormatFor { areas: vec![selected], active: key(1, 1) };
    let stamp = |operator: &dyn WorkbookPort| operator.ask(request.request(), BUDGET).unwrap().stamp;
    operator.commit(format_cells(1, stamp(&operator), vec![selected], CellFormatting {
        merge: Some(true),
        fill_color: Some(FormatColor::Rgb([1, 2, 3])),
        pattern: Some(FillPattern::Gray25),
        pattern_color: Some(FormatColor::Rgb([9, 9, 9])),
        ..Default::default()
    })).unwrap();
    let merged = ask(&operator, request.clone()).common;
    assert_eq!(merged.merge, Some(true));
    assert_eq!(merged.pattern, Some(FillPattern::Gray25));
    assert_eq!(merged.fill_color, Some(FormatColor::Rgb([1, 2, 3])));
    assert_eq!(merged.pattern_color, Some(FormatColor::Rgb([9, 9, 9])));
    let geometry = ask(&operator, query::Geometry { sheet });
    assert_eq!(geometry.merges, vec![selected]);

    // No Color removes the pattern with the colour; clearing Merge cells splits the area.
    operator.commit(format_cells(2, stamp(&operator), vec![selected], CellFormatting {
        merge: Some(false),
        fill_color: Some(FormatColor::Automatic),
        ..Default::default()
    })).unwrap();
    let cleared = ask(&operator, request.clone()).common;
    assert_eq!((cleared.merge, cleared.pattern), (Some(false), Some(FillPattern::None)));
    assert!(ask(&operator, query::Geometry { sheet }).merges.is_empty());

    for (id, unmodelled) in [
        (3, CellFormatting { justify_distributed: Some(true), ..Default::default() }),
        (4, CellFormatting { direction: Some(TextDirection::RightToLeft), ..Default::default() }),
    ] {
        let refused = operator.commit(format_cells(id, stamp(&operator), vec![selected], unmodelled));
        assert!(matches!(&refused, Err(Refusal::NotModelled { owner, .. }) if owner == "dc-s2xup"), "{refused:?}");
    }
    let touching = vec![Area(key(4, 1), key(4, 1)), Area(key(5, 1), key(5, 1))];
    let borders = CellFormatting {
        borders: RangeBorders { top: Some(EdgeStroke { line: BorderLine::Thin, color: FormatColor::Automatic }), ..Default::default() },
        ..Default::default()
    };
    let refused = operator.commit(format_cells(5, stamp(&operator), touching, borders));
    assert!(matches!(refused, Err(Refusal::NotModelled { .. })), "{refused:?}");
    let stale = format_cells(6, Stamp { model: Revision(0), ..stamp(&operator) }, vec![selected], CellFormatting {
        bold: Some(true),
        ..Default::default()
    });
    assert!(matches!(operator.commit(stale), Err(Refusal::Conflict { .. })));
    assert!(matches!(
        operator.commit(format_cells(7, stamp(&operator), vec![selected], CellFormatting {
            font_size: Some("500".into()),
            ..Default::default()
        })),
        Err(Refusal::Invalid { .. })
    ));
}

fn revised(id: u64, stamp: Stamp, change: ModelChange) -> Batch {
    let mut edit = batch(id, vec![Change::Model(change)]);
    edit.workbook = Some(stamp.workbook);
    edit.base = Some(stamp.model);
    edit
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn disjoint_autofit_checks_only_selected_bands_and_keeps_one_sample_budget() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(batch(1, vec![
        enter(at(2, 2), "left"), enter(at(3, 3), "merged gap"), enter(at(5, 5), "right"),
    ])).unwrap();
    operator.commit(format_cells(2, stamp(), vec![Area(at(3, 3), at(4, 4))],
        CellFormatting { merge: Some(true), ..Default::default() })).unwrap();
    let before = stamp();
    for rows in [true, false] {
        let fit = |bands| query::AutoFitContentsFor { area: Area(at(1, 1), at(5, 5)), rows, bands };
        let request = fit(vec![(1, 2), (5, 5)]);
        let result = operator.ask(request.request(), Budget { cells: 2, ..BUDGET }).unwrap();
        let samples = query::AutoFitContentsFor::decode(result).unwrap().body.samples;
        assert_eq!(samples.iter().map(|s| (s.band, s.text.as_str())).collect::<Vec<_>>(),
            [(2, "left"), (5, "right")]);
        assert!(matches!(operator.ask(request.request(), Budget { cells: 1, ..BUDGET }),
            Err(Refusal::OverBudget { .. })));
        // The merged cells between them are passed over (dc-l3q7i).
        for bands in [vec![], vec![(2, 2), (4, 5)]] {
            let result = operator.ask(fit(bands).request(), BUDGET).unwrap();
            let samples = query::AutoFitContentsFor::decode(result).unwrap().body.samples;
            assert_eq!(samples.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["left", "right"]);
        }
        for bands in [vec![(5, 5), (1, 2)], vec![(1, 2), (2, 2)], vec![(5, 6)], vec![(2, 1)]] {
            assert!(matches!(operator.ask(fit(bands).request(), BUDGET),
                Err(Refusal::NotModelled { what, .. }) if what.contains("bands")));
        }
    }
    assert_eq!(stamp(), before);
    // A title merged across one row gives the row its height, and no column a width.
    operator.commit(batch(3, vec![enter(at(8, 1), "title")])).unwrap();
    operator.commit(format_cells(4, stamp(), vec![Area(at(8, 1), at(8, 3))],
        CellFormatting { merge: Some(true), ..Default::default() })).unwrap();
    for (rows, samples) in [(true, 1), (false, 0)] {
        let fit = query::AutoFitContentsFor { area: Area(at(8, 1), at(8, 3)), rows, bands: vec![] };
        let result = operator.ask(fit.request(), BUDGET).unwrap();
        assert_eq!(query::AutoFitContentsFor::decode(result).unwrap().body.samples.len(), samples);
    }
    // It is one line, also when it wraps and holds several (Excel 16.0.20625, dc-l3q7i).
    operator.commit(batch(5, vec![enter(at(8, 1), "two\nlines")])).unwrap();
    operator.commit(format_cells(6, stamp(), vec![Area(at(8, 1), at(8, 1))],
        CellFormatting { wrap: Some(true), ..Default::default() })).unwrap();
    let fit = |area, rows| {
        let result = operator.ask(query::AutoFitContentsFor { area, rows, bands: vec![] }.request(), BUDGET).unwrap();
        query::AutoFitContentsFor::decode(result).unwrap().body.samples
    };
    let samples = fit(Area(at(8, 1), at(8, 3)), true);
    assert_eq!(samples.iter().map(|s| (s.text.as_str(), s.wrap_width)).collect::<Vec<_>>(), [("two lines", None)]);
    // Merged down one column, a text gives the column its width, and no row a height.
    operator.commit(batch(7, vec![enter(at(10, 1), "down")])).unwrap();
    operator.commit(format_cells(8, stamp(), vec![Area(at(10, 1), at(12, 1))],
        CellFormatting { merge: Some(true), ..Default::default() })).unwrap();
    for (rows, count) in [(true, 0), (false, 1)] {
        assert_eq!(fit(Area(at(10, 1), at(12, 1)), rows).len(), count);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn automatic_row_samples_skip_stored_hidden_and_merged_rows_without_editing() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let key = |row| Key(sheet.0, sheet.1, row, 2);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(batch(1, vec![
        enter(key(1), "ordinary"), enter(key(2), "fixed"), enter(key(3), "hidden"),
        enter(key(4), "merged"), enter(key(50000), "offscreen wrapped text"),
    ])).unwrap();
    operator.commit(format_cells(2, stamp(), vec![Area(key(2), key(4)), Area(key(50000), key(50000))],
        CellFormatting { wrap: Some(true), ..Default::default() })).unwrap();
    operator.commit(format_cells(3, stamp(), vec![Area(key(4), Key(sheet.0, sheet.1, 4, 3))],
        CellFormatting { merge: Some(true), ..Default::default() })).unwrap();
    for (row, size) in [(2, 22.5), (3, 0.0)] {
        operator.commit(revised(row as u64 + 2, stamp(), ModelChange::SetAxisSize {
            sheet, rows: true, bands: vec![(row, row)], size,
        })).unwrap();
    }
    let before = stamp();
    let geometry = ask(&operator, query::Geometry { sheet });
    let samples = ask(&operator, query::AutomaticRowContents { sheet }).samples;
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].band, 50000);
    assert_eq!(samples[0].text, "offscreen wrapped text");
    assert!(samples[0].wrap_width.is_some_and(|width| width > 0.0));
    assert_eq!(stamp(), before);
    assert_eq!(ask(&operator, query::Geometry { sheet }), geometry);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn row_height_and_column_width_set_every_band_and_zero_hides() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let heights = revised(1, stamp(), ModelChange::SetAxisSize { sheet, rows: true, bands: vec![(2, 3), (7, 7)], size: 22.5 });
    let preview = operator.preview(&heights, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.writes.is_empty());
    assert_eq!(preview.properties, vec![ModelPropertyDiff::Scope {
        source: SourceRef::Sheet(sheet),
        property: ModelProperty::RowHeights,
    }]);
    operator.commit(heights).unwrap();
    assert_eq!(geometry().rows, vec![(2, Some(22.5), false), (3, Some(22.5), false), (7, Some(22.5), false)]);
    operator.commit(revised(2, stamp(), ModelChange::SetAxisSize { sheet, rows: false, bands: vec![(2, 3)], size: 12.0 })).unwrap();
    let columns = geometry().columns;
    assert!(columns.iter().any(|&(first, last, width, hidden)| first <= 2 && last >= 3 && width.is_some() && !hidden), "{columns:?}");
    // 0 hides, as Excel's Row Height and Column Width do.
    operator.commit(revised(3, stamp(), ModelChange::SetAxisSize { sheet, rows: true, bands: vec![(7, 7)], size: 0.0 })).unwrap();
    assert!(geometry().rows.contains(&(7, Some(22.5), true)) || geometry().rows.iter().any(|&(row, _, hidden)| row == 7 && hidden));
    for (id, rows, size) in [(4, true, 410.0), (5, false, 256.0), (6, true, -1.0)] {
        let refused = operator.commit(revised(id, stamp(), ModelChange::SetAxisSize { sheet, rows, bands: vec![(1, 1)], size }));
        assert!(matches!(refused, Err(Refusal::Excel { .. })), "{refused:?}");
    }
    // One Undo per commit.
    operator.run(Operation::Undo).unwrap();
    assert!(geometry().rows.iter().any(|&(row, _, hidden)| row == 7 && !hidden));
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    assert!(geometry().rows.is_empty() && geometry().columns.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn insert_and_delete_shift_cells_rows_and_columns_and_rewrite_references() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(key(1, 1), "1"), enter(key(2, 1), "2"), enter(key(3, 1), "3"),
        enter(key(1, 2), "10"), enter(key(2, 2), "20"),
        enter(key(5, 4), "=A1+A3"),
    ])).unwrap();
    let all = Area(key(1, 1), key(8, 6));
    let inputs = || {
        let window = ask(&operator, query::Cells { interest: Interest::Area(all) });
        let mut cells: Vec<_> = window.cells.into_iter().filter(|cell| !cell.input.is_empty())
            .map(|cell| (cell.at.2, cell.at.3, cell.input)).collect();
        cells.sort();
        cells
    };
    let stamp = || operator.ask(query::Cells { interest: Interest::Area(all) }.request(), BUDGET).unwrap().stamp;
    let cell = |row, column, text: &str| (row, column, text.to_owned());

    // Shift cells down at A2: A2:A3 move to A3:A4 and the formula follows A3.
    let insert = revised(2, stamp(), ModelChange::InsertCells { selected: Area(key(2, 1), key(2, 1)), shift: InsertShift::Down });
    let preview = operator.preview(&insert, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.refusal.is_none() && !preview.writes.is_empty(), "{preview:?}");
    operator.commit(insert).unwrap();
    assert_eq!(inputs(), vec![
        cell(1, 1, "1"), cell(1, 2, "10"), cell(2, 2, "20"), cell(3, 1, "2"), cell(4, 1, "3"), cell(5, 4, "=A1+A4"),
    ]);
    // Shift cells left at A1: B1 moves into A1.
    operator.commit(revised(3, stamp(), ModelChange::DeleteCells { selected: Area(key(1, 1), key(1, 1)), shift: DeleteShift::Left })).unwrap();
    assert_eq!(inputs()[0], cell(1, 1, "10"));

    // Entire row at row 2 and entire column at column A, each one edit.
    let rows = revised(4, stamp(), ModelChange::InsertCells { selected: Area(key(2, 2), key(2, 3)), shift: InsertShift::EntireRow });
    let preview = operator.preview(&rows, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.properties.contains(&ModelPropertyDiff::Scope {
        source: SourceRef::Sheet(sheet),
        property: ModelProperty::RowsAndColumns,
    }), "{preview:?}");
    operator.commit(rows).unwrap();
    assert!(inputs().contains(&cell(3, 2, "20")), "row 2 moved down: {:?}", inputs());
    assert!(inputs().iter().any(|(row, column, input)| (*row, *column) == (6, 4) && input.starts_with('=')));
    operator.commit(revised(5, stamp(), ModelChange::DeleteCells { selected: Area(key(1, 1), key(1, 1)), shift: DeleteShift::EntireColumn })).unwrap();
    assert!(inputs().contains(&cell(3, 1, "20")), "column A went: {:?}", inputs());
    // Four Undos return the sheet to its entries.
    for _ in 0..4 {
        operator.run(Operation::Undo).unwrap();
    }
    assert_eq!(inputs(), vec![
        cell(1, 1, "1"), cell(1, 2, "10"), cell(2, 1, "2"), cell(2, 2, "20"), cell(3, 1, "3"), cell(5, 4, "=A1+A3"),
    ]);
    let stale = revised(6, Stamp { model: Revision(0), ..stamp() }, ModelChange::InsertCells {
        selected: Area(key(1, 1), key(1, 1)),
        shift: InsertShift::Right,
    });
    assert!(matches!(operator.commit(stale), Err(Refusal::Conflict { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn go_to_special_blanks_excludes_live_spill_cells() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |first: (u32, u32), last: (u32, u32)| Area(key(first.0, first.1), key(last.0, last.1));
    operator.commit(batch(1, vec![
        enter(key(1, 1), "7"), enter(key(2, 1), "=\"\""), enter(key(4, 1), "label"),
        enter(key(2, 2), "=SEQUENCE(2)"), enter(key(1, 3), "=9"),
    ])).unwrap();
    while host.advance() {}
    let blanks = query::SpecialCellsOf {
        areas: vec![area((1, 1), (4, 2))],
        active: key(1, 1),
        kind: SpecialCells::Blanks,
    };
    let find = || query::SpecialCellsOf::decode(operator.ask(blanks.request(), BUDGET).unwrap()).unwrap().body;
    assert_eq!(find().areas, vec![area((1, 2), (1, 2)), area((3, 1), (3, 1)), area((4, 2), (4, 2))]);

    operator.commit(batch(2, vec![enter(key(4, 2), "block"), enter(key(2, 2), "=SEQUENCE(3)")])).unwrap();
    while host.advance() {}
    assert_eq!(find().areas, vec![area((1, 2), (1, 2)), area((3, 1), (3, 2))]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn go_to_special_differences_follow_excel_for_text_formulas_spills_and_multiple_areas() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let rect = |r, c, end_r, end_c| Area(at(r, c), at(end_r, end_c));
    operator.commit(batch(1, vec![
        enter(at(1, 1), "Apple"), enter(at(1, 2), "apple"), enter(at(1, 3), "Pear"),
        enter(at(2, 1), "apple"), enter(at(2, 2), "Apple"), enter(at(2, 3), "pear"),
        enter(at(3, 1), "Apple"), enter(at(3, 2), "Orange"), enter(at(3, 3), "Pear"),
        enter(at(5, 1), "=A1"), enter(at(5, 2), "=B1"), enter(at(5, 3), "=C1"),
        enter(at(6, 1), "=A2"), enter(at(6, 2), "=B2"), enter(at(6, 3), "=C2"),
        enter(at(7, 1), "=A3"), enter(at(7, 2), "=B3"), enter(at(7, 3), "=$C$3"),
        enter(at(9, 1), "=SEQUENCE(3,3)"),
    ])).unwrap();
    while host.advance() {}
    let find = |areas: Vec<Area>, kind| {
        let query = query::SpecialCellsOf { active: areas[0].0, areas, kind };
        operator.ask(query.request(), BUDGET).map(|answer| query::SpecialCellsOf::decode(answer).unwrap().body.areas)
    };
    let rows = SpecialCells::RowDifferences;
    let columns = SpecialCells::ColumnDifferences;
    let none = Err(Refusal::Excel { reason: "No cells were found.".into() });
    let text = rect(1, 1, 3, 3);
    assert_eq!(find(vec![text], rows), Ok(vec![rect(1, 3, 2, 3), rect(3, 2, 3, 3)]));
    assert_eq!(find(vec![text], columns), Ok(vec![rect(3, 2, 3, 2)]));
    let disjoint = vec![rect(1, 1, 2, 2), rect(3, 3, 3, 3)];
    assert_eq!(find(disjoint.clone(), rows), Ok(vec![rect(3, 3, 3, 3)]));
    assert_eq!(find(disjoint, columns), none);
    for kind in [rows, columns] {
        assert_eq!(find(vec![rect(5, 1, 7, 3)], kind), Ok(vec![rect(7, 3, 7, 3)]));
        assert_eq!(find(vec![rect(9, 1, 11, 3)], kind), none);
        assert_eq!(find(vec![rect(1, 1, 1, 1)], kind), none);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn go_to_special_compares_each_band_at_the_active_cells_row_or_column() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(key(2, 2), "1"), enter(key(2, 3), "1"), enter(key(2, 4), "2"),
        enter(key(3, 2), "3"), enter(key(3, 3), "4"), enter(key(3, 4), "4"),
        enter(key(4, 2), "=1"),
    ])).unwrap();
    while host.advance() {}
    let find = |end, kind| {
        let query = query::SpecialCellsOf { areas: vec![Area(key(2, 2), end)], active: key(3, 3), kind };
        operator.ask(query.request(), BUDGET).map(|answer| query::SpecialCellsOf::decode(answer).unwrap().body)
    };
    assert_eq!(find(key(3, 4), SpecialCells::RowDifferences).unwrap(), SpecialCellsFound {
        areas: vec![Area(key(2, 4), key(2, 4)), Area(key(3, 2), key(3, 2))],
        active: key(2, 4),
    });
    assert_eq!(find(key(3, 4), SpecialCells::ColumnDifferences).unwrap().areas,
        vec![Area(key(2, 2), key(2, 4))]);
    assert_eq!(find(key(4, 4), SpecialCells::ColumnDifferences).unwrap().areas,
        vec![Area(key(2, 2), key(2, 4)), Area(key(4, 2), key(4, 4))]);
    // The active cell must still be in the selection.
    assert!(matches!(find(key(2, 4), SpecialCells::ColumnDifferences), Err(Refusal::NotModelled { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn go_to_special_finds_cells_by_kind_in_the_selection_or_on_the_sheet() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |first: (u32, u32), last: (u32, u32)| Area(key(first.0, first.1), key(last.0, last.1));
    operator.commit(batch(1, vec![
        enter(key(1, 1), "Region"), enter(key(1, 2), "Amount"),
        enter(key(2, 1), "West"), enter(key(2, 2), "10"),
        enter(key(3, 1), "East"), enter(key(3, 2), "=B2*2"),
        enter(key(4, 2), "=1/0"),
        enter(key(6, 4), "TRUE"),
    ])).unwrap();
    while host.advance() {}
    let cell = area((2, 2), (2, 2));
    let find = |selected: Area, active: Key, kind| {
        let request = query::SpecialCellsOf { areas: vec![selected], active, kind };
        operator.ask(request.request(), BUDGET).map(|answer| query::SpecialCellsOf::decode(answer).unwrap().body)
    };
    // One selected cell searches the used range.
    let constants = find(cell, key(2, 2), SpecialCells::Constants(ValueKinds::ALL)).unwrap();
    assert_eq!(constants.areas, vec![area((1, 1), (2, 2)), area((3, 1), (3, 1)), area((6, 4), (6, 4))]);
    assert_eq!(constants.active, key(2, 2), "the active cell stays when the result holds it");
    let text = ValueKinds { numbers: false, text: true, logicals: false, errors: false };
    assert_eq!(find(cell, key(2, 2), SpecialCells::Constants(text)).unwrap(), SpecialCellsFound {
        areas: vec![area((1, 1), (1, 2)), area((2, 1), (3, 1))],
        active: key(1, 1),
    });
    let logicals = ValueKinds { numbers: false, text: false, logicals: true, errors: false };
    assert_eq!(find(cell, key(2, 2), SpecialCells::Constants(logicals)).unwrap().areas, vec![area((6, 4), (6, 4))]);
    assert_eq!(find(cell, key(2, 2), SpecialCells::Formulas(ValueKinds::ALL)).unwrap().areas, vec![area((3, 2), (4, 2))]);
    let errors = ValueKinds { numbers: false, text: false, logicals: false, errors: true };
    assert_eq!(find(cell, key(2, 2), SpecialCells::Formulas(errors)).unwrap().areas, vec![area((4, 2), (4, 2))]);
    // A selection of several cells searches itself.
    assert_eq!(
        find(area((1, 1), (2, 1)), key(1, 1), SpecialCells::Constants(ValueKinds::ALL)).unwrap().areas,
        vec![area((1, 1), (2, 1))]
    );
    assert_eq!(
        find(area((1, 1), (6, 4)), key(1, 1), SpecialCells::Blanks).unwrap().areas,
        vec![area((1, 3), (4, 4)), area((4, 1), (4, 1)), area((5, 1), (5, 4)), area((6, 1), (6, 3))]
    );
    assert_eq!(find(cell, key(2, 2), SpecialCells::CurrentRegion).unwrap().areas, vec![area((1, 1), (4, 2))]);
    assert_eq!(find(cell, key(2, 2), SpecialCells::LastCell).unwrap(), SpecialCellsFound {
        areas: vec![area((6, 4), (6, 4))],
        active: key(6, 4),
    });
    let formula = area((3, 2), (3, 2));
    assert_eq!(
        find(formula, key(3, 2), SpecialCells::Precedents { all_levels: false }).unwrap(),
        SpecialCellsFound { areas: vec![cell], active: key(2, 2) }
    );
    assert_eq!(
        find(cell, key(2, 2), SpecialCells::Dependents { all_levels: true }).unwrap(),
        SpecialCellsFound { areas: vec![formula], active: key(3, 2) }
    );
    // Excel's alert when nothing is of the kind.
    for kind in [
        SpecialCells::Notes, SpecialCells::CurrentArray, SpecialCells::DataValidation { same: false },
        SpecialCells::Precedents { all_levels: false },
    ] {
        assert_eq!(find(cell, key(2, 2), kind), Err(Refusal::Excel { reason: "No cells were found.".into() }), "{kind:?}");
    }
    for kind in [SpecialCells::RowDifferences, SpecialCells::ColumnDifferences] {
        assert_eq!(find(cell, key(2, 2), kind), Err(Refusal::Excel { reason: "No cells were found.".into() }));
    }
    for kind in [SpecialCells::Objects] {
        assert!(matches!(find(cell, key(2, 2), kind), Err(Refusal::NotModelled { owner, .. }) if owner == "dc-s2xup"), "{kind:?}");
    }

    // Visible cells only leaves hidden rows and columns out of the selection.
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(2, stamp, ModelChange::SetRowsHidden { sheet, bands: vec![(3, 3)], hidden: true })).unwrap();
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(3, stamp, ModelChange::SetColumnsHidden { sheet, bands: vec![(2, 2)], hidden: true })).unwrap();
    assert_eq!(
        find(area((1, 1), (4, 3)), key(1, 1), SpecialCells::VisibleCellsOnly).unwrap().areas,
        vec![area((1, 1), (2, 1)), area((1, 3), (2, 3)), area((4, 1), (4, 1)), area((4, 3), (4, 3))]
    );
    // The same where the rows are hidden to the end of the sheet, which the geometry says in one word.
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(4, stamp, ModelChange::SetRowsHidden { sheet, bands: vec![(6, 1_048_576)], hidden: true })).unwrap();
    let geometry = query::Geometry::decode(operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body;
    assert!(geometry.rows_hidden && geometry.rows.len() < 20);
    assert_eq!(
        find(area((1, 1), (1_048_576, 1)), key(1, 1), SpecialCells::VisibleCellsOnly).unwrap().areas,
        vec![area((1, 1), (2, 1)), area((4, 1), (5, 1))]
    );
    operator.run(Operation::Undo).unwrap();
    // Data validation: every validated cell, or the active cell's rule.
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(5, stamp, ModelChange::SetValidation {
        selected: area((8, 1), (9, 1)),
        settings: ValidationSettings::List { source: "a,b".into() },
    })).unwrap();
    assert_eq!(find(cell, key(2, 2), SpecialCells::DataValidation { same: false }).unwrap().areas, vec![area((8, 1), (9, 1))]);
    assert_eq!(
        find(area((8, 1), (8, 1)), key(8, 1), SpecialCells::DataValidation { same: true }).unwrap().areas,
        vec![area((8, 1), (9, 1))]
    );
    assert_eq!(find(cell, key(2, 2), SpecialCells::DataValidation { same: true }), Err(Refusal::Excel { reason: "No cells were found.".into() }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_next_walks_the_matches_in_order_and_wraps() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(at(2, 3), "hit"), enter(at(5, 1), "hit"), enter(at(2, 1), "hit"),
    ])).unwrap();
    while host.advance() {}
    let step = |active, order, text: &str| ask(&operator, query::FindNext {
        scope: FindScope { sheet, areas: vec![Area(active, active)] },
        active,
        options: FindOptions {
            text: text.into(), order, within: FindWithin::Sheet, look_in: FindLookIn::Formulas,
            match_case: false, entire_cell: true,
        },
    });
    let next = |active, order| step(active, order, "hit").next.map(|key| (key.2, key.3));
    assert_eq!(next(at(1, 1), FindOrder::ByRows), Some((2, 1)));
    assert_eq!(next(at(2, 1), FindOrder::ByRows), Some((2, 3)));
    assert_eq!(next(at(2, 3), FindOrder::ByRows), Some((5, 1)));
    assert_eq!(next(at(5, 1), FindOrder::ByRows), Some((2, 1)), "past the last match it wraps");
    assert_eq!(next(at(2, 1), FindOrder::ByColumns), Some((5, 1)));
    assert_eq!(next(at(5, 1), FindOrder::ByColumns), Some((2, 3)));
    assert_eq!(step(at(1, 1), FindOrder::ByRows, "absent"), FindStep { next: None, active_matches: false });
    assert!(!step(at(2, 2), FindOrder::ByRows, "hit").active_matches);
    assert!(step(at(2, 1), FindOrder::ByRows, "hit").active_matches);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_and_replace_cross_the_first_page_and_review_every_change_together() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut changes = (1..=1002).map(|row| enter(at(row, 1), "hit")).collect::<Vec<_>>();
    changes.push(enter(at(1, 2), "hit"));
    operator.commit(batch(1, changes)).unwrap();
    while host.advance() {}
    let active = at(1001, 1);
    let scope = FindScope { sheet, areas: vec![Area(active, active)] };
    let options = FindOptions {
        text: "hit".into(), order: FindOrder::ByColumns, within: FindWithin::Sheet,
        look_in: FindLookIn::Formulas, match_case: false, entire_cell: true,
    };
    let list = ask(&operator, query::FindIn { offset: 0, scope: scope.clone(), options: options.clone() });
    assert!(!list.partial);
    assert_eq!(list.total, 1003);
    assert_eq!(list.cells.len(), 1000);
    let tail = ask(&operator, query::FindIn { offset: 1000, scope: scope.clone(), options: options.clone() });
    assert_eq!(tail.total, 1003);
    assert!(!tail.partial);
    assert_eq!(tail.cells.iter().map(|cell| cell.at).collect::<Vec<_>>(), [active, at(1002, 1), at(1, 2)]);
    assert_eq!(list.cells.last().unwrap().at, at(1000, 1), "order before limiting the list");
    let step = |active, look_in| ask(&operator, query::FindNext {
        scope: FindScope { sheet, areas: vec![Area(active, active)] },
        active, options: FindOptions { look_in, ..options.clone() },
    });
    assert_eq!(step(active, FindLookIn::Formulas), FindStep { next: Some(at(1002, 1)), active_matches: true });
    assert_eq!(step(at(1002, 1), FindLookIn::Values).next, Some(at(1, 2)));
    assert_eq!(step(at(1, 2), FindLookIn::Values).next, Some(at(1, 1)));
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let replace = |id, scope: FindScope, only| revised(id, stamp(), ModelChange::Replace {
        scope, options: options.clone(), replacement: "changed".into(), only,
    });
    let before = stamp().model;
    let every = replace(2, scope.clone(), None);
    let preview = operator.preview(&every, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.writes.len(), 1003);
    assert!(preview.writes.iter().all(|edit|
        edit.before.as_deref() == Some("hit") && edit.after.as_deref() == Some("changed")));
    assert_eq!(stamp().model, before);
    operator.commit(every).unwrap();
    assert_eq!(step(active, FindLookIn::Formulas), FindStep { next: None, active_matches: false });
    operator.run(Operation::Undo).unwrap();
    for cell in [at(1, 1), active, at(1002, 1), at(1, 2)] {
        assert!(step(cell, FindLookIn::Formulas).active_matches);
    }
    let before = stamp().model;
    let limited = FindScope { sheet, areas: vec![Area(at(1, 1), at(2, 1))] };
    assert!(operator.commit(replace(3, limited, Some(active))).is_err());
    assert_eq!(stamp().model, before);
    operator.commit(replace(4, scope, Some(active))).unwrap();
    let changed = step(active, FindLookIn::Formulas);
    assert_eq!(changed, FindStep { next: Some(at(1002, 1)), active_matches: false });
    operator.run(Operation::Undo).unwrap();
    assert!(step(active, FindLookIn::Formulas).active_matches);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_all_refuses_an_oversized_replacement_without_publishing_a_prefix() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let source = "x".repeat(128);
    operator.commit(batch(1, (1..=1600).map(|row| enter(at(row), &source)).collect())).unwrap();
    while host.advance() {}
    let scope = FindScope { sheet, areas: vec![Area(at(1), at(1))] };
    let options = FindOptions {
        text: "x".into(), order: FindOrder::ByRows, within: FindWithin::Sheet,
        look_in: FindLookIn::Formulas, match_case: false, entire_cell: false,
    };
    let tail = ask(&operator, query::FindIn { offset: 1000, scope: scope.clone(), options: options.clone() });
    assert_eq!((tail.total, tail.partial, tail.cells[0].at), (1600, false, at(1001)));
    // Each new entry is legal on its own. Together they exceed the text budget.
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let before = stamp();
    let every = revised(2, before, ModelChange::Replace {
        scope, options, replacement: "y".repeat(255), only: None,
    });
    let refused = operator.preview(&every, PreviewDepth::WritesOnly).unwrap();
    assert!(matches!(refused.refusal, Some(Refusal::NotModelled { owner, .. }) if owner == "dc-971p.74"));
    assert!(refused.writes.is_empty());
    assert!(matches!(operator.commit(every), Err(Refusal::NotModelled { owner, .. }) if owner == "dc-971p.74"));
    assert_eq!(stamp().model, before.model);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_next_refuses_an_incomplete_walk_instead_of_wrapping_or_claiming_no_matches() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let active = Key(sheet.0, sheet.1, 1, 1);
    let pattern = "x".repeat(250);
    // The texts between the two matches use up what a search reads.
    let long = "y".repeat(32000);
    let mut entries = vec![enter(active, &pattern)];
    entries.extend((2..=252).map(|row| enter(Key(sheet.0, sheet.1, row, 1), &long)));
    entries.push(enter(Key(sheet.0, sheet.1, 253, 1), &pattern));
    operator.commit(batch(1, entries)).unwrap();
    while host.advance() {}
    let scope = FindScope { sheet, areas: vec![Area(active, active)] };
    let options = FindOptions {
        text: pattern.clone(), order: FindOrder::ByRows, within: FindWithin::Sheet, look_in: FindLookIn::Formulas,
        match_case: true, entire_cell: true,
    };
    let list = ask(&operator, query::FindIn { offset: 0, scope: scope.clone(), options: options.clone() });
    assert!(list.partial);
    assert_eq!(list.cells.iter().map(|cell| cell.at).collect::<Vec<_>>(), [active]);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let before = stamp();
    let every = revised(2, before, ModelChange::Replace {
        scope, options, replacement: "changed".into(), only: None,
    });
    let refused = operator.preview(&every, PreviewDepth::WritesOnly).unwrap();
    assert!(matches!(refused.refusal, Some(Refusal::NotModelled { owner, .. }) if owner == "dc-971p.74"));
    assert!(refused.writes.is_empty());
    assert!(matches!(operator.commit(every), Err(Refusal::NotModelled { owner, .. }) if owner == "dc-971p.74"));
    assert_eq!(stamp().model, before.model);
    for text in [pattern, "z".repeat(250)] {
        let request = query::FindNext {
            scope: FindScope { sheet, areas: vec![Area(active, active)] },
            active,
            options: FindOptions {
                text, order: FindOrder::ByRows, within: FindWithin::Sheet, look_in: FindLookIn::Formulas,
                match_case: true, entire_cell: true,
            },
        };
        assert!(matches!(operator.ask(request.request(), BUDGET),
            Err(Refusal::NotModelled { owner, what }) if owner == "dc-971p.74" && what.contains("search limit")));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_follows_tab_order_across_inserted_sheets_and_an_empty_active_sheet() {
    let (host, last) = workbook();
    let operator = port(&host);
    for id in 1..=2 {
        let stamp = operator.ask(query::Geometry { sheet: last }.request(), BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, ModelChange::InsertWorksheetBefore { before: last })).unwrap();
    }
    let (first, empty) = host.with_session(SelectionCause::Open, |session| {
        let sheets = session.host().sheets();
        (Sheet::of(sheets[0].id()), Sheet::of(sheets[1].id()))
    });
    let at = |sheet: Sheet| Key(sheet.0, sheet.1, 1, 1);
    operator.commit(batch(3, vec![enter(at(first), "hit"), enter(at(last), "hit")])).unwrap();
    while host.advance() {}
    for order in [FindOrder::ByRows, FindOrder::ByColumns] {
        let options = FindOptions {
            text: "hit".into(), order, within: FindWithin::Workbook, look_in: FindLookIn::Formulas,
            match_case: false, entire_cell: true,
        };
        let scope = |sheet| FindScope { sheet, areas: vec![Area(at(sheet), at(sheet))] };
        let list = ask(&operator, query::FindIn { offset: 0, scope: scope(empty), options: options.clone() });
        assert_eq!(list.cells.iter().map(|cell| cell.at).collect::<Vec<_>>(), [at(first), at(last)]);
        for (start, end) in [(first, last), (empty, last), (last, first)] {
            let step = ask(&operator, query::FindNext { scope: scope(start), options: options.clone(), active: at(start) });
            assert_eq!(step, FindStep { next: Some(at(end)), active_matches: start != empty });
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_lists_matches_in_search_order_and_replace_rewrites_entries_in_one_edit() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(key(1, 1), "total"), enter(key(1, 2), "Total cost"),
        enter(key(2, 1), "=LEN(\"total\")"), enter(key(3, 3), "subtotal"),
        enter(key(5, 4), "other"),
    ])).unwrap();
    while host.advance() {}
    let options = |text: &str| FindOptions {
        text: text.into(),
        within: FindWithin::Sheet,
        order: FindOrder::ByRows,
        look_in: FindLookIn::Formulas,
        match_case: false,
        entire_cell: false,
    };
    let cell = FindScope { sheet, areas: vec![Area(key(9, 9), key(9, 9))] };
    let find = |scope: &FindScope, options: FindOptions| {
        operator
            .ask(query::FindIn { offset: 0, scope: scope.clone(), options }.request(), BUDGET)
            .map(|answer| query::FindIn::decode(answer).unwrap().body)
    };
    let cells = |found: FindMatches| found.cells.into_iter().map(|cell| cell.cell).collect::<Vec<_>>();
    // By rows over the sheet, in entries.
    let all = find(&cell, options("total")).unwrap();
    assert!(!all.partial);
    assert_eq!(all.cells[2].formula, "=LEN(\"total\")");
    assert_eq!((all.cells[0].sheet.as_str(), all.cells[0].value.as_str()), ("Sheet1", "total"));
    assert_eq!(cells(all), ["$A$1", "$B$1", "$A$2", "$C$3"]);
    assert_eq!(cells(find(&cell, FindOptions { order: FindOrder::ByColumns, ..options("total") }).unwrap()), ["$A$1", "$A$2", "$B$1", "$C$3"]);
    assert_eq!(cells(find(&cell, FindOptions { match_case: true, ..options("Total") }).unwrap()), ["$B$1"]);
    assert_eq!(cells(find(&cell, FindOptions { entire_cell: true, ..options("total") }).unwrap()), ["$A$1"]);
    // Excel's wildcards.
    assert_eq!(cells(find(&cell, FindOptions { entire_cell: true, ..options("t*l") }).unwrap()), ["$A$1"]);
    assert_eq!(cells(find(&cell, FindOptions { entire_cell: true, ..options("?ubtotal") }).unwrap()), ["$C$3"]);
    // Values looks at what the grid shows: the formula's result.
    assert_eq!(cells(find(&cell, FindOptions { look_in: FindLookIn::Values, entire_cell: true, ..options("5") }).unwrap()), ["$A$2"]);
    // A selection of several cells searches itself.
    let column = FindScope { sheet, areas: vec![Area(key(1, 1), key(2, 1))] };
    assert_eq!(cells(find(&column, options("total")).unwrap()), ["$A$1", "$A$2"]);
    assert!(find(&cell, options("absent")).unwrap().cells.is_empty());
    assert!(find(&cell, FindOptions { look_in: FindLookIn::Notes, ..options("total") })
        .unwrap().cells.is_empty(), "Notes skips matching cell entries");

    let inputs = || {
        let window = ask(&operator, query::Cells { interest: Interest::Area(Area(key(1, 1), key(5, 4))) });
        let mut cells: Vec<_> = window.cells.into_iter().filter(|cell| !cell.input.is_empty())
            .map(|cell| (cell.at.2, cell.at.3, cell.input)).collect();
        cells.sort();
        cells.into_iter().map(|(_, _, input)| input).collect::<Vec<_>>()
    };
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let replace = |id, scope: &FindScope, text: &str, with: &str, only| revised(id, stamp(), ModelChange::Replace {
        scope: scope.clone(),
        options: options(text),
        replacement: with.into(),
        only,
    });
    // Replace changes one cell.
    operator.commit(replace(2, &cell, "total", "sum", Some(key(1, 1)))).unwrap();
    assert_eq!(inputs(), ["sum", "Total cost", "=LEN(\"total\")", "subtotal", "other"]);
    // Replace All changes every match as one edit, previewed cell by cell.
    let every = replace(3, &cell, "total", "sum", None);
    let preview = operator.preview(&every, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.writes.len(), 3, "{preview:?}");
    operator.commit(every).unwrap();
    assert_eq!(inputs(), ["sum", "sum cost", "=LEN(\"sum\")", "subsum", "other"]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(inputs(), ["sum", "Total cost", "=LEN(\"total\")", "subtotal", "other"]);
    // Nothing to change, an unrecognised escape and a stale revision leave the workbook unchanged.
    assert!(operator.commit(replace(4, &cell, "absent", "x", None)).is_err());
    assert!(matches!(
        operator.commit(replace(5, &cell, "t~l", "x", None)),
        Err(Refusal::NotModelled { owner, .. }) if owner == "dc-s2xup"
    ));
    let mut stale = replace(6, &cell, "sum", "x", None);
    stale.base = Some(Revision(0));
    assert!(matches!(operator.commit(stale), Err(Refusal::Conflict { .. })));
    assert_eq!(inputs(), ["sum", "Total cost", "=LEN(\"total\")", "subtotal", "other"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_replace_accepts_escaped_wildcard_characters_in_find_text() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |column| Key(sheet.0, sheet.1, 1, column);
    operator.commit(batch(1, vec![
        enter(at(1), "slot*?~code"),
        enter(at(2), "slotXYZcode"),
        enter(at(3), "=\"slot*?~code\""),
    ])).unwrap();
    while host.advance() {}

    let change = ModelChange::Replace {
        scope: FindScope { sheet, areas: vec![Area(at(1), at(1))] },
        options: FindOptions {
            text: "~*~?~~".into(),
            within: FindWithin::Sheet,
            order: FindOrder::ByRows,
            look_in: FindLookIn::Formulas,
            match_case: false,
            entire_cell: false,
        },
        replacement: "/".into(),
        only: None,
    };
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let replace = revised(2, stamp, change);
    let preview = operator.preview(&replace, PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.writes.len(), 2, "{preview:?}");

    let inputs = || {
        let mut cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(1), at(3))) }).cells;
        cells.sort_by_key(|cell| cell.at.3);
        cells.into_iter().map(|cell| cell.input).collect::<Vec<_>>()
    };
    assert_eq!(inputs(), ["slot*?~code", "slotXYZcode", "=\"slot*?~code\""]);
    assert_eq!(operator.commit(replace).unwrap().model, Revision(stamp.model.0 + 1));
    assert_eq!(inputs(), ["slot/code", "slotXYZcode", "=\"slot/code\""]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(inputs(), ["slot*?~code", "slotXYZcode", "=\"slot*?~code\""]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_cell_reviews_follow_history_and_reopen_without_compatibility_notes() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let note = Key(sheet.0, sheet.1, 2, 2);
    let thread = Key(sheet.0, sheet.1, 2, 3);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let edit = |id, at, change| revised(id, stamp(), ModelChange::ReviewCell { at, change });
    let read = |at| ask(&operator, query::Cells { interest: Interest::Area(Area(at, at)) }).cells
        .into_iter().next().and_then(|cell| cell.review);
    let new_note = || ReviewChange::NewNote { author: "Lee".into(), text: "First".into(), shown: false };
    let comment = |reply, text: &str| ReviewChange::Comment {
        author: if reply { "Jo" } else { "Lee" }.into(),
        text: text.into(), timestamp: "2026-12-15T00:00:00Z".into(), reply,
    };
    let stale = edit(2, note, ReviewChange::EditNote { text: "Stale".into() });
    operator.commit(edit(1, note, new_note())).unwrap();
    assert!(matches!(operator.commit(stale), Err(Refusal::Conflict { .. })));
    assert!(operator.commit(edit(3, note, comment(false, "Duplicate"))).is_err());
    operator.commit(edit(4, note, ReviewChange::EditNote { text: "North
South".into() })).unwrap();
    assert_eq!(read(note).unwrap().messages[0].text, "North
South");
    operator.run(Operation::Undo).unwrap();
    assert_eq!(read(note).unwrap().messages[0].text, "First");
    operator.run(Operation::Redo).unwrap();
    assert!(operator.commit(edit(5, thread, comment(true, "Orphan"))).is_err());
    operator.commit(edit(6, thread, comment(false, "Root"))).unwrap();
    assert!(operator.commit(edit(7, thread, ReviewChange::EditNote { text: "Wrong kind".into() })).is_err());
    operator.commit(edit(8, thread, comment(true, "Reply"))).unwrap();
    let expected = [read(note).unwrap(), read(thread).unwrap()];
    assert!(!expected[0].threaded);
    assert_eq!(expected[0].messages, [ReviewMessage { author: "Lee".into(), text: "North
South".into() }]);
    assert!(expected[1].threaded);
    assert_eq!(expected[1].messages, [
        ReviewMessage { author: "Lee".into(), text: "Root".into() },
        ReviewMessage { author: "Jo".into(), text: "Reply".into() },
    ]);
    let mut bytes = Vec::new();
    host.save_as("Review.xlsx", calc_host::SpreadsheetFormat::Xlsx, |saved| {
        bytes = saved.to_vec();
        Ok(())
    }).unwrap();
    let reopened = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let sheet = Sheet::of(reopened.host().sheets()[0].id());
    let host = SkinHost::new(reopened);
    for (column, review) in [2, 3].into_iter().zip(expected) {
        let at = Key(sheet.0, sheet.1, 2, column);
        let cells = ask(&port(&host), query::Cells { interest: Interest::Area(Area(at, at)) }).cells;
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].shown.value, RawValue::Blank);
        assert_eq!(cells[0].review.as_ref(), Some(&review));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__a_note_left_open_stays_open_in_the_file() {
    let (host, sheet) = workbook();
    let reopen = |host: &SkinHost| {
        let mut bytes = Vec::new();
        host.save_as("Notes.xlsx", calc_host::SpreadsheetFormat::Xlsx, |saved| { bytes = saved.to_vec(); Ok(()) }).unwrap();
        let reopened = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let sheet = Sheet::of(reopened.host().sheets()[0].id());
        (SkinHost::new(reopened), sheet)
    };
    let change = |host: &SkinHost, id, at, change| {
        let operator = port(host);
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, ModelChange::ReviewCell { at, change }))
    };
    let open = |host: &SkinHost, sheet: Sheet| [2, 3].map(|column| {
        let at = Key(sheet.0, sheet.1, 2, column);
        ask(&port(host), query::Cells { interest: Interest::Area(Area(at, at)) }).cells[0].review.as_ref().unwrap().shown
    });
    for (id, column) in [(1, 2), (2, 3)] {
        let note = ReviewChange::NewNote { author: "Lee".into(), text: "First".into(), shown: false };
        change(&host, id, Key(sheet.0, sheet.1, 2, column), note).unwrap();
    }
    // A note that has no box yet, and then ones whose box the file holds.
    change(&host, 3, Key(sheet.0, sheet.1, 2, 2), ReviewChange::ShowNote { shown: true }).unwrap();
    assert_eq!(open(&host, sheet), [true, false]);
    port(&host).run(Operation::Undo).unwrap();
    assert_eq!(open(&host, sheet), [false, false]);
    port(&host).run(Operation::Redo).unwrap();
    let (host, sheet) = reopen(&host);
    assert_eq!(open(&host, sheet), [true, false]);
    change(&host, 1, Key(sheet.0, sheet.1, 2, 2), ReviewChange::ShowNote { shown: false }).unwrap();
    change(&host, 2, Key(sheet.0, sheet.1, 2, 3), ReviewChange::ShowNote { shown: true }).unwrap();
    let (host, sheet) = reopen(&host);
    assert_eq!(open(&host, sheet), [false, true]);
    assert!(change(&host, 1, Key(sheet.0, sheet.1, 9, 9), ReviewChange::ShowNote { shown: true }).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_large_note_keeps_its_marker_without_returning_truncated_text() {
    let (host, sheet) = workbook();
    let at = Key(sheet.0, sheet.1, 2, 2);
    let text = "表".repeat(16_384);
    add_review_note(&host, at, &text, false);
    let cells = ask(&port(&host), query::Cells { interest: Interest::Area(Area(at, at)) }).cells;
    assert_eq!(cells[0].review.as_deref(), Some(&CellReview { threaded: false, messages: Vec::new(), shown: false, look: None }));
    host.with_session(SelectionCause::Open, |session| {
        assert_eq!(session.host().model().definitions().review_notes(sheet.id())[0].text, text);
    });
}

fn add_review_note(host: &SkinHost, at: Key, text: &str, threaded: bool) {
    use calc_host::{ReviewAction, SkinIntent, WorkbookCommand};

    let receipt = host.with_session(SelectionCause::Open, |session| {
        session.dispatch(SkinIntent::Command(WorkbookCommand::ReviewAction {
            at: at.cell().unwrap(),
            revision: session.host().revision().get(),
            action: ReviewAction::Create {
                parent: None,
                threaded,
                author: "Scratch author".into(),
                text: text.into(),
                timestamp: "2026-11-29T00:00:00Z".into(),
            },
        }))
    });
    assert!(receipt.accepted(), "{receipt:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_find_notes_searches_sparse_legacy_annotations_in_scope() {
    let (host, sheet) = workbook();
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    for (at, text, threaded) in [
        (key(4, 2), "North budget", false),
        (key(3, 5), "north BUDGET", false),
        (key(2, 2), "North budget", true),
    ] {
        add_review_note(&host, at, text, threaded);
    }
    let operator = port(&host);
    operator.commit(batch(1, vec![enter(key(1, 1), "North budget")])).unwrap();
    let search = |areas, order, match_case, text: &str| {
        ask(&operator, query::FindIn {
            offset: 0,
            scope: FindScope { sheet, areas },
            options: FindOptions {
                text: text.into(),
                within: FindWithin::Sheet,
                order,
                look_in: FindLookIn::Notes,
                match_case,
                entire_cell: true,
            },
        }).cells.into_iter().map(|found| found.at).collect::<Vec<_>>()
    };
    let one_cell = vec![Area(key(1, 1), key(1, 1))];
    assert_eq!(search(one_cell.clone(), FindOrder::ByRows, false, "North*b?dget"), [key(3, 5), key(4, 2)]);
    assert_eq!(search(one_cell.clone(), FindOrder::ByColumns, false, "North*b?dget"), [key(4, 2), key(3, 5)]);
    assert_eq!(search(one_cell, FindOrder::ByRows, true, "North budget"), [key(4, 2)]);
    assert_eq!(search(vec![Area(key(1, 1), key(4, 2))], FindOrder::ByRows, false, "North budget"), [key(4, 2)]);
    let active = key(4, 2);
    let step = ask(&operator, query::FindNext {
        scope: FindScope { sheet, areas: vec![Area(key(1, 1), active)] },
        active,
        options: FindOptions {
            text: "North*b?dget".into(), order: FindOrder::ByColumns, within: FindWithin::Sheet,
            look_in: FindLookIn::Notes, match_case: false, entire_cell: true,
        },
    });
    assert_eq!(step, FindStep { next: Some(active), active_matches: true }, "wrap inside the selection");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn page_setup_keeps_print_areas_and_titles_on_a_sheet_with_a_quoted_comma() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let request = query::PageSetupOf { sheet };
    let stamp = || operator.ask(request.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp(), ModelChange::RenameSheet { sheet, name: "Q1, O'Brien".into() })).unwrap();
    let settings = PageSettings {
        print_area: Some("A1:C8,E1:G8".into()),
        print_titles: Some("$1:$2,$A:$A".into()),
        ..Default::default()
    };
    operator.commit(revised(2, stamp(), ModelChange::PageSetup { sheet, settings: Box::new(settings) })).unwrap();
    let shown = ask(&operator, request.clone());
    assert_eq!(shown.print_area.as_deref(), Some("$A$1:$C$8,$E$1:$G$8"));
    assert_eq!(shown.print_titles.as_deref(), Some("$1:$2,$A:$A"));
    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    assert_eq!(preview.plan.pages.len(), 2);
    assert_eq!(preview.plan.pages[1].body.0.3, 5);
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (reopened, _) = object_fixture(&bytes);
    assert_eq!(ask(&port(&reopened), request), shown);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn page_setup_reads_excels_defaults_and_commits_every_tab_in_one_undo_step() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let request = query::PageSetupOf { sheet };
    let stamp = |operator: &dyn WorkbookPort| operator.ask(request.request(), BUDGET).unwrap().stamp;
    let defaults = ask(&operator, request.clone());
    // The geometry tells what the Page Layout tab shows (dc-sei2d).
    let layout = |settings: &PageSettings| PageSettings {
        orientation: settings.orientation, scaling: settings.scaling, paper_size: settings.paper_size,
        margins: settings.margins, gridlines: settings.gridlines, headings: settings.headings, ..Default::default()
    };
    let shown = || *ask(&operator, query::Geometry { sheet }).page.unwrap();
    assert_eq!(shown(), layout(&defaults));
    assert_eq!(defaults, PageSettings {
        orientation: Some(PageOrientation::Portrait),
        scaling: Some(PageScaling::AdjustTo(100)),
        paper_size: Some(1),
        first_page_number: Some(FirstPageNumber::Auto),
        margins: Some(PageMargins::NORMAL),
        center_horizontally: Some(false),
        center_vertically: Some(false),
        header: Some(String::new()),
        footer: Some(String::new()),
        first_header: Some(String::new()),
        first_footer: Some(String::new()),
        even_header: Some(String::new()),
        even_footer: Some(String::new()),
        row_breaks: Some(Vec::new()),
        column_breaks: Some(Vec::new()),
        different_odd_even: Some(false),
        different_first_page: Some(false),
        scale_with_document: Some(true),
        align_with_margins: Some(true),
        print_area: Some(String::new()),
        print_titles: Some(String::new()),
        gridlines: Some(false),
        black_and_white: Some(false),
        draft_quality: Some(false),
        headings: Some(false),
        comments: Some(PrintComments::None),
        errors: Some(PrintErrors::Displayed),
        page_order: Some(PageOrder::DownThenOver),
    });
    let change = PageSettings {
        orientation: Some(PageOrientation::Landscape),
        scaling: Some(PageScaling::FitTo { wide: Some(1), tall: None }),
        paper_size: Some(9),
        first_page_number: Some(FirstPageNumber::Number(3)),
        margins: Some(PageMargins { top: 1.0, bottom: 1.0, left: 0.5, right: 0.5, header: 0.25, footer: 0.25 }),
        center_horizontally: Some(true),
        header: Some("&LBudget&RPage &P of &N".into()),
        footer: Some("&C&D".into()),
        first_header: Some("&CCover".into()),
        first_footer: Some("&CFront".into()),
        even_header: Some("&LEven".into()),
        even_footer: Some("&R&P".into()),
        row_breaks: Some(vec![5, 9]),
        column_breaks: Some(vec![3]),
        different_first_page: Some(true),
        print_area: Some("A1:C10".into()),
        print_titles: Some("$1:$2,$A:$A".into()),
        gridlines: Some(true),
        black_and_white: Some(true),
        headings: Some(true),
        comments: Some(PrintComments::AtEndOfSheet),
        errors: Some(PrintErrors::Dashes),
        page_order: Some(PageOrder::OverThenDown),
        ..Default::default()
    };
    let edit = revised(1, stamp(&operator), ModelChange::PageSetup { sheet, settings: Box::new(change.clone()) });
    let preview = operator.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.refusal.is_none() && preview.writes.is_empty(), "{preview:?}");
    assert!(preview.properties.contains(&ModelPropertyDiff::Scope {
        source: SourceRef::Sheet(sheet),
        property: ModelProperty::PageSetup,
    }));
    operator.commit(edit).unwrap();
    let set = ask(&operator, request.clone());
    assert_eq!(set, PageSettings {
        print_area: Some("$A$1:$C$10".into()),
        center_vertically: Some(false),
        different_odd_even: Some(false),
        scale_with_document: Some(true),
        align_with_margins: Some(true),
        draft_quality: Some(false),
        ..change.clone()
    });
    // The sheet has no notes, so asking for them at its end adds no page.
    assert!(ask(&operator, query::PrintPreviewOf { sheet }).plan.note_pages.is_empty());
    // The same settings again change nothing and are no error.
    assert_eq!(shown(), layout(&ask(&operator, request.clone())));
    assert_ne!(shown(), layout(&defaults));
    let again = revised(2, stamp(&operator), ModelChange::PageSetup { sheet, settings: Box::new(change) });
    let before = stamp(&operator);
    operator.commit(again).unwrap();
    assert_eq!(stamp(&operator).model, before.model);
    // The workbook file carries the settings.
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (reopened, _) = object_fixture(&bytes);
    assert_eq!(ask(&port(&reopened), request.clone()), set);
    // Out-of-range entries are refused; one Undo restores the defaults.
    for (id, refused) in [
        (3, PageSettings { scaling: Some(PageScaling::AdjustTo(401)), ..Default::default() }),
        (4, PageSettings { margins: Some(PageMargins { top: -1.0, ..PageMargins::NORMAL }), ..Default::default() }),
        (5, PageSettings { print_titles: Some("B2:C3".into()), ..Default::default() }),
        (6, PageSettings { row_breaks: Some(vec![1]), ..Default::default() }),
        (7, PageSettings { column_breaks: Some(vec![16_385]), ..Default::default() }),
    ] {
        assert!(operator.commit(revised(id, stamp(&operator), ModelChange::PageSetup { sheet, settings: Box::new(refused) })).is_err());
    }
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, request), defaults);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_whole_validation_rule_round_trips_enforces_its_limits_and_clears() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let selected = Area(key(2, 2), key(4, 2));
    let request = query::ValidationRuleFor { selected };
    let stamp = |operator: &dyn WorkbookPort| operator.ask(request.request(), BUDGET).unwrap().stamp;
    assert_eq!(ask(&operator, request.clone()), ValidationRule::default(), "cells with no rule allow any value");
    let rule = ValidationRule {
        allow: ValidationAllow::WholeNumber,
        operator: ValidationOperator::Between,
        first: "1".into(),
        second: "10".into(),
        ignore_blank: false,
        input_title: "Quantity".into(),
        input_message: "From 1 to 10".into(),
        error_style: ValidationAlert::Stop,
        error_title: "Out of range".into(),
        error_message: "Enter a whole number from 1 to 10.".into(),
        ..ValidationRule::default()
    };
    let edit = revised(1, stamp(&operator), ModelChange::SetValidationRule { selected, rule: Box::new(rule.clone()) });
    let preview = operator.preview(&edit, PreviewDepth::WritesOnly).unwrap();
    assert!(preview.properties.contains(&ModelPropertyDiff::Scope {
        source: SourceRef::Sheet(sheet),
        property: ModelProperty::DataValidation,
    }), "{preview:?}");
    operator.commit(edit).unwrap();
    assert_eq!(ask(&operator, request.clone()), rule);
    // The rule is enforced on entry: Stop refuses, a value in range is taken.
    assert!(matches!(operator.commit(batch(2, vec![enter(key(2, 2), "11")])), Err(Refusal::Validation { .. })));
    assert!(matches!(operator.commit(batch(3, vec![enter(key(3, 2), "2.5")])), Err(Refusal::Validation { .. })));
    operator.commit(batch(4, vec![enter(key(2, 2), "7")])).unwrap();
    // The same rule again is no edit.
    let before = stamp(&operator);
    operator.commit(revised(5, before, ModelChange::SetValidationRule { selected, rule: Box::new(rule.clone()) })).unwrap();
    assert_eq!(stamp(&operator).model, before.model);
    // A list with a formula source, a custom formula, and the file round trip.
    let list = ValidationRule {
        allow: ValidationAllow::List,
        first: "Red,Green".into(),
        in_cell_dropdown: false,
        error_style: ValidationAlert::Warning,
        ..ValidationRule::default()
    };
    operator.commit(revised(6, stamp(&operator), ModelChange::SetValidationRule { selected, rule: Box::new(list.clone()) })).unwrap();
    assert_eq!(ask(&operator, request.clone()), list);
    assert_eq!(ask(&operator, query::ValidationFor { selected }), ValidationSettings::List { source: "Red,Green".into() });
    // A rule that warns says so before the entry, which it then lets in.
    let warned = |text: &str| operator.preview(&batch(60, vec![enter(key(2, 2), text)]), PreviewDepth::WritesOnly).unwrap();
    assert!(warned("Blue").refusal.is_none() && warned("Blue").warnings.len() == 1, "{:?}", warned("Blue").warnings);
    assert!(warned("Red").warnings.is_empty());
    // Also beside another entry, with which it is judged.
    let both = operator.preview(&batch(61, vec![enter(key(2, 2), "Blue"), enter(key(9, 9), "1")]), PreviewDepth::WritesOnly).unwrap();
    assert!(both.refusal.is_none() && both.warnings.len() == 1, "{:?}", both.warnings);
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (reopened, _) = object_fixture(&bytes);
    assert_eq!(ask(&port(&reopened), request.clone()), list);
    let custom = ValidationRule { allow: ValidationAllow::Custom, first: "=LEN(B2)<5".into(), ..ValidationRule::default() };
    operator.commit(revised(7, stamp(&operator), ModelChange::SetValidationRule { selected, rule: Box::new(custom.clone()) })).unwrap();
    assert_eq!(ask(&operator, request.clone()), custom);
    // A function newer than Excel 2007 and `A1#` are kept as a file spells them, and shown as they were written.
    for (id, allow, first, filed) in [
        (8, ValidationAllow::Custom, "=LET(q,B2,q<5)", "_xlfn.LET(_xlpm.q,B2,_xlpm.q<5)"),
        (9, ValidationAllow::List, "=F1#", "_xlfn.ANCHORARRAY(F1)"),
        (10, ValidationAllow::Custom, "=LEN(B2)<5", "LEN(B2)<5"),
    ] {
        let rule = ValidationRule { allow, first: first.into(), ..ValidationRule::default() };
        operator.commit(revised(id, stamp(&operator), ModelChange::SetValidationRule { selected, rule: Box::new(rule.clone()) })).unwrap();
        assert_eq!(ask(&operator, request.clone()), rule);
        let held = host.with_session(SelectionCause::History, |session| {
            session.host().model().definitions().all_validations().flat_map(|(_, rules)| rules).next().unwrap().formula1.clone()
        });
        assert_eq!(held.as_deref(), Some(filed));
    }
    // What a rule lacks is refused with Excel's text; a partly selected rule is not edited.
    for (id, lacking, text) in [
        (11, ValidationRule { allow: ValidationAllow::List, ..ValidationRule::default() }, "You must enter a Source."),
        (12, ValidationRule { allow: ValidationAllow::Decimal, first: "1".into(), ..ValidationRule::default() }, "You must enter both a Maximum and Minimum."),
        (13, ValidationRule { allow: ValidationAllow::TextLength, operator: ValidationOperator::LessThan, ..ValidationRule::default() }, "You must enter a Value."),
    ] {
        let refused = operator.commit(revised(id, stamp(&operator), ModelChange::SetValidationRule { selected, rule: Box::new(lacking) }));
        assert_eq!(refused, Err(Refusal::Invalid { reason: text.into() }));
    }
    let part = Area(key(2, 2), key(2, 2));
    assert!(matches!(
        operator.commit(revised(14, stamp(&operator), ModelChange::SetValidationRule { selected: part, rule: Box::new(list) })),
        Err(Refusal::NotModelled { .. })
    ));
    // Any value with no messages removes the rule; Undo brings it back.
    operator.commit(revised(15, stamp(&operator), ModelChange::SetValidationRule { selected, rule: Box::default() })).unwrap();
    assert_eq!(ask(&operator, request.clone()), ValidationRule::default());
    operator.commit(batch(16, vec![enter(key(3, 2), "anything")])).unwrap();
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, request), custom);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn conditional_fill_reaches_blank_cells_and_refreshes_when_a_distant_input_changes() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let (a1, a2, a3, threshold) = (at(1, 1), at(2, 1), at(3, 1), at(100, 4));
    operator.commit(batch(1, vec![enter(a1, "8"), enter(a2, "3"), enter(threshold, "5")])).unwrap();
    let source = Area(a1, a3);
    let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    // Leave A3 entirely empty. Only its conditional format makes it visible.
    operator.commit(format_cells(2, stamp, vec![Area(a1, a2)], CellFormatting {
        fill_color: Some(FormatColor::Rgb([255, 204, 102])),
        font_color: Some(FormatColor::Rgb([17, 34, 102])),
        ..Default::default()
    })).unwrap();
    let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(3, stamp, ModelChange::AddConditionalRule {
        sheet,
        rule: Box::new(NewConditionalRule {
            areas: vec![source],
            test: ConditionalTest::Formula("=OR(A1>$D$100,ISBLANK(A1))".into()),
            fill_rgb: Some("FFC7CE".into()),
            look: Default::default(),
            stop_if_true: false,
        }),
    })).unwrap();

    let cells = query::Cells { interest: Interest::Area(source) };
    let colors = |window: CellWindow| {
        window.cells.into_iter().map(|cell| (cell.at, cell.conditional_fill)).collect::<Vec<_>>()
    };
    let pink = Some([255, 199, 206]);
    assert_eq!(colors(ask(&operator, cells.clone())), [(a1, pink), (a2, None), (a3, pink)]);

    let visible = || ask(&operator, cells.clone()).cells.into_iter().map(|cell| {
        if cell.at != a3 {
            assert_eq!(cell.font_color, Some([17, 34, 102]));
        }
        cell.display_fill()
    }).collect::<Vec<_>>();
    let amber = Some([255, 204, 102]);
    assert_eq!(visible(), [pink, amber, pink]);

    let watch = operator.watch(cells.request(), BUDGET).unwrap();
    assert!(operator.next_frame().unwrap().is_some());
    operator.commit(batch(4, vec![enter(threshold, "10")])).unwrap();
    let changed = operator.next_frame().unwrap().expect("conditional fills must refresh the watched window");
    assert!(changed.updates.iter().any(|update| matches!(update, Update::Ready { watch: changed_id, .. }
        | Update::Tiles { watch: changed_id, .. } if *changed_id == watch)));
    assert_eq!(visible(), [amber, amber, pink]);
    assert_eq!(colors(ask(&operator, cells)), [(a1, None), (a2, None), (a3, pink)]);
}

/// Excel's New Formatting Rule types other than a formula and a cell value, with a whole format, saved and opened again.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_new_rule_of_each_type_dresses_its_cells_and_survives_a_save() {
    use calc_skin::{BorderLine, CellBorder, ConditionalLook, EdgeStroke};
    let look = ConditionalLook {
        font_rgb: Some([0x9C, 0, 6]),
        bold: Some(true),
        italic: Some(false),
        underline: Some(UnderlineStyle::Double),
        strikethrough: true,
        number_format: Some("0.00".into()),
        outline: Some(EdgeStroke { line: BorderLine::Dotted, color: FormatColor::Rgb([0, 0, 255]) }),
    };
    // A1:A6 hold 1, 2, 2, 3, 4, 12: the average is 4 and one standard deviation reaches 7.7.
    for (test, dressed) in [
        (ConditionalTest::Ranked { bottom: false, count: 2, percent: false }, vec![5, 6]),
        (ConditionalTest::Ranked { bottom: true, count: 50, percent: true }, vec![1, 2, 3]),
        (ConditionalTest::Average { below: false, or_equal: false, deviations: 0 }, vec![6]),
        (ConditionalTest::Average { below: false, or_equal: true, deviations: 0 }, vec![5, 6]),
        (ConditionalTest::Average { below: true, or_equal: false, deviations: 0 }, vec![1, 2, 3, 4]),
        (ConditionalTest::Average { below: false, or_equal: false, deviations: 1 }, vec![6]),
        (ConditionalTest::Average { below: true, or_equal: false, deviations: 1 }, vec![]),
        (ConditionalTest::Repeated { unique: false }, vec![2, 3]),
        (ConditionalTest::Repeated { unique: true }, vec![1, 4, 5, 6]),
        (ConditionalTest::Contains("2".into()), vec![2, 3, 6]),
        (ConditionalTest::Contains("a \"<".into()), vec![]),
        (ConditionalTest::Dates(DatePeriod::LastMonth), vec![]),
    ] {
        let (host, sheet) = localized_workbook();
        let operator = port(&host);
        let at = |row| Key(sheet.0, sheet.1, row, 1);
        operator.commit(batch(1, ["1", "2", "2", "3", "4", "12"].iter().zip(1..)
            .map(|(value, row)| enter(at(row), value)).collect())).unwrap();
        let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        let add = |look: &ConditionalLook, id| operator.commit(revised(id, stamp, ModelChange::AddConditionalRule {
            sheet,
            rule: Box::new(NewConditionalRule {
                areas: vec![Area(at(1), at(6))],
                test: test.clone(),
                fill_rgb: None,
                look: look.clone(),
                stop_if_true: false,
            }),
        }));
        let heavy = ConditionalLook {
            outline: Some(EdgeStroke { line: BorderLine::Thick, color: FormatColor::Automatic }), ..look.clone()
        };
        assert!(matches!(add(&heavy, 2), Err(Refusal::Invalid { .. })));
        add(&look, 3).unwrap();

        let check = |host: &SkinHost, sheet: Sheet| {
            let area = Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 6, 1));
            let mut found = Vec::new();
            for cell in ask(&port(host), query::Cells { interest: Interest::Area(area) }).cells {
                let blue = Some(CellBorder::Line { line: BorderLine::Dotted, rgb: Some([0, 0, 255]) });
                if cell.font_color == Some([0x9C, 0, 6]) {
                    found.push(cell.at.2);
                    let font = cell.font_effects;
                    assert!(font.bold && !font.italic && font.strikethrough && font.underline == Some(UnderlineStyle::Double));
                    assert!(cell.text.ends_with(".00"), "{}", cell.text);
                    assert_eq!([cell.borders.top, cell.borders.right, cell.borders.bottom, cell.borders.left], [blue; 4]);
                } else {
                    assert_eq!((cell.font_effects, cell.borders.is_empty()), (Default::default(), true));
                }
            }
            assert_eq!(found, dressed, "{test:?}");
        };
        check(&host, sheet);
        let saved = host.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        });
        let (opened, sheet) = fixture_with(
            &saved, HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() });
        check(&opened, sheet);
    }
}

/// The same scale, bar and icons as columns F, G and H of Excel's workbook, made here, look as they do there.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn new_scales_bars_and_icons_match_the_ones_in_an_excel_workbook() {
    use calc_skin::ScaleValue;
    let (host, sheet) = object_fixture(include_bytes!("../../calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx"));
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let values = ["4", "9", "1", "7", "3", "10", "6", "2", "8", "5"];
    operator.commit(batch(1, (20..23).flat_map(|column| values.iter().zip(1..)
        .map(move |(value, row)| (row, column, *value))).map(|(row, column, value)| enter(at(row, column), value)).collect())).unwrap();
    for (id, column, test) in [
        (2, 20, ConditionalTest::ColorScale { points: vec![
            (ScaleValue::Lowest, [0xFF, 0x71, 0x28]), (ScaleValue::Highest, [0xFF, 0xEF, 0x9C]),
        ] }),
        (3, 21, ConditionalTest::DataBar {
            low: ScaleValue::Lowest, high: ScaleValue::Highest, rgb: [0x63, 0x8E, 0xC6], bar_only: false, fill: None,
        }),
        (4, 22, ConditionalTest::IconSet { set: "3Arrows".into(), reverse: false, icon_only: false }),
    ] {
        let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, ModelChange::AddConditionalRule {
            sheet,
            rule: Box::new(NewConditionalRule {
                areas: vec![Area(at(1, column), at(10, column))],
                test, fill_rgb: None, look: Default::default(), stop_if_true: false,
            }),
        })).unwrap();
    }
    let looks = |column| {
        let area = Area(at(1, column), at(10, column));
        ask(&operator, query::Cells { interest: Interest::Area(area) }).cells.into_iter()
            .map(|cell| (cell.display_fill(), cell.mark)).collect::<Vec<_>>()
    };
    for (ours, excels) in [(20, 6), (21, 7), (22, 8)] {
        assert_eq!(looks(ours), looks(excels));
    }
}

/// A new data bar starts at zero when its end is automatic and at the lowest value when that is asked for, also after
/// saving and opening. Only a bar with a fill has automatic ends.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_q4i5y__a_data_bar_starts_at_zero_or_at_the_lowest_value() {
    let (host, sheet) = object_fixture(&calc_host::blank_package());
    let operator = port(&host);
    operator.commit(batch(1, (1..=2).flat_map(|column| (1..=3).map(move |row| (row, column)))
        .map(|(row, column)| enter(Key(sheet.0, sheet.1, row, column), &row.to_string())).collect())).unwrap();
    let add = |id, column, low, fill| {
        let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, ModelChange::AddConditionalRule {
            sheet,
            rule: Box::new(NewConditionalRule {
                areas: vec![Area(Key(sheet.0, sheet.1, 1, column), Key(sheet.0, sheet.1, 3, column))],
                test: ConditionalTest::DataBar { low, high: ScaleValue::Highest, rgb: [1, 2, 3], bar_only: false, fill },
                fill_rgb: None, look: Default::default(), stop_if_true: false,
            }),
        }))
    };
    let solid = Some(calc_skin::BarFill::Solid);
    add(2, 1, ScaleValue::Automatic, solid).unwrap();
    add(3, 2, ScaleValue::Lowest, solid).unwrap();
    assert!(add(4, 3, ScaleValue::Automatic, None).is_err());
    let lengths = |host: &SkinHost, sheet: Sheet| [1, 2].map(|column| {
        let area = Area(Key(sheet.0, sheet.1, 1, column), Key(sheet.0, sheet.1, 3, column));
        ask(&port(host), query::Cells { interest: Interest::Area(area) }).cells.into_iter()
            .map(|cell| (cell.mark.unwrap().bar.unwrap().fraction * 100.).round()).collect::<Vec<_>>()
    });
    let expected = [vec![33., 67., 100.], vec![0., 50., 100.]];
    assert_eq!(lengths(&host, sheet), expected);
    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let (reopened, sheet) = object_fixture(&saved);
    assert_eq!(lengths(&reopened, sheet), expected);
}

/// Stars, triangles and boxes show the same icons after saving and opening, and the opened rules can be changed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_q4i5y__the_icon_sets_of_excel_2010_survive_saving() {
    let (mut host, mut sheet) = object_fixture(&calc_host::blank_package());
    let sets = [(1, "3Stars", 3), (2, "3Triangles", 3), (3, "5Boxes", 5)];
    port(&host).commit(batch(1, (1..=3).flat_map(|column| (1..=5).map(move |row| (row, column)))
        .map(|(row, column)| enter(Key(sheet.0, sheet.1, row, column), &row.to_string())).collect())).unwrap();
    let add = |host: &SkinHost, id, column, sheet: Sheet, set: &str| {
        let operator = port(host);
        let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, ModelChange::AddConditionalRule {
            sheet,
            rule: Box::new(NewConditionalRule {
                areas: vec![Area(Key(sheet.0, sheet.1, 1, column), Key(sheet.0, sheet.1, 5, column))],
                test: ConditionalTest::IconSet { set: set.into(), reverse: false, icon_only: false },
                fill_rgb: None, look: Default::default(), stop_if_true: false,
            }),
        })).unwrap();
    };
    for (column, set, _) in sets {
        add(&host, 10 + u64::from(column), column, sheet, set);
    }
    for column in [4, 5] {
        for (column, set, count) in sets {
            let area = Area(Key(sheet.0, sheet.1, 1, column), Key(sheet.0, sheet.1, 5, column));
            let icons: Vec<_> = ask(&port(&host), query::Cells { interest: Interest::Area(area) }).cells.into_iter()
                .map(|cell| cell.mark.unwrap().icon.unwrap()).collect();
            assert!(icons.iter().all(|icon| icon.set == set), "{icons:?}");
            assert_eq!(icons.iter().map(|icon| icon.index).collect::<std::collections::BTreeSet<_>>().len(), count);
        }
        let saved = host.with_session(SelectionCause::Open, |session| {
            assert!(session.host().sheet_review(session.host().sheets()[0].id()).unsupported.is_empty());
            let mut bytes = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        });
        (host, sheet) = object_fixture(&saved);
        // An opened file's rules are written again when another one joins them.
        add(&host, 20 + u64::from(column), column, sheet, "3Stars");
    }

    // A filter by one of these icons hides the other rows, and is still that filter after saving and opening.
    let operator = port(&host);
    let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(30, stamp, ModelChange::FilterByCell {
        at: Key(sheet.0, sheet.1, 5, 1), by: calc_skin::CellFilter::Icon,
    })).unwrap();
    let filter = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        let sheet = session.host().sheets()[0].id();
        (session.host().model().definitions().auto_filter(sheet).cloned().unwrap(), bytes)
    });
    let (before, saved) = filter(&host);
    assert_eq!(before.filtered_rows.iter().copied().collect::<Vec<_>>(), [2, 3]);
    let (reopened, sheet) = object_fixture(&saved);
    let (after, _) = filter(&reopened);
    assert!(!after.unsupported);
    assert_eq!((&after.columns, &after.filtered_rows), (&before.columns, &before.filtered_rows));
    let operator = port(&reopened);
    let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(31, stamp, ModelChange::FilterByCell {
        at: Key(sheet.0, sheet.1, 4, 2), by: calc_skin::CellFilter::Icon,
    })).unwrap();
}

/// Each choice of the Data Bars and Color Scales galleries looks as the rule Excel saved for it, also below zero and
/// after saving and opening.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__data_bars_and_color_scales_look_as_the_ones_excel_saved() {
    use calc_skin::{BarFill, COLOR_SCALES, DATA_BARS, ScaleValue};
    let (host, bars) = object_fixture(include_bytes!("../../../docs/research/home-menus-2026-12-22/data-bars-and-color-scales.xlsx"));
    let sheets = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        session.host().sheets().iter().map(|sheet| Sheet::of(sheet.id())).collect::<Vec<_>>()
    });
    let scales = sheets(&host)[1];
    let operator = port(&host);
    let tests = [BarFill::Gradient, BarFill::Solid].into_iter().flat_map(|fill| DATA_BARS.iter().map(move |(_, rgb)| {
        (bars, ConditionalTest::DataBar {
            low: ScaleValue::Automatic, high: ScaleValue::Automatic, rgb: *rgb, bar_only: false, fill: Some(fill),
        })
    })).chain(COLOR_SCALES.iter().map(|(_, colors)| {
        let at = if colors.len() == 3 { vec![ScaleValue::Lowest, ScaleValue::Percentile(50.0), ScaleValue::Highest] }
            else { vec![ScaleValue::Lowest, ScaleValue::Highest] };
        (scales, ConditionalTest::ColorScale { points: at.into_iter().zip(colors.iter().copied()).collect() })
    }));
    let mut id = 1;
    for sheet in [bars, scales] {
        let values = ["4", "-9", "1", "7", "-3", "10", "6", "0", "8", "5"];
        operator.commit(batch(id, (1..=12).chain(21..=32).flat_map(|column| values.iter().zip(1..)
            .map(move |(value, row)| enter(Key(sheet.0, sheet.1, row, column), value))).collect())).unwrap();
        id += 1;
    }
    for (index, (sheet, test)) in tests.enumerate() {
        let column = 21 + index as u32 % 12;
        let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, ModelChange::AddConditionalRule {
            sheet,
            rule: Box::new(NewConditionalRule {
                areas: vec![Area(Key(sheet.0, sheet.1, 1, column), Key(sheet.0, sheet.1, 10, column))],
                test, fill_rgb: None, look: Default::default(), stop_if_true: false,
            }),
        })).unwrap();
        id += 1;
    }
    let check = |host: &SkinHost| for sheet in &sheets(host)[..2] {
        let looks = |column| {
            let area = Area(Key(sheet.0, sheet.1, 1, column), Key(sheet.0, sheet.1, 10, column));
            ask(&port(host), query::Cells { interest: Interest::Area(area) }).cells.into_iter()
                .map(|cell| (cell.display_fill(), cell.mark)).collect::<Vec<_>>()
        };
        for column in 1..=12 {
            let excels = looks(column);
            assert_eq!(excels.len(), 10);
            assert!(excels.iter().all(|(fill, mark)| fill.is_some() || mark.is_some()));
            assert_eq!(looks(column + 20), excels, "column {column}");
        }
    };
    check(&host);
    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    check(&object_fixture(&saved).0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__hidden_headings_are_told_and_saved() {
    let (host, sheet) = localized_workbook();
    let hidden = |host: &SkinHost, sheet: Sheet| {
        ask(&port(host), query::Geometry { sheet }).hide_headings
    };
    assert!(!hidden(&host, sheet));
    let workbook = port(&host).ask(query::Summary.request(), BUDGET).unwrap().stamp.workbook;
    port(&host).run(Operation::ToggleHeadings { workbook, sheet }).unwrap();
    assert!(hidden(&host, sheet));
    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let (opened, sheet) = object_fixture(&saved);
    assert!(hidden(&opened, sheet));
}

/// Manual calculation leaves the total as it was until Automatic comes back, and the file keeps the choice.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__calculation_options_are_told_followed_and_saved() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let mode = |host: &SkinHost| ask(&port(host), query::Summary).calculation;
    let total = || ask(&operator, query::Cells { interest: Interest::Area(Area(at(2), at(2))) }).cells.remove(0).text;
    assert_eq!(mode(&host), Some(calc_skin::CalculationMode::Automatic));
    operator.commit(batch(1, vec![enter(at(1), "3"), enter(at(2), "=A1*2")])).unwrap();
    for (id, chosen, entry, shown) in [
        (2, calc_skin::CalculationMode::Manual, "4", "6"),
        (3, calc_skin::CalculationMode::ExceptTables, "5", "10"),
        (4, calc_skin::CalculationMode::Manual, "6", "10"),
    ] {
        operator.run(Operation::SetCalculation(chosen)).unwrap();
        assert_eq!(mode(&host), Some(chosen));
        operator.commit(batch(id, vec![enter(at(1), entry)])).unwrap();
        assert_eq!(total(), shown, "{chosen:?}");
    }
    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    assert_eq!(mode(&object_fixture(&saved).0), Some(calc_skin::CalculationMode::Manual));
    operator.run(Operation::SetCalculation(calc_skin::CalculationMode::Automatic)).unwrap();
    assert_eq!(total(), "12");
}

/// The processor is chosen for the application: a page's workbook is calculated again, manual calculation or not, and
/// no file is changed by it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_vnkxi__the_processor_is_chosen_and_the_formulas_follow() {
    use calc_skin::Processor::{Amd, Intel, This};
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let facts = || ask(&port(&host), query::Summary).processor.unwrap();
    // LN of this number has another last bit on AMD's processors than on Intel's.
    let differs = || ask(&operator, query::Cells { interest: Interest::Area(Area(at(2), at(2))) }).cells.remove(0).text;
    let first = facts();
    let apple = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    assert_eq!(first.in_use, if first.this_available { This } else if apple { Intel } else { Amd });
    assert_eq!(first.default, Some(first.in_use));
    operator.run(Operation::SetCalculation(calc_skin::CalculationMode::Manual)).unwrap();
    let cells = vec![
        enter(at(1), "=14971650289+519538/2^19"),
        enter(at(2), "=MOD((LN(A1)-23)*2^48,1000)"),
    ];
    operator.commit(batch(1, cells)).unwrap();
    let model = operator.run(Operation::SetProcessor(Intel)).unwrap().model;
    assert_eq!(facts().in_use, Intel);
    let intel = differs();
    let after = operator.run(Operation::SetProcessor(Amd)).unwrap();
    assert_eq!((facts().in_use, after.model), (Amd, model));
    assert_ne!(differs(), intel);
    match operator.run(Operation::SetProcessor(This)) {
        Ok(_) => assert_eq!(facts(), first),
        Err(_) => assert!(!first.this_available && facts().in_use == Amd),
    }
}

/// The version of Excel is chosen for the application in the same way: DATE(10000,0,31) is a date up to 2609.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_excel_version_is_chosen_and_the_formulas_follow() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let facts = || ask(&port(&host), query::Summary).excel_version.unwrap();
    let shown = || ask(&operator, query::Cells { interest: Interest::Area(Area(at, at)) }).cells.remove(0).text;
    let newest = facts().known[0];
    assert_eq!(facts().in_use, newest);
    operator.run(Operation::SetCalculation(calc_skin::CalculationMode::Manual)).unwrap();
    operator.commit(batch(1, vec![enter(at, "=N(DATE(10000,0,31))")])).unwrap();
    assert_eq!(shown(), "#NUM!");
    let model = operator.run(Operation::SetExcelVersion(2609)).unwrap().model;
    assert_eq!((facts().in_use, shown().as_str()), (2609, "2958465"));
    assert!(matches!(operator.run(Operation::SetExcelVersion(1)), Err(Refusal::Excel { .. })));
    let after = operator.run(Operation::SetExcelVersion(newest)).unwrap();
    assert_eq!((after.model, shown().as_str()), (model, "#NUM!"));
}

/// An opened rule's format is edited in one part, and the rest stays as the file has it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn editing_one_part_of_a_rules_format_keeps_the_others_and_its_neighbours() {
    let (host, sheet) = fixture_with(
        include_bytes!("../../calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx"),
        HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() },
    );
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let rules = || ask(&operator, query::ConditionalRulesOf { sheet });
    // J1:J10 has a theme colour with a tint, and its condition takes no formula.
    let rule = rules().into_iter().find(|rule| rule.areas == [Area(at(1, 10), at(10, 10))]).unwrap();
    assert!(rule.formulas.is_empty());
    let stored = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let styles = session.host().styles().clone();
        let id = calc_host::conditional_rule(
            &session.host().model().definitions().conditional_rules(sheet.id())[rule.source_index as usize]).unwrap().dxf;
        styles.differential_formats[id.unwrap() as usize].clone()
    });
    let before = stored(&host);
    assert!(before.fill.as_ref().unwrap().bg_color.as_ref().unwrap().theme.is_some());
    let others = |rules: Vec<calc_skin::ConditionalRuleSummary>| rules.into_iter()
        .filter(|other| other.source_index != rule.source_index).collect::<Vec<_>>();
    let untouched = others(rules());

    let mut format = rule.format.clone();
    assert_eq!(format.fill_rgb.as_deref(), Some("83CCEB"));
    format.look.bold = Some(true);
    format.look.italic = Some(false);
    let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp, ModelChange::EditConditionalRule {
        sheet,
        edit: Box::new(calc_skin::ConditionalRuleEdit {
            source_index: rule.source_index,
            applies_to: "J1:J10".into(),
            formulas: Vec::new(),
            stop_if_true: rule.stop_if_true,
            format: Some(Box::new(format)),
        }),
    })).unwrap();
    let after = stored(&host);
    assert_eq!(after.fill, before.fill, "the theme colour stays a theme colour");
    assert!(after.font.unwrap().bold);
    assert_eq!(others(rules()), untouched);
    let area = Area(at(2, 10), at(2, 10));
    let cell = ask(&operator, query::Cells { interest: Interest::Area(area) }).cells.remove(0);
    assert_eq!((cell.display_fill(), cell.font_effects.bold), (Some([0x83, 0xCC, 0xEB]), true));
}

/// A color chosen from the theme's palette draws as its swatch, stays a theme color in the file, also on a
/// border.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__a_theme_color_fills_a_cell_and_colors_its_text() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    operator.commit(batch(1, vec![enter(at, "kiwi")])).unwrap();
    let rows = ask(&operator, query::PaletteOf {}).rows;
    let chosen = |row: usize, column: usize| {
        let swatch = &rows[row][column];
        let PaletteColor::Theme { index, tint } = swatch.color else { panic!("a theme color") };
        let [_, red, green, blue] = u32::from_str_radix(&swatch.rgb, 16).unwrap().to_be_bytes();
        (FormatColor::Theme { index, tint }, Some([red, green, blue]))
    };
    let looks = |host: &SkinHost, at: Key| {
        let cell = ask(&port(host), query::Cells { interest: Interest::Area(Area(at, at)) }).cells.remove(0);
        (cell.solid_fill, cell.font_color)
    };
    // Accent 1, Lighter 60% on Accent 5, Darker 50%; then the plain Accent 2 leaves no tint behind.
    for (id, fill, font) in [(2, (2, 4), (5, 8)), (3, (0, 5), (0, 5))] {
        let ((fill, fills), (font, colors)) = (chosen(fill.0, fill.1), chosen(font.0, font.1));
        operator.commit(format_cells(id, stamp(), vec![Area(at, at)], CellFormatting {
            fill_color: Some(fill), font_color: Some(font), ..Default::default()
        })).unwrap();
        assert_eq!(looks(&host, at), (fills, colors));
        let saved = host.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        });
        let (opened, sheet) = fixture_with(&saved, HostOptions::default());
        assert_eq!(looks(&opened, Key(sheet.0, sheet.1, 1, 1)), (fills, colors));
        let theme = opened.with_session(SelectionCause::Open, |session| {
            session.host().styles().fills.iter().filter_map(|fill| fill.fg_color.as_ref()?.theme.clone()).collect::<Vec<_>>()
        });
        assert!(!theme.is_empty(), "the file keeps the theme color");
    }
    let line = |tint| CellFormatting {
        borders: RangeBorders {
            left: Some(EdgeStroke { line: BorderLine::Thin, color: FormatColor::Theme { index: 4, tint } }),
            ..Default::default()
        },
        ..Default::default()
    };
    let (tinted, _) = chosen(2, 4);
    let FormatColor::Theme { tint, .. } = tinted else { panic!("a theme color") };
    for (id, tint) in [(4, 0), (5, tint)] {
        operator.commit(format_cells(id, stamp(), vec![Area(at, at)], line(tint))).unwrap();
        let left = host.with_session(SelectionCause::Open, |session| {
            session.host().styles().borders.iter().filter_map(|border| border.left.as_ref()?.color.clone()).next_back()
        }).expect("a border color");
        assert_eq!((left.theme.as_deref(), left.tint.is_some()), (Some("4"), tint != 0));
    }
}

/// Each entry of the Clear menu takes only its own part of A1, leaves A2 as it is, and is one Undo.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__clear_takes_what_it_names_from_the_selected_cells_only() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    let both = Area(at(1, 1), at(2, 1));
    operator.commit(batch(1, vec![enter(at(1, 1), "kiwi"), enter(at(2, 1), "kiwi")])).unwrap();
    // The format covers the whole column, as a click on its heading selects it.
    operator.commit(format_cells(2, stamp(), vec![Area(at(1, 1), at(1_048_576, 1))], CellFormatting {
        fill_color: Some(FormatColor::Rgb([255, 204, 102])),
        ..Default::default()
    })).unwrap();
    operator.commit(revised(3, stamp(), ModelChange::AddConditionalRule {
        sheet,
        rule: Box::new(NewConditionalRule {
            areas: vec![both],
            test: ConditionalTest::Contains("WI".into()),
            fill_rgb: Some("FFC7CE".into()),
            look: Default::default(),
            stop_if_true: false,
        }),
    })).unwrap();
    for (id, row) in [(4, 1), (6, 2)] {
        operator.commit(revised(id, stamp(), ModelChange::SetCellHyperlink {
            at: at(row, 1), target: HyperlinkTarget::Internal("B9".into()), display: None, tooltip: None,
        })).unwrap();
        operator.commit(revised(id + 1, stamp(), ModelChange::ReviewCell {
            at: at(row, 1), change: ReviewChange::NewNote { author: "Lee".into(), text: "First".into(), shown: false },
        })).unwrap();
    }
    // Text, fill, conditional fill, link and note of a cell.
    let parts = |row| {
        let cell = ask(&operator, query::Cells { interest: Interest::Area(both) }).cells.into_iter()
            .find(|cell| cell.at == at(row, 1));
        cell.map_or([false; 5], |cell| [
            !cell.text.is_empty(), cell.solid_fill.is_some(), cell.conditional_fill.is_some(),
            cell.hyperlink.is_some(), cell.review.is_some(),
        ])
    };
    assert_eq!([parts(1), parts(2)], [[true; 5]; 2]);
    for (id, what, left) in [
        (10, ClearWhat::All, [false; 5]),
        (11, ClearWhat::Formats, [true, false, false, true, true]),
        (12, ClearWhat::Notes, [true, true, true, true, false]),
        (13, ClearWhat::Links, [true, true, true, false, true]),
        (14, ClearWhat::LinksAndFormats, [true, false, true, false, true]),
        (15, ClearWhat::ConditionalRules, [true, true, false, true, true]),
    ] {
        operator.commit(revised(id, stamp(), ModelChange::Clear { areas: vec![Area(at(1, 1), at(1, 1))], what })).unwrap();
        assert_eq!([parts(1), parts(2)], [left, [true; 5]], "{what:?}");
        operator.run(Operation::Undo).unwrap();
        assert_eq!([parts(1), parts(2)], [[true; 5]; 2], "Undo of {what:?}");
    }
    let column = Area(at(1, 1), at(1_048_576, 1));
    operator.commit(revised(20, stamp(), ModelChange::Clear { areas: vec![column], what: ClearWhat::Formats })).unwrap();
    assert_eq!([parts(1), parts(2)], [[true, false, false, true, true]; 2]);
    operator.commit(revised(21, stamp(), ModelChange::MergeAcross { areas: vec![Area(at(1, 1), at(1, 2))] })).unwrap();
    operator.commit(revised(22, stamp(), ModelChange::Clear { areas: vec![Area(at(1, 1), at(1, 2))], what: ClearWhat::All })).unwrap();
    assert_eq!([parts(1), parts(2)], [[false; 5], [true, false, false, true, true]]);
    let elsewhere = Area(Key(sheet.0, sheet.1 + 1, 1, 1), Key(sheet.0, sheet.1 + 1, 1, 1));
    assert!(operator.commit(revised(23, stamp(), ModelChange::Clear {
        areas: vec![Area(at(1, 1), at(1, 1)), elsewhere], what: ClearWhat::All,
    })).is_err());
}

/// Fill, font colour, bold, italic and text of A1:N10 as Excel's Range.DisplayFormat gave them, and the data bars
/// and icons of its picture (`dc_6yw/cf-excel.txt` and `cf-excel.pdf`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn conditional_formats_dress_the_cells_as_excel_shows_them() {
    let (host, sheet) = fixture_with(
        include_bytes!("../../calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx"),
        HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() },
    );
    let operator = port(&host);
    let area = Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 10, 14));
    let cells: std::collections::BTreeMap<_, _> = ask(&operator, query::Cells { interest: Interest::Area(area) }).cells.into_iter()
        .map(|cell| ((cell.at.2, cell.at.3), cell)).collect();
    let excel = include_str!("../../calc-host/tests/fixtures/dc_6yw/cf-excel.txt");
    let hex = |rgb: [u8; 3]| rgb.map(|channel| format!("{channel:02x}")).concat();
    let (mut compared, mut wrong) = (0, Vec::new());
    for line in excel.lines().filter(|line| !line.trim().is_empty()) {
        let parts: Vec<_> = line.split('\t').collect();
        let at = (parts[0][1..].parse::<u32>().unwrap(), u32::from(parts[0].as_bytes()[0] - b'A') + 1);
        let shown = cells.get(&at).map(|cell| {
            let flag = |on: bool| if on { "1" } else { "0" };
            [
                cell.display_fill().map_or("-".into(), |rgb| format!("#{}", hex(rgb))),
                format!("#{}", cell.font_color.map_or("000000".into(), hex)),
                flag(cell.font_effects.bold).into(), flag(cell.font_effects.italic).into(), cell.text.clone(),
            ]
        }).unwrap_or(["-".into(), "#000000".into(), "0".into(), "0".into(), String::new()]);
        compared += 1;
        if shown.iter().map(String::as_str).ne((1..6).map(|part| parts.get(part).copied().unwrap_or_default())) {
            wrong.push(format!("{line} | {shown:?}"));
        }
    }
    assert_eq!(compared, 140);
    assert!(wrong.is_empty(), "{wrong:#?}");

    let mark = |at| cells[&at].mark.as_deref().cloned();
    // G holds 4, 9, 1, 7, 3, 10, …: from nothing at the lowest value to the whole cell at the highest.
    let bar = |row| mark((row, 7)).and_then(|mark| mark.bar).unwrap();
    assert_eq!([bar(3).fraction, bar(6).fraction], [0., 1.]);
    assert!((bar(2).fraction - 8. / 9.).abs() < 1e-6);
    assert_eq!((bar(2).rgb, bar(2).gradient), ([0x63, 0x8E, 0xC6], true));
    let icon = |row| mark((row, 8)).and_then(|mark| mark.icon).map(|icon| (icon.set, icon.index)).unwrap();
    assert_eq!([icon(1), icon(2), icon(3)].map(|(set, index)| (set == "3Arrows", index)), [(true, 1), (true, 2), (true, 0)]);
    assert!(cells.values().all(|cell| cell.draws_text()));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_yqcp1__rows_are_filtered_by_an_icon_and_put_on_top_by_icon_or_color() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || {
        operator
            .ask(query::Summary.request(), BUDGET)
            .unwrap()
            .stamp
    };
    let next = std::cell::Cell::new(1);
    let commit = |change| {
        next.set(next.get() + 1);
        operator
            .commit(revised(next.get(), stamp(), change))
            .map(|_| ())
    };
    let entries = [
        ("Name", "Size"),
        ("a", "9"),
        ("b", "1"),
        ("c", "5"),
        ("d", "8"),
        ("e", "2"),
    ];
    operator
        .commit(batch(
            1,
            entries
                .iter()
                .zip(1..)
                .flat_map(|((name, size), row)| [enter(at(row, 1), name), enter(at(row, 2), size)])
                .collect(),
        ))
        .unwrap();
    let names = || {
        (2..=6)
            .map(|row| {
                query::Formula::decode(
                    operator
                        .ask(query::Formula { at: at(row, 1) }.request(), BUDGET)
                        .unwrap(),
                )
                .unwrap()
                .body
                .input
            })
            .collect::<String>()
    };
    let rule = |first, last, test, fill: Option<&str>| ModelChange::AddConditionalRule {
        sheet,
        rule: Box::new(calc_skin::NewConditionalRule {
            areas: vec![Area(at(first, 2), at(last, 2))],
            test,
            fill_rgb: fill.map(str::to_owned),
            stop_if_true: false,
            look: Default::default(),
        }),
    };
    commit(rule(
        2,
        6,
        ConditionalTest::IconSet {
            set: "3Arrows".into(),
            reverse: false,
            icon_only: false,
        },
        None,
    ))
    .unwrap();

    // c has the middle arrow alone; a and d the arrow up.
    commit(ModelChange::SortOnTop {
        selected: Area(at(4, 2), at(4, 2)),
        at: at(4, 2),
        by: CellFilter::Icon,
    })
    .unwrap();
    assert_eq!(names(), "cabde");
    commit(ModelChange::SortOnTop {
        selected: Area(at(2, 1), at(6, 2)),
        at: at(3, 2),
        by: CellFilter::Icon,
    })
    .unwrap();
    assert_eq!(names(), "adcbe");
    assert!(
        commit(ModelChange::SortOnTop {
            selected: Area(at(2, 1), at(6, 2)),
            at: at(3, 1),
            by: CellFilter::Icon
        })
        .is_err()
    );

    // A rule's own color counts as the cell's color.
    commit(rule(
        2,
        6,
        ConditionalTest::Ranked {
            bottom: true,
            count: 2,
            percent: false,
        },
        Some("FFC7CE"),
    ))
    .unwrap();
    commit(ModelChange::SortOnTop {
        selected: Area(at(6, 2), at(6, 2)),
        at: at(6, 2),
        by: CellFilter::Fill,
    })
    .unwrap();
    assert_eq!(names(), "beadc");

    commit(ModelChange::FilterByCell {
        at: at(4, 2),
        by: CellFilter::Icon,
    })
    .unwrap();
    let shown = |bytes: &[u8]| {
        let book = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        let filter = book
            .host()
            .model()
            .definitions()
            .auto_filter(sheet)
            .cloned()
            .unwrap();
        assert!(!filter.unsupported);
        (
            filter.filtered_rows.into_iter().collect::<Vec<_>>(),
            format!("{:?}", filter.columns),
        )
    };
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |session| {
        session
            .save(&calc_host::SavePolicy::default(), &mut bytes)
            .unwrap()
    });
    let (rows, criteria) = shown(&bytes);
    assert_eq!(rows, [2, 3, 6]);
    assert_eq!(criteria, r#"{2: Icon { set: "3Arrows", index: Some(2) }}"#);
}

/// Excel's answers are in dc-q4i5y: a bold first row over text stays, a plain one is sorted along.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_q4i5y__a_bold_first_row_stays_when_a_color_goes_on_top() {
    for (bold, order) in [(true, "hcab"), (false, "chab")] {
        let (host, sheet) = workbook();
        let operator = port(&host);
        let at = |row| Key(sheet.0, sheet.1, row, 1);
        let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        operator.commit(batch(1, (1..).zip(["h", "a", "b", "c"]).map(|(row, text)| enter(at(row), text)).collect())).unwrap();
        let fill = CellFormatting { fill_color: Some(FormatColor::Rgb([255, 255, 0])), ..Default::default() };
        operator.commit(format_cells(2, stamp(), vec![Area(at(4), at(4))], fill)).unwrap();
        let header = CellFormatting { bold: Some(bold), ..Default::default() };
        operator.commit(format_cells(3, stamp(), vec![Area(at(1), at(1))], header)).unwrap();
        operator.commit(revised(4, stamp(), ModelChange::SortOnTop {
            selected: Area(at(4), at(4)), at: at(4), by: CellFilter::Fill,
        })).unwrap();
        let shown: String = (1..=4).map(|row| {
            query::Formula::decode(operator.ask(query::Formula { at: at(row) }.request(), BUDGET).unwrap()).unwrap().body.input
        }).collect();
        assert_eq!(shown, order, "bold: {bold}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_yqcp1__the_fill_handle_continues_the_users_own_lists() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || {
        operator
            .ask(query::Summary.request(), BUDGET)
            .unwrap()
            .stamp
    };
    let entries = [
        (1, "North"),
        (2, "Mon"),
        (3, "South"),
        (4, "Mon"),
        (5, "north"),
        (6, "MON"),
        (7, "mOn"),
        (8, "mon"),
    ];
    operator
        .commit(batch(
            1,
            entries
                .iter()
                .map(|(row, text)| enter(at(*row, 1), text))
                .chain([enter(at(3, 2), "West"), enter(at(4, 2), "Late"), enter(at(8, 2), "Wed")])
                .collect(),
        ))
        .unwrap();
    let lists: Vec<Vec<String>> = [
        &["North", "South", "East", "West"][..],
        &["Mon", "Late", "Night"],
    ]
    .iter()
    .map(|list| list.iter().map(|word| (*word).to_owned()).collect())
    .collect();
    let mut id = 1;
    let mut fill =
        |row, seeds, lists: &[Vec<String>], choice: Option<calc_skin::FillHandleChoice>| {
            id += 1;
            let (from, to) = (
                Area(at(row, 1), at(row, seeds)),
                Area(at(row, seeds + 1), at(row, seeds + 3)),
            );
            let lists = lists.to_vec();
            operator
                .commit(revised(
                    id,
                    stamp(),
                    match choice {
                        Some(choice) => ModelChange::ExtendFillWithChoice {
                            from,
                            to,
                            choice,
                            lists,
                        },
                        None => ModelChange::ExtendFill {
                            from,
                            to,
                            invert_series: false,
                            lists,
                        },
                    },
                ))
                .unwrap();
            (1..=3)
                .map(|step| {
                    query::Formula::decode(
                        operator
                            .ask(
                                query::Formula {
                                    at: at(row, seeds + step),
                                }
                                .request(),
                                BUDGET,
                            )
                            .unwrap(),
                    )
                    .unwrap()
                    .body
                    .input
                })
                .collect::<Vec<_>>()
        };
    assert_eq!(fill(1, 1, &lists, None), ["South", "East", "West"]);
    assert_eq!(
        fill(2, 1, &lists, None),
        ["Tue", "Wed", "Thu"],
        "one seed: the built-in list is first"
    );
    assert_eq!(
        fill(3, 2, &lists, None),
        ["South", "West", "South"],
        "South and West are two apart"
    );
    assert_eq!(
        fill(4, 2, &lists, None),
        ["Night", "Mon", "Late"],
        "only the own list holds both seeds"
    );
    // The case follows the first seed, as Excel does with its own lists (dc-q4i5y).
    assert_eq!(fill(5, 1, &lists, None), ["south", "east", "west"]);
    assert_eq!(fill(6, 1, &[], None), ["TUE", "WED", "THU"]);
    assert_eq!(fill(7, 1, &[], None), ["tue", "wed", "thu"]);
    assert_eq!(fill(8, 2, &[], None), ["fri", "sun", "tue"]);
    assert_eq!(fill(1, 1, &[], None), ["North", "North", "North"]);
    assert_eq!(
        fill(1, 1, &lists, Some(calc_skin::FillHandleChoice::Copy)),
        ["North", "North", "North"]
    );
    assert_eq!(
        fill(
            1,
            1,
            &lists,
            Some(calc_skin::FillHandleChoice::WithoutFormatting)
        ),
        ["South", "East", "West"]
    );
}

/// The four date choices of the right-drag menu, and what tells the page that they apply.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fill_handle_menu_continues_dates_by_day_weekday_month_and_year() {
    use calc_skin::FillHandleChoice as C;
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    // 30 January 2026 is a Friday.
    let mut entries: Vec<_> = (1..=4).map(|row| enter(at(row, 1), "46052")).collect();
    entries.extend([enter(at(5, 1), "0.375"), enter(at(6, 1), "46052"), enter(at(7, 1), "=A2"), enter(at(8, 1), "Friday")]);
    operator.commit(batch(1, entries)).unwrap();
    let shown_as = |first, last, code: &str| ModelChange::FormatCells {
        areas: vec![Area(at(first, 1), at(last, 1))],
        format: Box::new(CellFormatting { number_format: Some(code.into()), ..Default::default() }),
    };
    operator.commit(revised(2, stamp(), shown_as(1, 8, "yyyy-mm-dd"))).unwrap();
    operator.commit(revised(3, stamp(), shown_as(5, 5, "h:mm"))).unwrap();
    operator.commit(revised(4, stamp(), shown_as(6, 6, "0.00"))).unwrap();
    let cells = |row, first, last| ask(&operator, query::Cells { interest: Interest::Area(Area(at(row, first), at(row, last))) }).cells;
    let dated = (1..=8).map(|row| cells(row, 1, 1)[0].entered_date).collect::<Vec<_>>();
    assert_eq!(dated, [true, true, true, true, false, false, false, false]);

    let wanted: [(C, [f64; 3]); 4] = [
        (C::Days, [46053.0, 46054.0, 46055.0]),
        (C::Weekdays, [46055.0, 46056.0, 46057.0]),
        (C::Months, [46081.0, 46111.0, 46142.0]),
        (C::Years, [46417.0, 46782.0, 47148.0]),
    ];
    for (row, (choice, days)) in (1..).zip(wanted) {
        operator
            .commit(revised(u64::from(row) + 4, stamp(), ModelChange::ExtendFillWithChoice {
                from: Area(at(row, 1), at(row, 1)),
                to: Area(at(row, 2), at(row, 4)),
                choice,
                lists: Vec::new(),
            }))
            .unwrap();
        let filled = cells(row, 2, 4);
        assert!(filled.iter().all(|cell| cell.entered_date), "{choice:?}");
        let filled = filled.into_iter().map(|cell| cell.shown.value).collect::<Vec<_>>();
        assert_eq!(filled, days.map(|day| RawValue::Number { bits: day.to_bits() }), "{choice:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fill_handle_uses_the_adjacent_seed_rectangle_and_undoes_once() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |column| Key(sheet.0, sheet.1, 2, column);
    let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    let from = Area(at(2), at(3));
    operator.commit(batch(1, vec![enter(at(2), "3"), enter(at(3), "5")])).unwrap();
    let original = stamp();
    assert!(matches!(
        operator.commit(revised(
            2,
            original,
            ModelChange::ExtendFill {
                from,
                to: Area(at(5), at(6)),
                invert_series: false,
                lists: Vec::new()
            }
        )),
        Err(Refusal::Invalid { .. })
    ));
    assert_eq!(stamp().model, original.model);

    let original_fill: ModelChange = serde_json::from_value(serde_json::json!({
        "ExtendFill": { "from": from, "to": Area(at(1), at(1)) },
    })).unwrap();
    operator.commit(revised(3, original, original_fill)).unwrap();
    let cells = || ask(&operator, query::Cells { interest: Interest::Area(Area(at(1), at(3))) })
        .cells.into_iter().map(|cell| (cell.at, cell.text)).collect::<Vec<_>>();
    assert_eq!(cells(), [(at(1), "1".into()), (at(2), "3".into()), (at(3), "5".into())]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(cells(), [(at(2), "3".into()), (at(3), "5".into())]);

    operator
        .commit(revised(
            4,
            stamp(),
            ModelChange::ExtendFill {
                from,
                to: Area(at(1), at(1)),
                invert_series: true,
                lists: Vec::new(),
            },
        ))
        .unwrap();
    assert_eq!(
        cells(),
        [
            (at(1), "5".into()),
            (at(2), "3".into()),
            (at(3), "5".into())
        ]
    );
    operator.run(Operation::Undo).unwrap();

    operator
        .commit(revised(
            5,
            stamp(),
            ModelChange::ExtendFill {
                from: Area(at(2), at(2)),
                to: Area(at(1), at(1)),
                invert_series: true,
                lists: Vec::new(),
            },
        ))
        .unwrap();
    assert_eq!(
        cells(),
        [
            (at(1), "2".into()),
            (at(2), "3".into()),
            (at(3), "5".into())
        ]
    );
    operator.run(Operation::Undo).unwrap();
    assert_eq!(cells(), [(at(2), "3".into()), (at(3), "5".into())]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fill_series_grows_across_a_row_and_stops_before_an_existing_cell() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    let at = |column| Key(sheet.0, sheet.1, 2, column);
    let selected = Area(at(2), at(5));
    operator.commit(batch(1, vec![enter(at(2), "2"), enter(at(5), "keep")])).unwrap();
    let options = FillSeriesOptions {
        in_columns: false,
        kind: FillSeriesKind::Growth,
        step: 3.0,
        stop: Some(18.0),
        trend: false,
    };
    operator.commit(revised(2, stamp(), ModelChange::FillSeries { selected, options, lists: Vec::new() })).unwrap();
    let facts = || {
        ask(&operator, query::Cells { interest: Interest::Area(selected) })
            .cells.into_iter().map(|cell| cell.text).collect::<Vec<_>>()
    };
    assert_eq!(facts(), ["2", "6", "18", "keep"]);
    let before = stamp();
    let trend = FillSeriesOptions { trend: true, ..options };
    assert!(matches!(
        operator.commit(revised(3, before, ModelChange::FillSeries { selected, options: trend, lists: Vec::new() })),
        Err(Refusal::NotModelled { owner, .. }) if owner == "dc-s2xup"
    ));
    assert_eq!(facts(), ["2", "6", "18", "keep"]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(facts(), ["2", "keep"]);
}

/// Excel 16.0.20625 AutoFill of the date 2025-12-09 (docs/research/skin-excel-observations-2026-12-03,
/// sk-views-objects-datefill.txt): days +1, weekdays skip Saturday and Sunday, months and years step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fill_series_date_units_follow_excel_autofill() {
    let cases: [(SeriesDateUnit, f64, [&str; 6]); 4] = [
        (SeriesDateUnit::Day, 1.0, ["46000", "46001", "46002", "46003", "46004", "46005"]),
        (SeriesDateUnit::Weekday, 1.0, ["46000", "46001", "46002", "46003", "46006", "46007"]),
        (SeriesDateUnit::Month, 1.0, ["46000", "46031", "46062", "46090", "46121", "46151"]),
        (SeriesDateUnit::Year, 1.0, ["46000", "46365", "46730", "47096", "47461", "47826"]),
    ];
    for (unit, step, expected) in cases {
        let (host, sheet) = workbook();
        let operator = port(&host);
        let at = |column| Key(sheet.0, sheet.1, 2, column);
        let selected = Area(at(1), at(6));
        operator.commit(batch(1, vec![enter(at(1), "46000")])).unwrap();
        let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
        let options = FillSeriesOptions {
            in_columns: false,
            kind: FillSeriesKind::Date(unit),
            step,
            stop: None,
            trend: false,
        };
        operator.commit(revised(2, stamp, ModelChange::FillSeries { selected, options, lists: Vec::new() })).unwrap();
        let facts = ask(&operator, query::Cells { interest: Interest::Area(selected) })
            .cells.into_iter().map(|cell| cell.text).collect::<Vec<_>>();
        assert_eq!(facts, expected, "{unit:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn series_autofill_keeps_existing_cells_when_the_seed_has_a_gap() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let selected = Area(at(1), at(5));
    operator.commit(batch(1, vec![enter(at(1), "1"), enter(at(3), "3")])).unwrap();
    let stamp = operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    let options = FillSeriesOptions {
        in_columns: true,
        kind: FillSeriesKind::AutoFill,
        step: 1.0,
        stop: None,
        trend: false,
    };
    assert!(matches!(
        operator.commit(revised(2, stamp, ModelChange::FillSeries { selected, options, lists: Vec::new() })),
        Err(Refusal::NotModelled { owner, .. }) if owner == "dc-s2xup"
    ));
    let window = ask(&operator, query::Cells { interest: Interest::Area(selected) });
    let filled: Vec<_> = window.cells.into_iter().map(|cell| (cell.at, cell.text)).collect();
    assert_eq!(filled, [(at(1), "1".to_owned()), (at(3), "3".to_owned())]);
}

/// The user's own lists continue in Series, and order the texts of any level of Sort.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_q4i5y__own_lists_continue_in_series_and_order_a_sort() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(query::Summary.request(), BUDGET).unwrap().stamp;
    let own = vec![["North", "South", "East"].map(str::to_owned).to_vec()];
    let texts = |area: Area| ask(&operator, query::Cells { interest: Interest::Area(area) }).cells.into_iter()
        .map(|cell| cell.text).collect::<Vec<_>>();
    operator.commit(batch(1, vec![enter(at(1, 1), "South"), enter(at(1, 2), "Mon"), enter(at(1, 3), "Item 9")])).unwrap();
    let options = FillSeriesOptions { in_columns: true, kind: FillSeriesKind::AutoFill, step: 1.0, stop: None, trend: false };
    let selected = Area(at(1, 1), at(3, 3));
    operator.commit(revised(2, stamp(), ModelChange::FillSeries { selected, options, lists: own.clone() })).unwrap();
    assert_eq!(texts(selected), ["South", "Mon", "Item 9", "East", "Tue", "Item 10", "North", "Wed", "Item 11"]);

    let rows = [("b", "East"), ("a", "south"), ("b", "North"), ("a", "East"), ("b", "South"), ("a", "North")];
    operator.commit(revised(3, stamp(), ModelChange::Clear { areas: vec![selected], what: calc_skin::ClearWhat::All })).unwrap();
    operator.commit(batch(4, rows.iter().zip(1..).flat_map(|((team, region), row)| {
        [enter(at(row, 1), team), enter(at(row, 2), region)]
    }).collect())).unwrap();
    let area = Area(at(1, 1), at(6, 2));
    let sort = |id, orders| operator.commit(revised(id, stamp(), ModelChange::SortRows {
        selected: area,
        keys: [0, 1].map(|column| calc_skin::RowSort { column, descending: false }).to_vec(),
        header: false,
        case_sensitive: false,
        orders,
    }));
    sort(5, vec![Vec::new(), own[0].clone()]).unwrap();
    assert_eq!(texts(area), ["a", "North", "a", "south", "a", "East", "b", "North", "b", "South", "b", "East"]);
    // Texts that are not in the list follow those that are, in their ordinary order.
    sort(6, vec![vec!["b".into()]]).unwrap();
    assert_eq!(texts(area), ["b", "East", "b", "North", "b", "South", "a", "East", "a", "North", "a", "south"]);
}

/// A-068: Group and Ungroup add and remove one outline level on whole rows or columns in one edit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn group_and_ungroup_add_and_remove_one_outline_level_in_one_edit() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let group = |first, last, rows, group| ModelChange::GroupBands { sheet, rows, first, last, group };
    let band = |first, last, level, summary| OutlineBand { first, last, level, summary, collapsed: false };
    assert!(geometry().row_groups.is_empty() && geometry().column_groups.is_empty());

    operator.commit(revised(1, stamp(), group(2, 4, true, true))).unwrap();
    assert_eq!(geometry().row_groups, vec![band(2, 4, 1, 5)]);
    operator.commit(revised(2, stamp(), group(3, 3, true, true))).unwrap();
    assert_eq!(geometry().row_groups, vec![band(2, 4, 1, 5), band(3, 3, 2, 4)]);
    operator.commit(revised(3, stamp(), group(2, 3, false, true))).unwrap();
    assert_eq!(geometry().column_groups, vec![band(2, 3, 1, 4)]);

    operator.commit(revised(4, stamp(), group(3, 3, true, false))).unwrap();
    assert_eq!(geometry().row_groups, vec![band(2, 4, 1, 5)]);
    // One Undo per commit.
    operator.run(Operation::Undo).unwrap();
    assert_eq!(geometry().row_groups, vec![band(2, 4, 1, 5), band(3, 3, 2, 4)]);

    // Excel's own limit of seven levels is the host's refusal, not ours.
    let mut next = 5;
    for _ in 0..5 {
        operator.commit(revised(next, stamp(), group(3, 3, true, true))).unwrap();
        next += 1;
    }
    let refused = operator.commit(revised(next, stamp(), group(3, 3, true, true)));
    assert!(matches!(refused, Err(Refusal::Excel { .. })), "{refused:?}");
}

/// A-068: Hide Detail collapses a group onto its summary row and Show Detail expands it, each in one edit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hide_and_show_detail_collapse_and_expand_an_outline_group_in_one_edit() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = |row| geometry().rows.iter().any(|&(at, _, hidden)| at == row && hidden);
    operator.commit(revised(1, stamp(), ModelChange::GroupBands { sheet, rows: true, first: 2, last: 4, group: true })).unwrap();
    let detail = |first, last, show| ModelChange::OutlineDetail { sheet, rows: true, first, last, show };
    operator.commit(revised(2, stamp(), detail(2, 4, false))).unwrap();
    assert!(geometry().row_groups[0].collapsed);
    assert!(hidden(2) && hidden(3) && hidden(4) && !hidden(5));
    // The summary row stands for its group.
    operator.commit(revised(3, stamp(), detail(5, 5, true))).unwrap();
    assert!(!geometry().row_groups[0].collapsed);
    assert!(!hidden(2) && !hidden(4));
    operator.run(Operation::Undo).unwrap();
    assert!(geometry().row_groups[0].collapsed && hidden(3));
    // Rows outside any group are Excel's refusal, not ours.
    let refused = operator.commit(revised(4, stamp(), detail(8, 8, false)));
    assert!(matches!(refused, Err(Refusal::Excel { .. })), "{refused:?}");
}

/// A-070: Ctrl+T turns the selected range, or the current region of one cell, into a table with the next free
/// name, and one Undo removes it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn create_table_names_the_next_free_table_and_one_undo_removes_it() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![
        enter(at(1, 1), "Item"), enter(at(1, 2), "Cost"),
        enter(at(2, 1), "a"), enter(at(2, 2), "1"),
        enter(at(3, 1), "b"), enter(at(3, 2), "2"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    // One cell stands for its current region.
    let created = ModelChange::CreateTable { selected: Area(at(2, 1), at(2, 1)), headers: true, style: None, name: None };
    operator.commit(revised(2, stamp(), created)).unwrap();
    let bounds = geometry().table_bounds;
    assert_eq!(bounds.len(), 1, "{bounds:?}");
    assert_eq!(bounds[0].0, Area(at(1, 1), at(3, 2)));
    // A range that overlaps the table is Excel's refusal.
    let again = operator.commit(revised(3, stamp(), ModelChange::CreateTable { selected: Area(at(1, 1), at(3, 2)), headers: true, style: None, name: None }));
    assert!(matches!(again, Err(Refusal::Excel { .. })), "{again:?}");
    operator.run(Operation::Undo).unwrap();
    assert!(geometry().table_bounds.is_empty());
}

/// dc-3j32t: with "My table has headers" unticked, Excel inserts a header row above the range (Column1, Column2)
/// and the table covers it; one Undo restores the cells and removes the table.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn create_table_without_headers_inserts_a_header_row_and_one_undo_removes_it() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let text = |at: Key| {
        let answer = ask(&operator, query::Cells { interest: Interest::Area(Area(at, at)) });
        answer.cells[0].shown.value.clone()
    };
    let words = |s: &str| RawValue::Text(s.encode_utf16().collect());
    let mut data = batch(1, vec![enter(at(2, 1), "a"), enter(at(2, 2), "1"), enter(at(3, 1), "b"), enter(at(3, 2), "2")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let created = ModelChange::CreateTable { selected: Area(at(2, 1), at(3, 2)), headers: false, style: None, name: None };
    operator.commit(revised(2, stamp(), created)).unwrap();
    let bounds = geometry().table_bounds;
    assert_eq!(bounds.len(), 1, "{bounds:?}");
    assert_eq!(bounds[0].0, Area(at(2, 1), at(4, 2)));
    assert_eq!(text(at(2, 1)), words("Column1"));
    assert_eq!(text(at(2, 2)), words("Column2"));
    assert_eq!(text(at(3, 1)), words("a"));
    assert_eq!(text(at(4, 1)), words("b"));
    operator.run(Operation::Undo).unwrap();
    assert!(geometry().table_bounds.is_empty());
    assert_eq!(text(at(2, 1)), words("a"));
    assert_eq!(text(at(3, 1)), words("b"));
    // The person names the table in the same step, under the rules of the Table Design tab.
    let named = |name: &str| ModelChange::CreateTable { selected: Area(at(2, 1), at(3, 2)), headers: false, style: None, name: Some(name.into()) };
    for (id, wrong) in [(3, "Two words"), (4, ""), (5, "B7")] {
        let refused = operator.commit(revised(id, stamp(), named(wrong)));
        assert!(matches!(refused, Err(Refusal::Excel { .. })), "{wrong:?}: {refused:?}");
    }
    operator.commit(revised(6, stamp(), named("Sales"))).unwrap();
    let mut sum = batch(7, vec![enter(at(1, 4), "=SUM(Sales)")]);
    sum.workbook = Some(stamp().workbook);
    sum.base = Some(stamp().model);
    operator.commit(sum).unwrap();
    assert!(matches!(text(at(1, 4)), RawValue::Number { .. }), "{:?}", text(at(1, 4)));
    let again = ModelChange::CreateTable { selected: Area(at(8, 1), at(9, 1)), headers: true, style: None, name: Some("SALES".into()) };
    assert!(matches!(operator.commit(revised(8, stamp(), again)), Err(Refusal::Excel { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_cell_filter_uses_one_revision_and_keeps_other_columns() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, col| Key(sheet.0, sheet.1, row, col);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let geometry = || ask(&operator, query::Geometry { sheet });
    let hidden = || geometry().rows.iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
    let chosen = |row, col| ModelChange::FilterByCell { at: at(row, col), by: CellFilter::Value };
    let mut data = batch(1, vec![
        enter(at(1, 1), "Label"), enter(at(1, 2), "Amount"),
        enter(at(2, 1), "a*"), enter(at(2, 2), "1"),
        enter(at(3, 1), "a*"), enter(at(3, 2), "2"),
        enter(at(4, 1), "abc"), enter(at(4, 2), "1"),
        enter(at(5, 2), "2"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let before = stamp();
    assert!(matches!(operator.commit(revised(2, before, chosen(1, 1))), Err(Refusal::Excel { .. })));
    assert_eq!(stamp().model, before.model);
    assert!(geometry().auto_filter_areas.is_empty());
    operator.commit(revised(3, before, chosen(2, 1))).unwrap();
    assert_eq!(stamp().model, Revision(before.model.0 + 1));
    assert_eq!(geometry().auto_filter_areas, vec![Area(at(1, 1), at(5, 2))]);
    assert_eq!(geometry().filtered_headers, vec![at(1, 1)]);
    assert_eq!(hidden(), vec![4, 5]);
    assert!(operator.commit(revised(4, before, chosen(2, 2))).is_err());
    assert!(matches!(operator.commit(revised(5, stamp(), chosen(9, 2))), Err(Refusal::Excel { .. })));
    assert_eq!(hidden(), vec![4, 5]);
    operator.commit(revised(6, stamp(), chosen(2, 2))).unwrap();
    assert_eq!(geometry().filtered_headers, vec![at(1, 1), at(1, 2)]);
    assert_eq!(hidden(), vec![3, 4, 5]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(hidden(), vec![4, 5]);
    operator.run(Operation::Redo).unwrap();
    assert_eq!(hidden(), vec![3, 4, 5]);
    let mut bytes = Vec::new();
    host.save_as("Filter.xlsx", calc_host::SpreadsheetFormat::Xlsx, |saved| {
        bytes = saved.to_vec();
        Ok(())
    }).unwrap();
    let (book, id) = object_fixture(&bytes);
    let restored = port(&book);
    let rows = ask(&restored, query::Geometry { sheet: id }).rows;
    assert_eq!(rows.iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>(), vec![3, 4, 5]);
    assert_eq!(ask(&restored, query::Geometry { sheet: id }).filtered_headers,
        vec![Key(id.0, id.1, 1, 1), Key(id.0, id.1, 1, 2)]);
    // Both header lists must recover their own choices, independently of rows hidden by the other field.
    let choices = |column| ask(&restored, query::ColumnEntries {
        at: Key(id.0, id.1, 1, column), use_validation: true,
    }).filter.unwrap();
    assert_eq!(choices(1).values, vec![("a*".into(), true), ("abc".into(), false)]);
    assert_eq!(choices(1).blank, Some(false));
    assert_eq!(choices(2).values, vec![("1".into(), true), ("2".into(), false)]);
    assert_eq!(choices(2).blank, None);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(hidden(), vec![4, 5]);
    operator.run(Operation::Undo).unwrap();
    assert!(geometry().auto_filter_areas.is_empty());
    assert!(hidden().is_empty());
    operator.commit(revised(7, stamp(), chosen(5, 1))).unwrap();
    assert_eq!(hidden(), vec![2, 3, 4]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_cell_filter_uses_the_table_and_distinguishes_fill_from_font() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || ask(&operator, query::Geometry { sheet }).rows.iter()
        .filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
    let at = |row| Key(sheet.0, sheet.1, row, 2);
    let mut data = batch(1, vec![
        enter(at(1), "Label"), enter(at(2), "a"), enter(at(3), "b"), enter(at(4), "c"), enter(at(5), "d"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::CreateTable { selected: Area(at(1), at(4)), headers: true, style: None, name: None })).unwrap();
    let red = Some(FormatColor::Rgb([255, 0, 0]));
    operator.commit(format_cells(3, stamp(), vec![Area(at(2), at(3))], CellFormatting {
        fill_color: red, ..Default::default()
    })).unwrap();
    operator.commit(format_cells(4, stamp(), vec![Area(at(3), at(4))], CellFormatting {
        font_color: red, ..Default::default()
    })).unwrap();
    // The table's own style colors its bands, which do not count as the cells' colors (Excel, dc-q4i5y).
    operator.commit(revised(5, stamp(), ModelChange::FilterByCell { at: at(3), by: CellFilter::Fill })).unwrap();
    assert_eq!(hidden(), vec![4]);
    operator.commit(revised(6, stamp(), ModelChange::FilterByCell { at: at(3), by: CellFilter::Font })).unwrap();
    assert_eq!(hidden(), vec![2]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(hidden(), vec![4]);
}

/// A table is drawn in its style, under what its cells' own formats say, and a PivotTable in its measured layers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__format_as_table_and_cell_styles() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![
        enter(at(1, 1), "Region"), enter(at(1, 2), "Amount"), enter(at(2, 1), "West"), enter(at(2, 2), "2"),
        enter(at(6, 1), "0.5"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let cell = |row, column| ask(&operator, query::Cells { interest: Interest::Area(Area(at(1, 1), at(6, 3))) })
        .cells.into_iter().find(|cell| cell.at == at(row, column)).unwrap();

    // A new table in the asked style; an unknown style makes none.
    let create = |style: &str| ModelChange::CreateTable { selected: Area(at(1, 1), at(2, 2)), headers: true, style: Some(style.into()), name: None };
    assert!(operator.commit(revised(2, stamp(), create("No Such Style"))).is_err());
    let tables = |place| ask(&operator, query::TableStylesAt { at: place });
    assert_eq!(tables(at(1, 1)).chosen, None);
    operator.commit(revised(3, stamp(), create("TableStyleDark1"))).unwrap();
    let offered = tables(at(2, 2));
    assert_eq!(offered.chosen.as_deref(), Some("TableStyleDark1"));
    assert_eq!(offered.styles.len(), 60);
    let medium = offered.styles.iter().find(|style| style.name == "TableStyleMedium2").unwrap();
    assert_eq!((medium.label.as_str(), medium.heading.as_str(), medium.samples.len()), ("Table Style Medium 2", "Medium", 5));

    // The sample is what the table then shows.
    let restyle = |number, place| operator.commit(revised(number, stamp(), ModelChange::StyleTable { at: place, style: "TableStyleMedium2".into() }));
    restyle(4, at(2, 1)).unwrap();
    assert_eq!(cell(1, 1).display_fill(), medium.samples[0].fill);
    assert_eq!(cell(2, 1).display_fill(), medium.samples[1].fill);
    assert!(medium.samples[0].fill.is_some() && medium.samples[0].bold);
    assert!(restyle(5, at(6, 1)).is_err());

    // A cell style gives what it decides and leaves the rest of the cell alone.
    let cells = || ask(&operator, query::CellStylesAt { at: at(6, 1) });
    assert_eq!(cells().chosen.as_deref(), Some("Normal"));
    assert_eq!(cells().styles.len(), 47);
    let good = cells().styles.into_iter().find(|style| style.name == "Good").unwrap().samples.remove(0);
    let apply = |number, style: &str| operator.commit(revised(number, stamp(), ModelChange::ApplyCellStyle {
        areas: vec![Area(at(6, 1), at(6, 1))], style: style.into(),
    }));
    let shown = || { let cell = cell(6, 1); (cell.display_fill(), cell.font_color, cell.text) };
    let plain = shown();
    apply(6, "Good").unwrap();
    assert!(good.fill.is_some() && good.ink.is_some());
    assert_eq!(shown(), (good.fill, good.ink, "0.5".into()));
    assert_eq!(cells().chosen.as_deref(), Some("Good"));
    apply(7, "Percent").unwrap();
    assert_eq!(shown(), (good.fill, good.ink, "50%".into()));
    apply(8, "Normal").unwrap();
    assert_eq!(shown(), plain);
    assert!(apply(9, "No Such Style").is_err());
    operator.run(Operation::Undo).unwrap();
    assert_eq!(shown().2, "50%");

    // A new style takes the parts that are asked for from the cell, here its fill alone.
    let add = |number, name: &str| operator.commit(revised(number, stamp(), ModelChange::AddCellStyle {
        at: at(6, 1), name: name.into(), parts: calc_skin::StyleParts { fill: true, ..Default::default() },
    }));
    add(10, "Mine").unwrap();
    assert!(add(11, "mine").is_err(), "the name is taken");
    assert_eq!(cells().chosen.as_deref(), Some("Percent"), "the cell keeps its style");
    let mine = cells().styles.into_iter().find(|style| style.name == "Mine").unwrap();
    assert_eq!((mine.heading.as_str(), mine.samples[0].fill, mine.samples[0].ink), ("Custom", good.fill, None));
    apply(12, "Normal").unwrap();
    assert_eq!(shown(), plain);
    apply(13, "Mine").unwrap();
    assert_eq!(shown(), (good.fill, plain.1, plain.2));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__consolidate_brings_ranges_together_by_position_or_by_label() {
    use calc_skin::SubtotalFunction;
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    // A1:C3 and E1:G3 share the label East and the column Q2, in other places.
    let rows = [
        ["Area", "Q1", "Q2", "", "Area", "Q2", "Q3"],
        ["East", "1", "2", "", "West", "5", "6"],
        ["North", "3", "", "", "east", "7", "8"],
    ];
    let mut cells = Vec::new();
    for (row, texts) in (1..).zip(rows) {
        for (column, text) in (1..).zip(texts).filter(|(_, text)| !text.is_empty()) {
            cells.push(enter(at(row, column), text));
        }
    }
    let mut data = batch(1, cells);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let consolidate = |number, to, sources: &[&str], function, labels| {
        let done = operator.commit(revised(number, stamp(), ModelChange::Consolidate {
            to, sources: sources.iter().map(|text| text.to_string()).collect(), function, top_labels: labels, left_labels: labels,
        }));
        while host.advance() {}
        done
    };
    let shown = |first, last| {
        let page = ask(&operator, query::Cells { interest: Interest::Area(Area(first, last)) }).cells;
        (first.2..=last.2).map(|row| (first.3..=last.3).map(|column| {
            page.iter().find(|cell| cell.at == at(row, column)).map(|cell| cell.text.clone()).unwrap_or_default()
        }).collect::<Vec<_>>().join("|")).collect::<Vec<_>>()
    };
    consolidate(2, at(10, 1), &["A1:C3", "$E$1:$G$3"], SubtotalFunction::Sum, true).unwrap();
    assert_eq!(shown(at(10, 1), at(13, 4)), ["|Q1|Q2|Q3", "East|1|9|8", "North|3||", "West||5|6"]);
    // By position the texts bring nothing, and a cell without numbers stays empty.
    consolidate(3, at(20, 1), &["B2:C3", "F2:G3"], SubtotalFunction::Average, false).unwrap();
    assert_eq!(shown(at(20, 1), at(21, 2)), ["3|4", "5|8"]);
    assert!(consolidate(4, at(30, 1), &["Nowhere!A1"], SubtotalFunction::Sum, false).is_err());
    assert!(consolidate(5, at(30, 1), &["A30:B31"], SubtotalFunction::Sum, false).is_err(), "nothing to bring together");
    operator.run(Operation::Undo).unwrap();
    assert_eq!(shown(at(20, 1), at(21, 2)), ["|", "|"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__insert_chart_plots_the_selection_in_the_middle_of_the_window() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![
        enter(at(1, 1), "Region"), enter(at(1, 2), "Q1"), enter(at(1, 3), "Q2"),
        enter(at(2, 1), "North"), enter(at(2, 2), "10"), enter(at(2, 3), "20"),
        enter(at(3, 1), "South"), enter(at(3, 2), "30"), enter(at(3, 3), "=B3+10"),
        enter(at(4, 1), "West"), enter(at(4, 2), "5"), enter(at(4, 3), "6"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    while host.advance() {}
    // Twenty rows and ten columns are in view, from row 11.
    let shown = Area(at(11, 1), at(30, 10));
    let insert = |number, selected, chart| {
        let done = operator.commit(revised(number, stamp(), ModelChange::InsertChart { selected, chart, shown, by_rows: None }));
        while host.advance() {}
        done
    };
    let charts = || host.with_session(SelectionCause::Open, |session| session.host().model().definitions().charts(sheet.id()).to_vec());

    // One cell stands for the region around it: two series of three points, named by their headings.
    insert(2, Area(at(2, 2), at(2, 2)), ChartChoice::ColumnStacked).unwrap();
    let made = charts().remove(0);
    let plot = &made.plots[0];
    assert_eq!((plot.kind.as_str(), plot.grouping.as_deref(), plot.bar_overlap), ("barChart", Some("stacked"), 100));
    let formulas = |data: &Option<calc_doc_model::ChartData>| data.as_ref().and_then(|data| data.formula.clone()).unwrap();
    assert_eq!(plot.series.iter().map(|one| (formulas(&one.name), formulas(&one.values))).collect::<Vec<_>>(), [
        ("Sheet1!$B$1".into(), "Sheet1!$B$2:$B$4".into()), ("Sheet1!$C$1".into(), "Sheet1!$C$2:$C$4".into()),
    ]);
    // Excel names it: "Chart Title" for two series.
    assert!(made.automatic_title() && made.title_series().is_none());
    let (window, chart) = host.with_session(SelectionCause::Open, |session| {
        let corner = |row, column| calc_doc_model::DrawingPoint { row, column, ..Default::default() };
        let window = calc_doc_model::ChartAnchor::TwoCell { from: corner(10, 0), to: corner(30, 10) };
        (session.host().anchor_rectangle(sheet.id(), &window), session.host().anchor_rectangle(sheet.id(), &made.anchor))
    });
    assert!((chart.2 - 360.0).abs() < 0.01 && (chart.3 - 216.0).abs() < 0.01, "{chart:?}");
    assert!((window.0 + window.2 / 2.0 - chart.0 - 180.0).abs() < 0.01 && (window.1 + window.3 / 2.0 - chart.1 - 108.0).abs() < 0.01,
        "{window:?} {chart:?}");

    // Every other chart is made and drawn, whole columns are cut to their used part, and Undo takes a chart away.
    let whole = Area(at(1, 1), at(calc_host::value::MAX_ROWS, 3));
    for (number, chart) in (3..).zip([
        ChartChoice::Column, ChartChoice::ColumnPercent, ChartChoice::Bar, ChartChoice::BarStacked, ChartChoice::BarPercent,
        ChartChoice::Line, ChartChoice::LineStacked, ChartChoice::LinePercent, ChartChoice::Area, ChartChoice::AreaStacked,
        ChartChoice::AreaPercent, ChartChoice::Pie, ChartChoice::Doughnut, ChartChoice::Scatter, ChartChoice::Combo,
    ]) {
        insert(number, whole, chart).unwrap_or_else(|refusal| panic!("{chart:?}: {refusal:?}"));
        let made = charts();
        assert_eq!(made.len(), 2, "{chart:?}");
        assert_eq!(made[1].plots.iter().map(|plot| plot.series.len()).sum::<usize>(), 2, "{chart:?}");
        assert_eq!(read_objects(&operator, sheet).charts.len(), 2, "{chart:?}");
        operator.run(Operation::Undo).unwrap();
        assert_eq!(charts().len(), 1, "{chart:?}");
    }
    // The kinds that read their data in their own way: names with one series, two, or prices.
    for (number, chart, series) in [
        (40, ChartChoice::Radar, 2), (41, ChartChoice::RadarMarkers, 2), (42, ChartChoice::RadarFilled, 2), (43, ChartChoice::Bubble, 1),
        (44, ChartChoice::Treemap, 1), (45, ChartChoice::Sunburst, 1), (46, ChartChoice::Histogram, 1), (47, ChartChoice::Pareto, 1),
        (48, ChartChoice::BoxWhisker, 2), (49, ChartChoice::Waterfall, 1), (50, ChartChoice::Funnel, 1),
    ] {
        insert(number, whole, chart).unwrap_or_else(|refusal| panic!("{chart:?}: {refusal:?}"));
        assert_eq!(charts()[1].plots[0].series.len(), series, "{chart:?}");
        let drawn = read_objects(&operator, sheet).charts;
        assert_eq!(drawn[1].design.as_ref().unwrap().kind, Some(chart));
        operator.run(Operation::Undo).unwrap();
    }
    // A stock chart needs three or four columns of prices.
    assert!(matches!(insert(51, whole, ChartChoice::Stock), Err(Refusal::Excel { .. })));
    // Empty cells give an empty chart; one series is too few for a combination.
    insert(60, Area(at(20, 5), at(20, 5)), ChartChoice::Line).unwrap();
    assert!(charts()[1].plots[0].series.is_empty());
    assert!(matches!(insert(61, Area(at(1, 1), at(4, 2)), ChartChoice::Combo), Err(Refusal::Excel { .. })));
    // The charts are saved and read again.
    let mut saved = Vec::new();
    host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let first = again.host().sheets()[0].id();
    assert_eq!(again.host().model().definitions().charts(first).len(), 2);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__chart_design_changes_a_new_chart_and_one_the_file_holds() {
    let (mut host, mut sheet) = workbook();
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let operator = port(&host);
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let mut data = batch(1, vec![
        enter(at(sheet, 1, 1), "Region"), enter(at(sheet, 1, 2), "Q1"), enter(at(sheet, 1, 3), "Q2"),
        enter(at(sheet, 2, 1), "North"), enter(at(sheet, 2, 2), "10"), enter(at(sheet, 2, 3), "20"),
        enter(at(sheet, 3, 1), "South"), enter(at(sheet, 3, 2), "30"), enter(at(sheet, 3, 3), "40"),
        enter(at(sheet, 4, 1), "West"), enter(at(sheet, 4, 2), "5"), enter(at(sheet, 4, 3), "6"),
    ]);
    (data.workbook, data.base) = (Some(stamp.workbook), Some(stamp.model));
    operator.commit(data).unwrap();
    while host.advance() {}
    let mut number = 1;
    let mut run = |host: &SkinHost, sheet: Sheet, change: ModelChange| {
        number += 1;
        let operator = port(host);
        let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = operator.commit(revised(number, stamp, change));
        while host.advance() {}
        done
    };
    let selected = Area(at(sheet, 1, 1), at(sheet, 4, 3));
    run(&host, sheet, ModelChange::InsertChart { selected, chart: ChartChoice::Column, shown: Area(at(sheet, 6, 1), at(sheet, 30, 12)), by_rows: None }).unwrap();
    let chart = |host: &SkinHost, sheet: Sheet| read_objects(&port(host), sheet).charts.remove(0);
    let facts = |host: &SkinHost, sheet: Sheet| *chart(host, sheet).design.unwrap();
    let SourceRef::Object { name, .. } = chart(&host, sheet).source else { panic!("a chart is an object") };

    // The same changes on the chart as it was made and on the one the saved file holds.
    for held in [false, true] {
        if held {
            let mut saved = Vec::new();
            host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
            let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
            sheet = Sheet::of(again.host().sheets()[0].id());
            host = SkinHost::new(again);
            while host.advance() {}
        }
        let mut edit = |change| run(&host, sheet, ModelChange::ChangeChart { sheet, name: name.clone(), change });
        let now = || facts(&host, sheet);
        assert_eq!((now().kind, now().by_rows, now().title.as_deref()), (Some(ChartChoice::Column), false, Some("Chart Title")));
        assert_eq!(now().source, Some(Area(at(sheet, 1, 1), at(sheet, 4, 3))));

        edit(ChartEdit::Title(Some("Sales".into()))).unwrap();
        assert_eq!(now().title.as_deref(), Some("Sales"));
        edit(ChartEdit::AxisTitle { axis: ChartSide::Vertical, title: Some("Tons".into()) }).unwrap();
        assert_eq!(now().vertical.unwrap().title.as_deref(), Some("Tons"));
        edit(ChartEdit::AxisTitle { axis: ChartSide::Vertical, title: None }).unwrap();
        edit(ChartEdit::Axis { axis: ChartSide::Horizontal, shown: false }).unwrap();
        assert!(!now().horizontal.unwrap().shown && now().vertical.unwrap().shown);
        edit(ChartEdit::Axis { axis: ChartSide::Horizontal, shown: true }).unwrap();
        edit(ChartEdit::Legend(Some(LegendPlace::Bottom))).unwrap();
        assert_eq!(now().legend, Some(LegendPlace::Bottom));
        edit(ChartEdit::Legend(None)).unwrap();
        assert_eq!(now().legend, None);
        assert_eq!(now().labels, None);
        edit(ChartEdit::Labels(Some(LabelPlace::InsideEnd))).unwrap();
        assert_eq!(now().labels, Some(LabelPlace::InsideEnd));

        // Rows for columns: three series of two points. The labels stay on the series that stay.
        edit(ChartEdit::SwitchRowColumn).unwrap();
        let drawn = chart(&host, sheet).data.plots.remove(0);
        assert_eq!(drawn.series.iter().map(|series| series.name.as_str()).collect::<Vec<_>>(), ["North", "South", "West"]);
        assert_eq!(drawn.series[2].values, [Some(5f64.to_bits()), Some(6f64.to_bits())]);
        assert!(now().by_rows);
        edit(ChartEdit::SwitchRowColumn).unwrap();
        edit(ChartEdit::Source(Area(at(sheet, 1, 1), at(sheet, 3, 2)))).unwrap();
        assert_eq!(chart(&host, sheet).data.plots[0].series.len(), 1);
        edit(ChartEdit::Source(Area(at(sheet, 1, 1), at(sheet, 4, 3)))).unwrap();

        // A line has no place inside the end of a column.
        edit(ChartEdit::Kind(ChartChoice::Line)).unwrap();
        assert_eq!((now().kind, now().labels), (Some(ChartChoice::Line), Some(LabelPlace::Right)));
        edit(ChartEdit::Labels(None)).unwrap();
        assert_eq!(now().labels, None);
        edit(ChartEdit::Kind(ChartChoice::BarStacked)).unwrap();
        assert_eq!((now().kind, now().title.as_deref()), (Some(ChartChoice::BarStacked), Some("Sales")));
        let kinds = [ChartChoice::Pie, ChartChoice::Scatter, ChartChoice::Combo, ChartChoice::ColumnPercent];
        for kind in kinds {
            edit(ChartEdit::Kind(kind)).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
            assert_eq!(now().kind, Some(kind));
        }

        // A kind and an axis for each series, written and read back.
        let look = |kind, secondary| SeriesLook { kind, secondary };
        for looks in [
            [look(SeriesKind::Area, false), look(SeriesKind::ColumnStacked, true)],
            [look(SeriesKind::Column, true), look(SeriesKind::Column, false)],
            [look(SeriesKind::Line, false), look(SeriesKind::Column, false)],
        ] {
            edit(ChartEdit::Series(looks.to_vec())).unwrap_or_else(|refused| panic!("{looks:?}: {refused:?}"));
            assert_eq!(now().series.iter().map(|series| series.look.unwrap()).collect::<Vec<_>>(), looks);
            let mut saved = Vec::new();
            host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
            let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
            let there = Sheet::of(again.host().sheets()[0].id());
            let again = SkinHost::new(again);
            while again.advance() {}
            assert_eq!(facts(&again, there).series, now().series, "{looks:?}");
        }
        assert!(edit(ChartEdit::Series(vec![look(SeriesKind::Line, true); 2])).is_err(), "one series stays on the primary axis");
        assert!(edit(ChartEdit::Series(vec![look(SeriesKind::Line, false)])).is_err());
        edit(ChartEdit::Kind(ChartChoice::Column)).unwrap();

        let lines = |minor, shown| ChartEdit::Gridlines { axis: ChartSide::Vertical, minor, shown };
        edit(lines(true, true)).unwrap();
        assert!(now().vertical.unwrap().minor_gridlines);
        edit(lines(true, false)).unwrap();
        edit(ChartEdit::Title(Some("Chart Title".into()))).unwrap();

        // Moved and resized, then deleted and brought back.
        let frame = ObjectFrame::Absolute { x: 100.0, y: 200.0, width: 300.0, height: 150.0 };
        run(&host, sheet, ModelChange::PlaceObjects { sheet, places: vec![(name.clone(), frame)] }).unwrap();
        let rectangle = host.with_session(SelectionCause::Open, |session| {
            let charts = session.host().model().definitions().charts(sheet.id());
            session.host().anchor_rectangle(sheet.id(), &charts[0].anchor)
        });
        for (is, asked) in [rectangle.0, rectangle.1, rectangle.2, rectangle.3].into_iter().zip([75.0, 150.0, 225.0, 112.5]) {
            assert!((is - asked).abs() < 0.01, "{rectangle:?}");
        }
        run(&host, sheet, ModelChange::DeleteObjects { sheet, names: vec![name.clone()] }).unwrap();
        assert!(read_objects(&port(&host), sheet).charts.is_empty());
        assert!(run(&host, sheet, ModelChange::DeleteObjects { sheet, names: vec![name.clone()] }).is_err());
        let mut saved = Vec::new();
        host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
        let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(again.host().model().definitions().charts(again.host().sheets()[0].id()).is_empty());
        port(&host).run(Operation::Undo).unwrap();
        assert_eq!(chart(&host, sheet).data.plots[0].series.len(), 2);
    }
}

/// Each part that a person can choose in a chart goes alone, comes back with Undo, and its picture says which part is
/// which.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__one_part_of_a_chart_is_taken_away_or_written_in() {
    use base64::Engine as _;
    use calc_skin::ChartPart as Part;
    let (host, sheet) = workbook();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let connection = port(&host);
    let stamp = || connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let rows = [["Month", "North", "South"], ["Jan", "10", "20"], ["Feb", "30", "40"], ["Mar", "5", "6"]];
    let cells = rows.iter().enumerate().flat_map(|(row, texts)| texts.iter().enumerate().map(move |(column, text)| (row as u32 + 1, column as u32 + 1, *text)));
    let mut data = batch(1, cells.map(|(row, column, text)| enter(at(row, column), text)).collect());
    let now = stamp();
    (data.workbook, data.base) = (Some(now.workbook), Some(now.model));
    connection.commit(data).unwrap();
    while host.advance() {}
    let number = std::cell::Cell::new(1);
    let run = |change: ModelChange| {
        number.set(number.get() + 1);
        let done = connection.commit(revised(number.get(), stamp(), change));
        while host.advance() {}
        done
    };
    run(ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: ChartChoice::Line, shown: Area(at(6, 1), at(30, 12)), by_rows: None }).unwrap();
    let chart = || read_objects(&connection, sheet).charts.remove(0);
    let facts = || *chart().design.unwrap();
    let picture = || {
        let url = chart().image.data_url;
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(url.split_once("base64,").unwrap().1).unwrap()).unwrap()
    };
    let SourceRef::Object { name, .. } = chart().source else { panic!("a chart is an object") };
    let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
    edit(ChartEdit::Title(Some("Sales".into()))).unwrap();
    edit(ChartEdit::Labels(Some(LabelPlace::Above))).unwrap();
    edit(ChartEdit::ErrorBars(Some(calc_skin::ErrorBars::Percentage))).unwrap();
    edit(ChartEdit::UpDownBars(true)).unwrap();
    edit(ChartEdit::DataTable(Some(true))).unwrap();
    for forward in [None, Some("2".to_owned())] {
        let line = calc_skin::Trendline { series: 1, kind: calc_skin::TrendlineKind::Linear, forward, backward: None, intercept: None };
        edit(ChartEdit::Trendline(Some(line))).unwrap();
    }
    let axes = facts().axes;
    assert_eq!(axes.iter().map(|axis| axis.name.as_str()).collect::<Vec<_>>(), ["Horizontal (Category) Axis", "Vertical (Value) Axis"]);
    let (flat, upright) = (axes[0].id, axes[1].id);
    edit(ChartEdit::Text { part: Part::AxisTitle(upright), text: "Tons".into() }).unwrap();
    edit(ChartEdit::Text { part: Part::Title, text: "Sales by month".into() }).unwrap();
    assert_eq!((facts().title.as_deref(), facts().axes[1].title.as_deref()), (Some("Sales by month"), Some("Tons")));
    assert_eq!(facts().series.iter().map(|series| series.drawn).collect::<Vec<_>>(), [Some(0), Some(1)]);

    let whole = picture();
    // What of the picture goes with each part.
    let parts = [
        (Part::Title, "data-chart-text=\"title\"".to_owned()),
        (Part::Legend, "data-place=\"legend\"".into()),
        (Part::LegendEntry(1), "data-entry=\"1\"".into()),
        (Part::DataTable, "chart-data-table".into()),
        (Part::AxisTitle(upright), format!("data-place=\"axis-title:{upright}\"")),
        (Part::Axis(upright), format!("data-chart-text=\"axis:{upright}\"")),
        (Part::Gridlines { axis: upright, minor: false }, format!("chart-gridline\" data-axis=\"{upright}\" data-minor=\"false\"")),
        (Part::Labels(1), "chart-value-label\" data-series=\"1\"".into()),
        (Part::ErrorBars(0), "chart-error-bar\" data-series=\"0\"".into()),
        (Part::Trendline { series: 1, line: 1 }, "chart-trendline\" data-series=\"1\" data-line=\"1\"".into()),
        (Part::UpDownBars, "chart-up-down-bar".into()),
        (Part::Series(1), "data-series=\"1\"".into()),
        (Part::Point { series: 0, point: 2 }, "data-series=\"1\"".into()),
    ];
    for (part, mark) in parts {
        assert!(whole.contains(&mark), "{part:?} is marked as {mark}: {whole}");
        edit(ChartEdit::Remove(part)).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        // The names of an axis that is gone stay in the picture and are not seen.
        assert!(picture().split('<').all(|tag| !tag.contains(&mark) || tag.contains("visibility=\"hidden\"")), "{part:?}");
        connection.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(picture(), whole, "{part:?} comes back");
    }
    // A point goes with its series, and the other one stays.
    edit(ChartEdit::Remove(Part::Point { series: 0, point: 2 })).unwrap();
    assert_eq!(facts().series.iter().map(|series| series.name.as_str()).collect::<Vec<_>>(), ["South"]);
    assert!(edit(ChartEdit::Remove(Part::PlotArea)).is_err());
    assert!(edit(ChartEdit::Remove(Part::Series(1))).is_err());
    assert!(edit(ChartEdit::Text { part: Part::Axis(flat), text: "No".into() }).is_err());
    // An empty text takes the title away.
    edit(ChartEdit::Text { part: Part::AxisTitle(upright), text: String::new() }).unwrap();
    assert_eq!(facts().axes[1].title, None);
}

/// Select Data: series are added, changed, moved, left out and taken away in one step, for every kind that has series.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__select_data_changes_all_the_series_of_a_chart_at_once() {
    use calc_skin::{ChartSeriesEntry as Entry, ChartSeriesTexts as Texts};
    let (host, sheet) = workbook();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let connection = port(&host);
    let stamp = || connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let rows = [["Month", "North", "South", "Plan"], ["1", "10", "20", "15"], ["2", "30", "40", "35"], ["3", "5", "6", "7"]];
    let cells = rows.iter().enumerate().flat_map(|(row, texts)| texts.iter().enumerate().map(move |(column, text)| (row as u32 + 1, column as u32 + 1, *text)));
    let mut data = batch(1, cells.map(|(row, column, text)| enter(at(row, column), text)).collect());
    let now = stamp();
    (data.workbook, data.base) = (Some(now.workbook), Some(now.model));
    connection.commit(data).unwrap();
    while host.advance() {}
    let number = std::cell::Cell::new(1);
    let run = |change: ModelChange| {
        number.set(number.get() + 1);
        let done = connection.commit(revised(number.get(), stamp(), change));
        while host.advance() {}
        done
    };
    let text = |name: &str, categories: &str, values: &str| Texts { name: name.into(), categories: categories.into(), values: values.into(), sizes: String::new() };
    for kind in [ChartChoice::Line, ChartChoice::Column, ChartChoice::BarStacked, ChartChoice::Area, ChartChoice::Doughnut, ChartChoice::Scatter, ChartChoice::Bubble, ChartChoice::Radar, ChartChoice::Combo] {
        run(ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: ChartChoice::Line, shown: Area(at(6, 1), at(30, 12)), by_rows: None }).unwrap();
        let chart = || read_objects(&connection, sheet).charts.pop().unwrap();
        let facts = || *chart().design.unwrap();
        let SourceRef::Object { name, .. } = chart().source else { panic!("a chart is an object") };
        let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
        // The numbers in the first column are a series of their own until the chart is told what they are.
        let entry = |was, texts| Entry { was, texts, shown: true };
        let months = "Sheet1!$A$2:$A$4";
        let count = facts().series.len();
        let north = text("Sheet1!$B$1", months, "Sheet1!$B$2:$B$4");
        let south = text("Sheet1!$C$1", months, "Sheet1!$C$2:$C$4");
        edit(ChartEdit::Data(vec![entry(Some(0), north.clone()), entry(Some(1), south.clone())])).unwrap_or_else(|refused| panic!("{count} {refused:?}"));
        if kind != ChartChoice::Line {
            edit(ChartEdit::Kind(kind)).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
        }
        // The second line of values became the sizes of the first. Both are series again, with sizes from cells, as numbers and without.
        if kind == ChartChoice::Bubble {
            assert_eq!(facts().series.iter().map(|series| series.texts.sizes.as_str()).collect::<Vec<_>>(), ["Sheet1!$C$2:$C$4"]);
            for (sizes, shown) in [("$D$2:$D$4", "Sheet1!$D$2:$D$4"), ("{1,2,3}", "{1,2,3}"), ("", "{1,1,1}")] {
                let second = (facts().series.len() > 1).then_some(1);
                let list = [(Some(0), &north), (second, &south)].map(|(was, texts)| entry(was, Texts { sizes: sizes.into(), ..texts.clone() }));
                edit(ChartEdit::Data(list.into())).unwrap_or_else(|refused| panic!("{sizes}: {refused:?}"));
                assert!(facts().series.iter().all(|series| series.texts.sizes == shown), "{:?}", facts());
            }
        }
        // Without sizes all bubbles are one size.
        let sized = |texts: &Texts| Texts { sizes: if kind == ChartChoice::Bubble { "{1,1,1}" } else { "" }.into(), ..texts.clone() };
        let held = facts();
        let names = |facts: &calc_skin::ChartFacts| facts.series.iter().map(|series| series.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&held), ["North", "South"], "{kind:?}");
        assert_eq!((&held.series[0].texts, &held.series[1].texts), (&sized(&north), &sized(&south)), "{kind:?}");

        // The same list changes nothing.
        let same: Vec<_> = held.series.iter().enumerate().map(|(at, series)| entry(Some(at as u32), series.texts.clone())).collect();
        edit(ChartEdit::Data(same.clone())).unwrap();
        assert_eq!(facts(), held, "{kind:?}");

        // Moved, renamed, given other cells and a neighbor of its own.
        let plan = text("\"The \"\"plan\"\"\"", months, "$D$2:$D$4");
        let mine = text("", months, "{1,2.5,4}");
        let changed = vec![
            entry(Some(1), Texts { name: "\"Down south\"".into(), ..south.clone() }), entry(None, plan), Entry { shown: false, ..entry(Some(0), north.clone()) }, entry(None, mine.clone()),
        ];
        // A pie or a doughnut keeps no hidden series, and says so.
        let hides = kind != ChartChoice::Doughnut;
        let changed: Vec<_> = if hides { changed } else {
            assert!(edit(ChartEdit::Data(changed.clone())).is_err_and(|refused| format!("{refused:?}").contains("cannot be hidden")));
            assert_eq!(facts(), held);
            changed.into_iter().map(|entry| Entry { shown: true, ..entry }).collect()
        };
        edit(ChartEdit::Data(changed)).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
        let after = facts();
        if kind != ChartChoice::Combo {
            assert_eq!(names(&after)[..3], ["Down south", "The \"plan\"", "North"], "{kind:?}");
            assert_eq!(after.series.iter().map(|series| series.drawn).collect::<Vec<_>>(), if hides { [Some(0), Some(1), None, Some(2)] } else { [Some(0), Some(1), Some(2), Some(3)] }, "{kind:?}");
        }
        assert_eq!(after.series.iter().map(|series| series.hidden).collect::<Vec<_>>(), [false, false, hides, false], "{kind:?}");
        assert_eq!(after.series[1].texts.values, "Sheet1!$D$2:$D$4", "{kind:?}");
        assert_eq!(after.series[3].texts, sized(&mine), "{kind:?}");

        // One step takes it all back.
        connection.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(facts(), held, "{kind:?}");

        // Only a new one stays.
        edit(ChartEdit::Data(vec![entry(None, text("Sheet1!$D$1", months, "Sheet1!$D$2:$D$4"))])).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
        assert_eq!(names(&facts()), ["Plan"], "{kind:?}");

        // What cannot be drawn is refused, and the chart stays.
        for wrong in [text("", months, "Sheet1!$A$1:$C$3"), text("", months, ""), text("", months, "{1,\"a\"}"), text("", "nowhere", "{1}"), text("\"=1\"", "", "{1}")] {
            assert!(edit(ChartEdit::Data(vec![entry(None, wrong.clone())])).is_err(), "{kind:?}: {wrong:?}");
        }
        assert!(edit(ChartEdit::Data(vec![entry(Some(7), north.clone())])).is_err());
        assert!(edit(ChartEdit::Data(vec![entry(Some(0), north.clone()), entry(Some(0), north.clone())])).is_err());
        assert_eq!(names(&facts()), ["Plan"], "{kind:?}");
    }
}

/// A new workbook has no theme part. Its shapes and lines have the outline they have after saving and opening.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_16__a_new_shape_looks_the_same_after_saving_and_opening() {
    use calc_skin::NewDrawing;
    let open = |bytes: Vec<u8>| {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = std::rc::Rc::new(std::cell::RefCell::new(session));
        let runtime = calc_host::automation::HostRuntime::new();
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local())).unwrap();
        let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
        (runtime, session, host, sheet)
    };
    let looks = |of: &_, sheet| read_objects(of, sheet).drawings.into_iter().map(|drawing| drawing.appearance.unwrap()).collect::<Vec<_>>();
    let (_runtime, session, host, sheet) = open(blank_package());
    let connection = port(&host);
    let shape = |geometry: &str| NewDrawing::Shape { geometry: geometry.into(), caption: "Mine".into() };
    let line = NewDrawing::Line { start_arrow: false, end_arrow: true, flip_horizontal: false, flip_vertical: false };
    for (number, drawing) in [shape("rect"), shape("ellipse"), line].into_iter().enumerate() {
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let frame = ObjectFrame::Absolute { x: 40., y: 40. + 90. * number as f64, width: 96., height: 48. };
        connection.commit(revised(number as u64 + 1, stamp, ModelChange::InsertDrawing { sheet, drawing, frame })).unwrap();
        while host.advance() {}
    }
    let held = looks(&connection, sheet);
    assert!(held.len() == 3 && held.iter().all(|look| look.line.as_ref().is_some_and(|line| line.width == 2.)), "{held:?}");
    let mut bytes = Vec::new();
    session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    let (_other, _, second, there) = open(bytes);
    assert_eq!(looks(&port(&second), there), held);
}

/// After a row is inserted, a title of a chart that the file holds shows the cell it is given, and still does in the saved file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_title_of_the_file_is_linked_after_a_row_is_inserted() {
    use calc_skin::ChartPart as Part;
    let open = |bytes| {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = std::rc::Rc::new(std::cell::RefCell::new(session));
        let runtime = calc_host::automation::HostRuntime::new();
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local())).unwrap();
        let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
        (runtime, session, host, sheet)
    };
    let run = |host: &SkinHost, sheet: Sheet, number: u64, change: ModelChange| {
        let connection = port(host);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(number, stamp, change));
        while host.advance() {}
        done
    };
    let titles = |host: &SkinHost, sheet: Sheet| {
        let facts = *read_objects(&port(host), sheet).charts.pop().unwrap().design.unwrap();
        let axis = &facts.axes[0];
        [(facts.title.clone(), facts.title_formula.clone()), (axis.title.clone(), axis.title_formula.clone())]
    };
    let saved = |session: &std::rc::Rc<std::cell::RefCell<HostSession>>| {
        let mut bytes = Vec::new();
        session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    };
    let (_runtime, session, host, sheet) = open(blank_package());
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let texts = [(1, 1, "Item"), (1, 2, "Amount"), (2, 1, "East"), (2, 2, "12"), (1, 6, "Sales"), (2, 6, "Costs")];
    for (number, (row, column, text)) in (1..).zip(texts) {
        run(&host, sheet, number, ModelChange::Enter { at: at(sheet, row, column), text: text.into(), over: false }).unwrap();
    }
    let source = Area(at(sheet, 1, 1), at(sheet, 2, 2));
    let insert = ModelChange::InsertChart { selected: source, chart: ChartChoice::Column, shown: Area(at(sheet, 6, 1), at(sheet, 30, 12)), by_rows: None };
    run(&host, sheet, 9, insert).unwrap();

    let (_runtime, session, host, sheet) = open(saved(&session));
    let chart = read_objects(&port(&host), sheet).charts.pop().unwrap();
    let axis = chart.design.unwrap().axes[0].id;
    let SourceRef::Object { name, .. } = chart.source else { panic!("a chart is an object") };
    let give = |number, part, formula: &str| {
        let change = ChartEdit::Formula { part, formula: formula.into() };
        run(&host, sheet, number, ModelChange::ChangeChart { sheet, name: name.clone(), change })
    };
    let row = ModelChange::InsertCells { selected: Area(at(sheet, 1, 1), at(sheet, 1, 1)), shift: InsertShift::EntireRow };
    run(&host, sheet, 1, row).unwrap();
    give(2, Part::Title, "=Sheet1!F2").unwrap();
    give(3, Part::AxisTitle(axis), "=Sheet1!F3").unwrap();
    let linked = [(Some("Sales".into()), Some("=Sheet1!$F$2".into())), (Some("Costs".into()), Some("=Sheet1!$F$3".into()))];
    assert_eq!(titles(&host, sheet), linked);
    // The inserted row has cells to show as well.
    run(&host, sheet, 4, ModelChange::Enter { at: at(sheet, 1, 6), text: "All".into(), over: false }).unwrap();
    give(5, Part::Title, "=Sheet1!F1").unwrap();
    let linked = [(Some("All".into()), Some("=Sheet1!$F$1".into())), linked[1].clone()];
    assert_eq!(titles(&host, sheet), linked);
    let (_runtime, _session, again, there) = open(saved(&session));
    assert_eq!(titles(&again, there), linked);
}

/// The formula bar gives a series other cells or another place, and lets a title show a cell that it then follows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__the_formula_bar_changes_a_series_and_lets_a_title_show_a_cell() {
    use calc_skin::ChartPart as Part;
    let (host, sheet) = workbook();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let connection = port(&host);
    let number = std::cell::Cell::new(0);
    let run = |change: ModelChange| {
        number.set(number.get() + 1);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(number.get(), stamp, change));
        while host.advance() {}
        done
    };
    let write = |row, column, text: &str| run(ModelChange::Enter { at: at(row, column), text: text.into(), over: false }).unwrap();
    for (row, texts) in [["Month", "North", "South", "Plan"], ["Jan", "10", "20", "15"], ["Feb", "30", "40", "35"], ["Mar", "5", "6", "7"]].iter().enumerate() {
        for (column, text) in texts.iter().enumerate() {
            write(row as u32 + 1, column as u32 + 1, text);
        }
    }
    write(1, 6, "Sales of 2026");
    run(ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: ChartChoice::Column, shown: Area(at(6, 1), at(30, 12)), by_rows: None }).unwrap();
    let chart = || read_objects(&connection, sheet).charts.pop().unwrap();
    let facts = || *chart().design.unwrap();
    let SourceRef::Object { name, .. } = chart().source else { panic!("a chart is an object") };
    let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
    let give = |part, formula: &str| edit(ChartEdit::Formula { part, formula: formula.into() });
    let formulas = || facts().series.iter().map(|series| series.formula.clone()).collect::<Vec<_>>();
    let north = "=SERIES(Sheet1!$B$1,Sheet1!$A$2:$A$4,Sheet1!$B$2:$B$4,1)";
    let south = "=SERIES(Sheet1!$C$1,Sheet1!$A$2:$A$4,Sheet1!$C$2:$C$4,2)";
    assert_eq!(formulas(), [north, south]);

    // What the bar shows changes nothing.
    let held = facts();
    give(Part::Series(1), south).unwrap();
    assert_eq!(facts(), held);

    // Other cells, and a place before the first.
    give(Part::Point { series: 1, point: 0 }, "=series(Sheet1!D1, Sheet1!$A$2:$A$4, Sheet1!D2:D4, 1)").unwrap();
    assert_eq!(formulas(), ["=SERIES(Sheet1!$D$1,Sheet1!$A$2:$A$4,Sheet1!$D$2:$D$4,1)", &north.replace(",1)", ",2)")]);
    assert_eq!(facts().series[0].name, "Plan");
    connection.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(facts(), held);
    for wrong in ["", "South", "=SUM(A1:A2)", "=SERIES(Sheet1!$C$1,,Sheet1!$C$2:$C$4)", "=SERIES(,,Sheet1!$C$2:$C$4,0)", "=SERIES(,,nowhere,1)", "=SERIES(,,,1)"] {
        assert!(give(Part::Series(0), wrong).is_err(), "{wrong}");
    }
    assert!(give(Part::Series(9), north).is_err());
    assert!(give(Part::Legend, "=Sheet1!$F$1").is_err());
    assert_eq!(facts(), held);

    // A title shows a cell and follows it; text of its own ends that.
    let axis = facts().axes[0].id;
    let titles = || {
        let facts = facts();
        let axis = &facts.axes[0];
        [(facts.title.clone(), facts.title_formula.clone()), (axis.title.clone(), axis.title_formula.clone())]
    };
    for (index, part) in [Part::Title, Part::AxisTitle(axis)].into_iter().enumerate() {
        write(1, 6, "Sales of 2026");
        give(part, "=Sheet1!F1").unwrap();
        assert_eq!(titles()[index], (Some("Sales of 2026".into()), Some("=Sheet1!$F$1".into())), "{part:?}");
        write(1, 6, "Sales of 2027");
        assert_eq!(titles()[index].0.as_deref(), Some("Sales of 2027"), "{part:?}");
        for wrong in ["=Sheet1!$F$1:$G$2", "=1+2", "=Nowhere!A1"] {
            assert!(give(part, wrong).is_err_and(|refused| format!("{refused:?}").contains("one cell")), "{part:?} {wrong}");
        }
        give(part, "Mine").unwrap();
        assert_eq!(titles()[index], (Some("Mine".into()), None), "{part:?}");
        write(1, 6, "Other");
        assert_eq!(titles()[index].0.as_deref(), Some("Mine"), "{part:?}");
    }

    // The formula of a bubble series has its sizes at the end.
    give(Part::Title, "=Sheet1!$F$1").unwrap();
    edit(ChartEdit::Kind(ChartChoice::Bubble)).unwrap();
    assert_eq!(formulas(), ["=SERIES(Sheet1!$B$1,Sheet1!$A$2:$A$4,Sheet1!$B$2:$B$4,1,Sheet1!$C$2:$C$4)"]);
    give(Part::Series(0), "=SERIES(Sheet1!$B$1,Sheet1!$A$2:$A$4,Sheet1!$B$2:$B$4,1,Sheet1!$D$2:$D$4)").unwrap();
    assert_eq!(facts().series[0].texts.sizes, "Sheet1!$D$2:$D$4");
}

/// Shape Effects, Shadow: for shapes, a chart and its parts, saved as new parts and changed where the file has them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__shapes_charts_and_their_parts_get_a_shadow() {
    use calc_skin::{ChartLook as Look, ChartPart as Part, DrawingEdit, LabelPlace, NewDrawing, ObjectFrame, ShadowPlace};
    let open = |bytes: Vec<u8>| {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = std::rc::Rc::new(std::cell::RefCell::new(session));
        let runtime = calc_host::automation::HostRuntime::new();
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local())).unwrap();
        let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
        (runtime, session, host, sheet)
    };
    let number = std::cell::Cell::new(0);
    let run = |host: &_, sheet, change: ModelChange| {
        number.set(number.get() + 1);
        let connection = port(host);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(number.get(), stamp, change));
        while host.advance() {}
        done
    };
    let (_runtime, session, host, sheet) = open(blank_package());
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    for (row, texts) in [["Month", "North", "South"], ["Jan", "10", "20"], ["Feb", "30", "40"], ["Mar", "5", "6"]].iter().enumerate() {
        for (column, text) in texts.iter().enumerate() {
            run(&host, sheet, ModelChange::Enter { at: at(row as u32 + 1, column as u32 + 1), text: (*text).into(), over: false }).unwrap();
        }
    }
    for (kind, top) in [(ChartChoice::Column, 7), (ChartChoice::Line, 40)] {
        run(&host, sheet, ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: kind, shown: Area(at(top, 1), at(top + 23, 12)), by_rows: None }).unwrap();
    }
    let names: Vec<String> = read_objects(&port(&host), sheet).charts.iter().map(|chart| {
        let SourceRef::Object { name, .. } = chart.source.clone() else { panic!("a chart is an object") };
        name
    }).collect();
    let charts = |host: &_, sheet| read_objects(&port(host), sheet).charts.into_iter().map(|chart| (chart.image.data_url, chart.shadow)).collect::<Vec<_>>();
    let set = |host: &_, sheet, name: &str, part, place| run(host, sheet, ModelChange::ChangeChart { sheet, name: name.into(), change: ChartEdit::Look { part, look: Look::Shadow(place) } });
    let parts = [None, Some(Part::Title), Some(Part::Legend), Some(Part::PlotArea), Some(Part::Series(0)), Some(Part::Labels(0)), Some(Part::Point { series: 1, point: 2 })];
    for (which, name) in names.iter().enumerate() {
        for change in [ChartEdit::Titles { title: Some("Sales".into()), horizontal: None, vertical: None }, ChartEdit::Labels(Some(if which == 0 { LabelPlace::OutsideEnd } else { LabelPlace::Above }))] {
            run(&host, sheet, ModelChange::ChangeChart { sheet, name: name.clone(), change }).unwrap();
        }
        for part in &parts[..if which == 0 { 7 } else { 6 }] {
            let plain = charts(&host, sheet);
            set(&host, sheet, name, *part, Some(ShadowPlace::BottomRight)).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
            let first = charts(&host, sheet);
            assert_ne!(first[which], plain[which], "{part:?}");
            set(&host, sheet, name, *part, None).unwrap();
            assert_eq!(charts(&host, sheet), plain, "{part:?}");
            set(&host, sheet, name, *part, Some(ShadowPlace::TopLeft)).unwrap();
            let second = charts(&host, sheet);
            assert!(second[which] != first[which] && second[which] != plain[which], "{part:?}");
        }
        let axis = read_objects(&port(&host), sheet).charts[which].design.as_ref().unwrap().axes[0].id;
        assert!(set(&host, sheet, name, Some(Part::Axis(axis)), Some(ShadowPlace::Top)).is_err());
    }
    let around = charts(&host, sheet)[0].1.clone().expect("the chart as a whole has one");
    assert!(around.dx < -2.0 && (around.dx - around.dy).abs() < 1e-9 && around.colour == "rgba(0,0,0,0.4)", "{around:?}");

    let frame = ObjectFrame::Absolute { x: 10.0, y: 1_400.0, width: 150.0, height: 60.0 };
    run(&host, sheet, ModelChange::InsertDrawing { sheet, drawing: NewDrawing::Shape { geometry: "rect".into(), caption: "One".into() }, frame }).unwrap();
    let shape = read_objects(&port(&host), sheet).drawings[0].name.clone();
    let shape_shadow = |host: &_, sheet| read_objects(&port(host), sheet).drawings[0].appearance.clone().unwrap().shadow;
    assert_eq!(shape_shadow(&host, sheet), None);
    let shade = |place| run(&host, sheet, ModelChange::ChangeDrawings { sheet, names: vec![shape.clone()], change: DrawingEdit::Shadow(place) });
    shade(Some(ShadowPlace::Center)).unwrap();
    let center = shape_shadow(&host, sheet).unwrap();
    assert!(center.dx == 0.0 && center.dy == 0.0 && center.scale == [1.02, 1.02] && center.align == "ctr", "{center:?}");
    shade(None).unwrap();
    assert_eq!(shape_shadow(&host, sheet), None);
    shade(Some(ShadowPlace::Bottom)).unwrap();

    let save = |session: &std::rc::Rc<std::cell::RefCell<HostSession>>| {
        let mut bytes = Vec::new();
        session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    };
    let drawn = charts(&host, sheet);
    let (_second, file, again, there) = open(save(&session));
    assert_eq!(charts(&again, there), drawn, "a new chart");
    assert_eq!(shape_shadow(&again, there), shape_shadow(&host, sheet));
    // The file has the parts now, and they are changed where they stand.
    for (which, name) in names.iter().enumerate() {
        for (n, part) in parts[..if which == 0 { 7 } else { 6 }].iter().enumerate() {
            set(&again, there, name, *part, (n % 2 == 0).then_some(ShadowPlace::Bottom)).unwrap();
        }
    }
    let drawn = charts(&again, there);
    let (_third, _, last, third) = open(save(&file));
    assert_eq!(charts(&last, third), drawn, "a chart of a file");
}

/// The Home tab gives the texts of a chart and of shapes another font, size, weight and color, and the file has it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__the_texts_of_charts_and_shapes_get_another_look() {
    use calc_skin::{ChartLook as Look, ChartPart as Part, DrawingEdit, FormatColor, HorizontalAlignment, LabelPlace, NewDrawing, ObjectFrame, TextLook, VerticalAlignment};
    let open = |bytes: Vec<u8>| {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = std::rc::Rc::new(std::cell::RefCell::new(session));
        let runtime = calc_host::automation::HostRuntime::new();
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local())).unwrap();
        let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
        (runtime, session, host, sheet)
    };
    let (_runtime, session, host, sheet) = open(blank_package());
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let number = std::cell::Cell::new(0);
    let run = |change: ModelChange| {
        number.set(number.get() + 1);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(number.get(), stamp, change));
        while host.advance() {}
        done
    };
    for (row, texts) in [["Month", "North", "South"], ["Jan", "10", "20"], ["Feb", "30", "40"], ["Mar", "5", "6"]].iter().enumerate() {
        for (column, text) in texts.iter().enumerate() {
            run(ModelChange::Enter { at: at(row as u32 + 1, column as u32 + 1), text: (*text).into(), over: false }).unwrap();
        }
    }
    run(ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: ChartChoice::Column, shown: Area(at(7, 1), at(30, 12)), by_rows: None }).unwrap();
    let SourceRef::Object { name, .. } = read_objects(&connection, sheet).charts[0].source.clone() else { panic!("a chart is an object") };
    let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
    edit(ChartEdit::Titles { title: Some("Sales".into()), horizontal: Some("Month".into()), vertical: Some("Tons".into()) }).unwrap();
    edit(ChartEdit::Labels(Some(LabelPlace::OutsideEnd))).unwrap();
    edit(ChartEdit::DataTable(Some(true))).unwrap();
    let fonts_of = |of: &_, sheet| read_objects(of, sheet).charts.pop().unwrap().design.unwrap().fonts;
    let picture = || read_objects(&connection, sheet).charts.pop().unwrap().image.data_url;
    let look = |part: Option<Part>| fonts_of(&connection, sheet).into_iter().find(|font| font.part == part).unwrap_or_else(|| panic!("{part:?}")).look;
    let set = |part, font: TextLook| edit(ChartEdit::Look { part, look: Look::Font(font) });

    let axes: Vec<u32> = read_objects(&connection, sheet).charts[0].design.as_ref().unwrap().axes.iter().map(|axis| axis.id).collect();
    let parts = [Part::Title, Part::Legend, Part::DataTable, Part::Axis(axes[0]), Part::AxisTitle(axes[1]), Part::Labels(0)];
    for part in parts.map(Some) {
        let before = look(part);
        for (font, wanted) in [
            (TextLook { size: Some("20.5".into()), ..Default::default() }, TextLook { size: Some("20.5".into()), ..before.clone() }),
            (TextLook { bold: Some(true), italic: Some(true), ..Default::default() }, TextLook { size: Some("20.5".into()), bold: Some(true), italic: Some(true), ..before.clone() }),
            (TextLook { face: Some("Courier New".into()), ..Default::default() }, TextLook { face: Some("Courier New".into()), size: Some("20.5".into()), bold: Some(true), italic: Some(true), ..before }),
        ] {
            let drawn = picture();
            set(part, font).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
            assert_eq!(look(part), wanted, "{part:?}");
            assert_ne!(picture(), drawn, "{part:?}");
        }
        let drawn = picture();
        set(part, TextLook { color: Some(FormatColor::Rgb([0xC0, 0, 0])), ..Default::default() }).unwrap();
        let red = picture();
        assert_ne!(red, drawn, "{part:?}");
        set(part, TextLook { color: Some(FormatColor::Theme { index: 4, tint: -8_192 }), ..Default::default() }).unwrap();
        assert_ne!(picture(), red, "{part:?}");
    }
    assert_ne!(look(Some(Part::Axis(axes[1]))).size.as_deref(), Some("20.5"), "the other axis keeps its text");
    for part in [Part::Series(0), Part::PlotArea, Part::Gridlines { axis: axes[1], minor: false }].map(Some) {
        assert!(set(part, TextLook { bold: Some(true), ..Default::default() }).is_err(), "{part:?} has no text");
    }
    assert!(set(Some(Part::Title), TextLook { underline: Some(true), ..Default::default() }).is_err());
    assert!(set(Some(Part::Title), TextLook { size: Some("0".into()), ..Default::default() }).is_err());

    // Two shapes, one of them with text.
    let frame = |x| ObjectFrame::Absolute { x, y: 700.0, width: 150.0, height: 60.0 };
    for (caption, x) in [("One", 10.0), ("Two", 200.0)] {
        run(ModelChange::InsertDrawing { sheet, drawing: NewDrawing::Shape { geometry: "rect".into(), caption: caption.into() }, frame: frame(x) }).unwrap();
    }
    let names: Vec<String> = read_objects(&connection, sheet).drawings.iter().map(|drawing| drawing.name.clone()).collect();
    let change = |names: &[String], change| run(ModelChange::ChangeDrawings { sheet, names: names.to_vec(), change });
    for name in &names {
        change(std::slice::from_ref(name), DrawingEdit::Text("Read this\nand that".into())).unwrap();
    }
    change(&names, DrawingEdit::Font(TextLook {
        face: Some("Courier New".into()), size: Some("16".into()), bold: Some(true), italic: Some(true), underline: Some(true),
        color: Some(FormatColor::Rgb([0xC0, 0, 0])), across: Some(HorizontalAlignment::Right), down: Some(VerticalAlignment::Bottom),
    })).unwrap();
    let texts_of = |of: &_, sheet| read_objects(of, sheet).drawings.into_iter().map(|drawing| drawing.appearance.unwrap().text.unwrap()).collect::<Vec<_>>();
    let texts = texts_of(&connection, sheet);
    for text in &texts {
        assert_eq!((text.face.as_deref(), text.bold, text.italic, text.underline, text.anchor.as_str()), (Some("Courier New"), true, true, true, "b"));
        assert!((text.size - 16.0 * 96.0 / 72.0).abs() < 1e-6 && text.paragraphs.len() == 2 && text.paragraphs.iter().all(|one| one.align == "r"), "{text:?}");
        assert!(text.colour.to_lowercase().contains("c00000") || text.colour.contains("192"), "{}", text.colour);
    }
    change(&names[..1], DrawingEdit::Font(TextLook { bold: Some(false), ..Default::default() })).unwrap();
    let texts = { let now = texts_of(&connection, sheet); assert!(!now[0].bold && now[1].bold && now[0].italic); now };

    let fonts = fonts_of(&connection, sheet);
    let mut bytes = Vec::new();
    session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    let (_other, _, second, there) = open(bytes);
    let again = port(&second);
    assert_eq!(fonts_of(&again, there), fonts);
    assert_eq!(texts_of(&again, there), texts);

    // The chart itself gives a font to all its texts, and a title is a fifth larger.
    set(None, TextLook { size: Some("10".into()), face: Some("Verdana".into()), ..Default::default() }).unwrap();
    for part in [None, Some(Part::Legend), Some(Part::Axis(axes[0]))] {
        assert_eq!((look(part).size.as_deref(), look(part).face.as_deref()), (Some("10"), Some("Verdana")), "{part:?}");
    }
    assert_eq!(look(Some(Part::Title)).size.as_deref(), Some("12"));
}

/// Format Trendline and Format Error Bars change what is there, keep its look, and the file has it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__trendlines_and_error_bars_are_changed_after_they_are_made() {
    use calc_skin::{ChartErrorBarsFormat as Bars, ChartTrendlineFormat as Line, ErrorBarAmount as Amount, ErrorBarSides as Sides, ErrorBars, Trendline, TrendlineKind as Trend};
    let open = |bytes: Vec<u8>| {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = std::rc::Rc::new(std::cell::RefCell::new(session));
        let runtime = calc_host::automation::HostRuntime::new();
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local())).unwrap();
        let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
        (runtime, session, host, sheet)
    };
    let facts_of = |of: &_, sheet| *read_objects(of, sheet).charts.pop().unwrap().design.unwrap();
    for (kind, points) in [(ChartChoice::Column, false), (ChartChoice::Line, false), (ChartChoice::Scatter, true)] {
        let (_runtime, session, host, sheet) = open(blank_package());
        let connection = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let number = std::cell::Cell::new(0);
        let run = |change: ModelChange| {
            number.set(number.get() + 1);
            let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
            let done = connection.commit(revised(number.get(), stamp, change));
            while host.advance() {}
            done
        };
        for (row, texts) in [["X", "Y", "Off"], ["1", "10", "2"], ["2", "14", "1"], ["3", "13", "3"], ["4", "21", "4"]].iter().enumerate() {
            for (column, text) in texts.iter().enumerate() {
                run(ModelChange::Enter { at: at(row as u32 + 1, column as u32 + 1), text: (*text).into(), over: false }).unwrap();
            }
        }
        run(ModelChange::InsertChart { selected: Area(at(1, if points { 1 } else { 2 }), at(5, 2)), chart: kind, shown: Area(at(7, 1), at(30, 12)), by_rows: None }).unwrap();
        let facts = || facts_of(&connection, sheet);
        let SourceRef::Object { name, .. } = read_objects(&connection, sheet).charts[0].source.clone() else { panic!("a chart is an object") };
        let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
        let picture = |of: &_, sheet| {
            use base64::Engine as _;
            let url = read_objects(of, sheet).charts.pop().unwrap().image.data_url;
            String::from_utf8(base64::engine::general_purpose::STANDARD.decode(url.split_once("base64,").unwrap().1).unwrap()).unwrap()
        };

        // Trendlines.
        let line = |kind| Line { kind, forward: None, backward: None, intercept: None, equation: false, r_squared: false, name: None };
        let format = |place, format: Line| edit(ChartEdit::TrendlineFormat { series: 0, line: place, format: Box::new(format) });
        assert!(format(0, line(Trend::Linear)).is_err(), "there is none yet");
        for kind in [Trend::Linear, Trend::Exponential] {
            edit(ChartEdit::Trendline(Some(Trendline { series: 0, kind, forward: None, backward: None, intercept: None }))).unwrap();
        }
        assert_eq!(facts().series[0].trendline_formats, [line(Trend::Linear), line(Trend::Exponential)], "{kind:?}");
        let plain = picture(&connection, sheet);
        let wanted = Line { forward: Some("1".into()), intercept: Some("5".into()), equation: true, r_squared: true, name: Some("Best guess".into()), ..line(Trend::Polynomial(3)) };
        format(0, wanted.clone()).unwrap();
        assert_eq!(facts().series[0].trendline_formats, [wanted.clone(), line(Trend::Exponential)], "{kind:?}");
        assert_ne!(picture(&connection, sheet), plain, "{kind:?}");
        // A moving average has no equation and no intercept.
        format(1, Line { equation: true, intercept: Some("1".into()), ..line(Trend::MovingAverage(3)) }).unwrap();
        assert_eq!(facts().series[0].trendline_formats[1], line(Trend::MovingAverage(3)), "{kind:?}");
        for wrong in [line(Trend::Polynomial(7)), line(Trend::MovingAverage(5)), Line { forward: Some("-1".into()), ..line(Trend::Linear) }, Line { intercept: Some("a".into()), ..line(Trend::Linear) }] {
            assert!(format(0, wrong.clone()).is_err(), "{kind:?} {wrong:?}");
        }
        assert!(format(2, line(Trend::Linear)).is_err());

        // Error bars.
        let bars = |sides, caps, amount| Bars { sides, caps, amount };
        let set = |horizontal, format: Bars| edit(ChartEdit::ErrorBarsFormat { series: 0, horizontal, format: Box::new(format) });
        let custom = |plus: &str, minus: &str| Amount::Custom { plus: plus.into(), minus: minus.into() };
        assert!(set(false, bars(Sides::Both, true, Amount::StandardError)).is_err());
        edit(ChartEdit::ErrorBars(Some(ErrorBars::Percentage))).unwrap();
        let usual = bars(Sides::Both, true, Amount::Percentage("5".into()));
        let read = || {
            let series = facts().series.remove(0);
            (series.error_bars.map(|bars| *bars), series.horizontal_error_bars.map(|bars| *bars))
        };
        assert_eq!(read(), (Some(usual.clone()), points.then(|| usual.clone())), "{kind:?}");
        let mut seen = vec![picture(&connection, sheet)];
        for wanted in [
            bars(Sides::Plus, false, Amount::Fixed("2.5".into())), bars(Sides::Minus, true, Amount::StandardDeviation("2".into())), bars(Sides::Both, true, Amount::StandardError),
            bars(Sides::Both, true, custom("Sheet1!$C$2:$C$5", "{1,1,2,2}")), bars(Sides::Plus, true, custom("Sheet1!$C$2:$C$5", "")),
        ] {
            set(false, wanted.clone()).unwrap_or_else(|refused| panic!("{kind:?} {wanted:?}: {refused:?}"));
            assert_eq!(read(), (Some(wanted.clone()), points.then(|| usual.clone())), "{kind:?}");
            let drawn = picture(&connection, sheet);
            assert!(!seen.contains(&drawn), "{kind:?} {wanted:?}");
            seen.push(drawn);
        }
        for wrong in [custom("", ""), custom("Sheet1!$C$2:$C$4", ""), custom("nowhere", ""), Amount::Fixed("-1".into()), Amount::Fixed(String::new())] {
            assert!(set(false, bars(Sides::Plus, true, wrong.clone())).is_err(), "{kind:?} {wrong:?}");
        }
        assert_eq!(set(true, bars(Sides::Plus, true, Amount::Fixed("0.5".into()))).is_ok(), points, "{kind:?}");

        // The file has it all.
        let mut bytes = Vec::new();
        session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        let (_other, again, second, there) = open(bytes);
        let reopened = port(&second);
        assert_eq!(facts_of(&reopened, there).series, facts().series.iter().cloned().map(|mut series| {
            for area in [&mut series.name_cells, &mut series.category_cells, &mut series.value_cells].into_iter().flatten() {
                (area.0.0, area.0.1, area.1.0, area.1.1) = (there.0, there.1, there.0, there.1);
            }
            series
        }).collect::<Vec<_>>(), "{kind:?}");
        assert_eq!(picture(&reopened, there), picture(&connection, sheet), "{kind:?}");
        // And a chart of a file is changed in its file.
        let stamp = reopened.ask(query::Geometry { sheet: there }.request(), BUDGET).unwrap().stamp;
        let change = ChartEdit::ErrorBarsFormat { series: 0, horizontal: false, format: Box::new(bars(Sides::Both, false, custom("Sheet1!$C$2:$C$5", "Sheet1!$C$2:$C$5"))) };
        reopened.commit(revised(1, stamp, ModelChange::ChangeChart { sheet: there, name: name.clone(), change })).unwrap();
        while second.advance() {}
        let mut bytes = Vec::new();
        again.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        let (_third, _, third, last) = open(bytes);
        let held = facts_of(&port(&third), last).series.remove(0);
        assert_eq!(*held.error_bars.unwrap(), bars(Sides::Both, false, custom("Sheet1!$C$2:$C$5", "Sheet1!$C$2:$C$5")), "{kind:?}");
        assert_eq!(held.trendline_formats[0], wanted, "{kind:?}");
    }
}

/// Shape Fill and Shape Outline draw the chosen part of a chart in another way, Chart Styles and Change Colors the whole
/// of it, and Reset to Match Style takes the first back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__a_chart_and_its_parts_take_colors_lines_and_styles() {
    use base64::Engine as _;
    use calc_skin::{ChartLook as Look, ChartPart as Part, FormatColor, LegendPlace, LineDash, PartColor};
    let (host, sheet) = workbook();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let connection = port(&host);
    let stamp = || connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let rows = [["Month", "North", "South"], ["Jan", "10", "20"], ["Feb", "30", "40"], ["Mar", "5", "6"]];
    let cells = rows.iter().enumerate().flat_map(|(row, texts)| texts.iter().enumerate().map(move |(column, text)| (row as u32 + 1, column as u32 + 1, *text)));
    let mut data = batch(1, cells.map(|(row, column, text)| enter(at(row, column), text)).collect());
    let now = stamp();
    (data.workbook, data.base) = (Some(now.workbook), Some(now.model));
    connection.commit(data).unwrap();
    while host.advance() {}
    let number = std::cell::Cell::new(1);
    let run = |change: ModelChange| {
        number.set(number.get() + 1);
        let done = connection.commit(revised(number.get(), stamp(), change));
        while host.advance() {}
        done
    };
    let undo = || {
        connection.run(Operation::Undo).unwrap();
        while host.advance() {}
    };
    run(ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: ChartChoice::Line, shown: Area(at(6, 1), at(30, 12)), by_rows: None }).unwrap();
    let chart = || read_objects(&connection, sheet).charts.remove(0);
    let picture = || {
        let url = chart().image.data_url;
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(url.split_once("base64,").unwrap().1).unwrap()).unwrap()
    };
    let SourceRef::Object { name, .. } = chart().source else { panic!("a chart is an object") };
    let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
    edit(ChartEdit::Title(Some("Sales".into()))).unwrap();
    edit(ChartEdit::Labels(Some(LabelPlace::Above))).unwrap();
    edit(ChartEdit::ErrorBars(Some(calc_skin::ErrorBars::Percentage))).unwrap();
    edit(ChartEdit::UpDownBars(true)).unwrap();
    let line = calc_skin::Trendline { series: 1, kind: calc_skin::TrendlineKind::Linear, forward: None, backward: None, intercept: None };
    edit(ChartEdit::Trendline(Some(line))).unwrap();
    edit(ChartEdit::AxisTitle { axis: calc_skin::ChartSide::Vertical, title: Some("Tons".into()) }).unwrap();
    let axes = chart().design.unwrap().axes;
    let (flat, upright) = (axes[0].id, axes[1].id);
    let whole = picture();
    let red = Some(FormatColor::Rgb([0xC1, 0x02, 0x03]));
    let filled = [None, Some(Part::Title), Some(Part::Legend), Some(Part::PlotArea), Some(Part::AxisTitle(upright)), Some(Part::Labels(0)), Some(Part::UpDownBars)];
    let lines = [Part::Series(1), Part::Point { series: 0, point: 1 }, Part::Axis(flat), Part::Gridlines { axis: upright, minor: false }, Part::ErrorBars(0), Part::Trendline { series: 1, line: 0 }];
    let count = |picture: &str| picture.matches("#C10203").count() + picture.matches("#c10203").count();
    for part in filled {
        edit(ChartEdit::Look { part, look: Look::Fill(red) }).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        assert!(count(&picture()) > 0, "{part:?} is filled: {}", picture());
        edit(ChartEdit::MatchStyle(part)).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        assert_eq!(picture(), whole, "{part:?} looks as it did at first");
        undo();
        undo();
        assert_eq!(picture(), whole, "{part:?}");
    }
    for part in filled.into_iter().chain(lines.map(Some)) {
        edit(ChartEdit::Look { part, look: Look::Outline(red) }).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        let once = picture();
        assert!(count(&once) > 0, "{part:?} has an outline: {once}");
        edit(ChartEdit::Look { part, look: Look::OutlineWidth(20) }).unwrap();
        let wide = picture();
        assert_ne!(wide, once, "{part:?} is wider");
        edit(ChartEdit::Look { part, look: Look::OutlineDash(LineDash::Dash) }).unwrap();
        assert_ne!(picture(), wide, "{part:?} is dashed");
        edit(ChartEdit::Look { part, look: Look::Outline(None) }).unwrap();
        // The trendline of a series keeps the color that the line had.
        let left = count(&picture());
        assert!(if part == Some(Part::Series(1)) { left < count(&once) } else { left == 0 }, "{part:?} has none: {left}");
        edit(ChartEdit::MatchStyle(part)).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        assert_eq!(picture(), whole, "{part:?} looks as it did at first");
        for _ in 0..5 {
            undo();
        }
        assert_eq!(picture(), whole, "{part:?}");
    }
    assert!(edit(ChartEdit::Look { part: Some(Part::Axis(flat)), look: Look::Fill(red) }).is_err(), "a line has no inside");
    // Format Chart Element: what each part looks like is known, changes in one step, and each piece of it can be
    // automatic again.
    edit(ChartEdit::Lines(calc_skin::ChartLines::Drop)).unwrap();
    edit(ChartEdit::DataTable(Some(true))).unwrap();
    edit(ChartEdit::Gridlines { axis: calc_skin::ChartSide::Vertical, minor: true, shown: true }).unwrap();
    let (more, looks) = (picture(), || chart().design.unwrap().looks);
    let made = looks();
    let gridlines = |minor| Some(Part::Gridlines { axis: upright, minor });
    let known: Vec<_> = made.iter().map(|look| (look.part, look.fill.is_some())).collect();
    assert_eq!(known, [
        (None, true), (Some(Part::PlotArea), true), (Some(Part::Title), true), (Some(Part::Legend), true), (Some(Part::AxisTitle(upright)), true),
        (Some(Part::DataTable), false), (gridlines(false), false), (gridlines(true), false), (Some(Part::DropLines), false), (Some(Part::UpDownBars), true),
    ]);
    for was in &made {
        let (part, inside) = (was.part, was.fill.is_some());
        assert_eq!((was.fill.is_none_or(|fill| fill == PartColor::Automatic), was.line), (true, PartColor::Automatic), "{part:?}");
        let blue = Some(FormatColor::Rgb([1, 2, 0xC4]));
        let mut wanted = vec![Look::Outline(blue), Look::OutlineWidth(9), Look::OutlineDash(LineDash::LgDash)];
        wanted.extend(inside.then_some(Look::Fill(red)));
        edit(ChartEdit::PartFormat { part, looks: wanted, legend: None }).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        let now = looks().into_iter().find(|look| look.part == part).unwrap();
        assert_eq!(now, calc_skin::ChartPartLook {
            part,
            fill: inside.then_some(PartColor::Solid([0xC1, 2, 3])),
            line: PartColor::Solid([1, 2, 0xC4]),
            width: Some("2.25".into()),
            dash: Some(LineDash::LgDash),
        });
        let mut back = vec![Look::OutlineAutomatic, Look::OutlineWidthAutomatic, Look::OutlineDash(LineDash::Solid)];
        back.extend(inside.then_some(Look::FillAutomatic));
        edit(ChartEdit::PartFormat { part, looks: back, legend: None }).unwrap();
        assert_eq!(picture(), more, "{part:?} looks as it did at first");
        assert_eq!(looks().iter().find(|look| look.part == part), Some(was));
        edit(ChartEdit::PartFormat { part, looks: vec![Look::Outline(None)], legend: None }).unwrap();
        assert_eq!(looks().iter().find(|look| look.part == part).unwrap().line, PartColor::None);
        for _ in 0..3 {
            undo();
        }
        assert_eq!(picture(), more, "each was one step: {part:?}");
    }
    let format = |place, over| edit(ChartEdit::PartFormat { part: Some(Part::Legend), looks: vec![Look::Fill(red)], legend: Some((place, over)) });
    format(LegendPlace::Left, true).unwrap();
    let design = chart().design.unwrap();
    assert_eq!((design.legend, design.legend_over), (Some(LegendPlace::Left), true));
    let over = picture();
    undo();
    format(LegendPlace::Left, false).unwrap();
    assert_ne!(picture(), over, "a legend beside the plot takes room");
    undo();
    assert_eq!(picture(), more);
    edit(ChartEdit::PartFormat { part: gridlines(false), looks: vec![Look::Fill(red)], legend: None }).unwrap_err();
    for _ in 0..3 {
        undo();
    }
    assert_eq!(picture(), whole);
    // A color of the theme stays one: darker by half.
    edit(ChartEdit::Look { part: None, look: Look::Fill(Some(FormatColor::Theme { index: 4, tint: -16_384 })) }).unwrap();
    assert_ne!(picture(), whole);
    undo();

    // The galleries offer the chart's own styles, with its picture in each, and the palettes.
    let styles = ask(&connection, query::ChartStylesOf { sheet, name: name.clone() });
    let labels: Vec<_> = styles.styles.iter().map(|style| (style.label.as_str(), style.picture.as_ref().and_then(|picture| picture.get(..4)))).collect();
    assert!(labels.len() > 5 && labels[0].0 == "Style 1" && labels.iter().all(|(_, picture)| *picture == Some("<svg")), "{labels:?}");
    let mut seen = std::collections::BTreeSet::new();
    for style in &styles.styles {
        edit(ChartEdit::Style(style.name.parse().unwrap())).unwrap();
        assert_eq!(Some(picture()), style.picture, "{} looks as its picture", style.label);
        seen.insert(picture());
        assert_eq!(ask(&connection, query::ChartStylesOf { sheet, name: name.clone() }).chosen.as_ref(), Some(&style.name));
        undo();
    }
    assert!(seen.len() + 1 >= styles.styles.len(), "the styles differ");
    // Quick Layout does the same with the parts.
    let layouts = ask(&connection, query::ChartLayoutsOf { sheet, name: name.clone() });
    assert_eq!(layouts.styles.len(), 12);
    let mut seen = std::collections::BTreeSet::new();
    // Format Data Series and Format Data Labels.
    let series = |at: usize| chart().design.unwrap().series[at].clone();
    let before = (series(0), picture());
    let mut wanted = *before.0.format.clone().unwrap();
    assert_eq!((wanted.gap, wanted.smooth, wanted.marker.as_ref().unwrap().shape.as_str()), (None, Some(false), "none"));
    (wanted.smooth, wanted.marker) = (Some(true), Some(calc_skin::ChartMarkerFormat { shape: "diamond".into(), size: Some(12) }));
    edit(ChartEdit::SeriesFormat { series: 0, format: Box::new(wanted.clone()) }).unwrap();
    assert_eq!(series(0).format.as_deref(), Some(&wanted));
    assert_ne!(picture(), before.1);
    undo();
    let mut said = *before.0.labels.clone().unwrap();
    assert_eq!((said.value, said.category, said.place), (true, false, LabelPlace::Above));
    (said.category, said.separator, said.place, said.number_format) = (true, Some("; ".into()), LabelPlace::Below, Some("0.0".into()));
    edit(ChartEdit::LabelsFormat { series: None, format: Box::new(said.clone()) }).unwrap();
    assert_eq!([0, 1].map(|at| series(at).labels), [Some(Box::new(said.clone())), Some(Box::new(said.clone()))]);
    assert!(picture().contains("Jan; 10.0"), "{}", picture());
    undo();
    edit(ChartEdit::LabelsFormat { series: None, format: Box::new(calc_skin::ChartLabelsFormat { value: false, category: false, ..said }) }).unwrap_err();
    assert_eq!((series(0), picture()), before);
    // One label alone goes, moves, turns red and says something else.
    let before = picture();
    let one = Part::Label { series: 1, point: 1 };
    edit(ChartEdit::MoveLabel { series: 1, point: 1, by: [100_000, 50_000] }).unwrap();
    let place = |picture: &str| {
        let label = picture.split("data-series=\"1\" data-point=\"1\" x=\"").nth(1).unwrap();
        let mut numbers = label.split('"');
        [numbers.next().unwrap().parse::<f64>().unwrap(), numbers.nth(1).unwrap().parse().unwrap()]
    };
    let (was, now) = (place(&before), place(&picture()));
    assert!((now[0] - was[0] - 48.).abs() < 1. && (now[1] - was[1] - 14.4).abs() < 1., "{was:?} {now:?}");
    undo();
    edit(ChartEdit::Text { part: one, text: "Best".into() }).unwrap();
    assert!(picture().contains(">Best<") && picture().matches("chart-value-label").count() == 6);
    edit(ChartEdit::Text { part: one, text: String::new() }).unwrap();
    assert_eq!(picture(), before);
    undo();
    undo();
    edit(ChartEdit::Look { part: Some(one), look: Look::Fill(red) }).unwrap();
    assert_eq!(count(&picture()), 1);
    edit(ChartEdit::MatchStyle(Some(one))).unwrap();
    assert_eq!(picture(), before);
    undo();
    undo();
    edit(ChartEdit::Remove(one)).unwrap();
    assert_eq!(picture().matches("chart-value-label").count(), 5);
    undo();
    assert_eq!(picture(), before);
    // Format Axis: the bounds and steps someone says are those drawn, and an empty box is automatic again.
    let format = || *chart().design.unwrap().axes.iter().find(|axis| axis.id == upright).unwrap().format.clone().unwrap();
    let before = (format(), picture());
    assert_eq!(before.0.drawn, Some(["0", "45", "5"].map(str::to_owned)));
    let mut wanted = calc_skin::ChartAxisFormat { drawn: None, ..before.0.clone() };
    (wanted.minimum, wanted.maximum, wanted.major) = (Some("-20".into()), Some("100".into()), Some("40".into()));
    (wanted.reversed, wanted.minor_marks, wanted.labels, wanted.number_format) = (true, calc_skin::AxisMarks::Cross, calc_skin::AxisLabels::High, Some("0.0".into()));
    edit(ChartEdit::AxisFormat { axis: upright, format: Box::new(wanted.clone()) }).unwrap();
    assert_eq!(format(), calc_skin::ChartAxisFormat { drawn: Some(["-20", "100", "40"].map(str::to_owned)), ..wanted.clone() });
    assert_ne!(picture(), before.1);
    wanted.minimum = Some("200".into());
    edit(ChartEdit::AxisFormat { axis: upright, format: Box::new(wanted) }).unwrap_err();
    undo();
    assert_eq!((format(), picture()), before);
    // A part that was dragged stands there until the legend gets a side again.
    let legend = || edit(ChartEdit::Legend(Some(calc_skin::LegendPlace::Bottom))).unwrap();
    legend();
    let level = picture();
    for part in [Part::Title, Part::Legend, Part::PlotArea, Part::AxisTitle(upright)] {
        edit(ChartEdit::Place { part, place: [100_000, 400_000, 300_000, 350_000] }).unwrap_or_else(|refused| panic!("{part:?}: {refused:?}"));
        assert_ne!(picture(), level, "{part:?} was moved");
        if part == Part::Legend {
            legend();
        } else {
            undo();
        }
        assert_eq!(picture(), level, "{part:?} stands where it did");
    }
    edit(ChartEdit::Place { part: Part::Legend, place: [900_000, 0, 200_000, 100_000] }).unwrap_err();
    edit(ChartEdit::Place { part: Part::Series(0), place: [0, 0, 200_000, 100_000] }).unwrap_err();
    for layout in &layouts.styles {
        edit(ChartEdit::Layout(layout.name.parse().unwrap())).unwrap_or_else(|refused| panic!("{}: {refused:?}", layout.label));
        assert_eq!(Some(picture()), layout.picture, "{} looks as its picture", layout.label);
        assert_eq!(matches!(chart().design.unwrap().data_table, Some(calc_skin::DataTableFacts::LegendKeys)), layout.name == "5");
        seen.insert(picture());
        undo();
    }
    assert_eq!(seen.len(), 12);
    assert!(edit(ChartEdit::Layout(13)).is_err());
    let palettes = ask(&connection, query::ChartColorsOf { sheet, name: name.clone() });
    assert_eq!(palettes.styles.len(), 17);
    assert_eq!((palettes.styles[0].label.as_str(), palettes.styles[4].label.as_str(), palettes.styles[16].label.as_str()), ("Colorful Palette 1", "Monochromatic Palette 1", "Monochromatic Palette 13"));
    for palette in &palettes.styles[1..] {
        let before = picture();
        edit(ChartEdit::Colors(palette.name.parse().unwrap())).unwrap();
        assert_ne!(picture(), before, "{}", palette.label);
        undo();
    }
    assert!(edit(ChartEdit::Style(9999)).is_err() && edit(ChartEdit::Colors(9)).is_err());

    // A new chart of any kind looks as its style says, so a reset of the whole of it changes nothing.
    use ChartChoice as Kind;
    for kind in [
        Kind::Column, Kind::ColumnStacked, Kind::Bar, Kind::Area, Kind::Pie, Kind::Doughnut, Kind::Scatter, Kind::Combo, Kind::Radar, Kind::RadarFilled,
        Kind::Bubble, Kind::Treemap, Kind::Waterfall, Kind::Funnel,
    ] {
        undo();
        run(ModelChange::InsertChart { selected: Area(at(1, 1), at(4, 3)), chart: kind, shown: Area(at(6, 1), at(30, 12)), by_rows: None }).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
        let made = picture();
        let SourceRef::Object { name, .. } = chart().source else { panic!("a chart is an object") };
        let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
        edit(ChartEdit::Look { part: None, look: Look::Fill(red) }).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
        edit(ChartEdit::MatchStyle(None)).unwrap_or_else(|refused| panic!("{kind:?}: {refused:?}"));
        assert_eq!(picture(), made, "{kind:?}");
        undo();
        undo();
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__shapes_and_charts_are_deleted_and_moved_together() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/layers.xlsx"));
    let connection = port(&host);
    let stamp = || connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let names = |objects: &WorksheetObjects| {
        let charts = objects.charts.iter().map(|chart| match &chart.source {
            SourceRef::Object { name, .. } => name.clone(),
            _ => String::new(),
        });
        charts.chain(objects.drawings.iter().map(|drawing| drawing.name.clone())).collect::<Vec<_>>()
    };
    let before = names(&read_objects(&connection, sheet));
    let first = before[0].clone();
    let done = connection.commit(revised(1, stamp(), ModelChange::DeleteObjects { sheet, names: vec!["Badge".into(), first.clone(), "Panel".into()] }));
    done.unwrap();
    while host.advance() {}
    let left = names(&read_objects(&connection, sheet));
    assert_eq!(left, before[1..2]);
    connection.run(Operation::Undo).unwrap();
    assert_eq!(names(&read_objects(&connection, sheet)), before);
    // One name that is not there leaves all of them.
    let done = connection.commit(revised(2, stamp(), ModelChange::DeleteObjects { sheet, names: vec!["Badge".into(), "Nothing".into()] }));
    assert!(matches!(done, Err(Refusal::Excel { .. })), "{done:?}");
    assert_eq!(names(&read_objects(&connection, sheet)), before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__shapes_text_boxes_lines_and_pictures_are_inserted_and_changed() {
    use calc_skin::{DrawingEdit, FormatColor, NewDrawing};
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/layers.xlsx"));
    let frame = |x: f64| ObjectFrame::Absolute { x, y: 40.0, width: 96.0, height: 48.0 };
    let connection = port(&host);
    let batch = std::cell::Cell::new(0);
    let run = |change| {
        batch.set(batch.get() + 1);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(batch.get(), stamp, change));
        while host.advance() {}
        done
    };
    let insert = |drawing, x| run(ModelChange::InsertDrawing { sheet, drawing, frame: frame(x) });
    let change = |names: &[&str], change| {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        run(ModelChange::ChangeDrawings { sheet, names, change })
    };
    let drawings = || {
        let mut drawings = read_objects(&port(&host), sheet).drawings;
        drawings.sort_by_key(|drawing| drawing.layer);
        drawings
    };
    let held: Vec<String> = drawings().into_iter().map(|drawing| drawing.name).collect();
    let top = read_objects(&port(&host), sheet).drawings.iter().map(|drawing| drawing.layer).max().unwrap();

    insert(NewDrawing::Shape { geometry: "ellipse".into(), caption: "Oval".into() }, 10.0).unwrap();
    insert(NewDrawing::TextBox, 120.0).unwrap();
    insert(NewDrawing::Line { start_arrow: false, end_arrow: true, flip_horizontal: true, flip_vertical: false }, 230.0).unwrap();
    let dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    insert(NewDrawing::Picture { data_url: dot.into(), description: Some("dot.png".into()) }, 340.0).unwrap();
    for wrong in [
        NewDrawing::Shape { geometry: "blob".into(), caption: "Blob".into() },
        NewDrawing::Picture { data_url: "data:text/plain;base64,QQ==".into(), description: None },
        NewDrawing::Picture { data_url: "http://example.com/a.png".into(), description: None },
    ] {
        assert!(matches!(insert(wrong, 1.0), Err(Refusal::Excel { .. })));
    }
    let new: Vec<_> = drawings().split_off(held.len());
    let names: Vec<String> = new.iter().map(|drawing| drawing.name.clone()).collect();
    let [oval, text, arrow, picture] = [0, 1, 2, 3].map(|index| names[index].as_str());
    assert!(new.iter().all(|drawing| drawing.layer > top));
    assert_eq!(new.iter().map(|drawing| drawing.kind).collect::<Vec<_>>(), [DrawingKind::Shape, DrawingKind::TextBox, DrawingKind::Connector, DrawingKind::Picture]);
    assert!(oval.starts_with("Oval ") && text.starts_with("TextBox ") && arrow.starts_with("Straight Arrow ") && picture.starts_with("Picture "), "{names:?}");
    assert!(new[2].flip_horizontal && new[0].appearance.is_some() && new[3].picture.as_ref().unwrap().data_url.as_deref() == Some(dot));

    // The two selected ones keep their order, wherever they go.
    let order = || drawings().into_iter().map(|drawing| drawing.name).collect::<Vec<_>>();
    change(&[oval, text], DrawingEdit::BringForward).unwrap();
    assert_eq!(order()[held.len()..], [arrow, oval, text, picture]);
    change(&[text, oval], DrawingEdit::BringToFront).unwrap();
    assert_eq!(order()[held.len()..], [arrow, picture, oval, text]);
    change(&[oval, text], DrawingEdit::SendToBack).unwrap();
    assert_eq!(order()[..2], [oval, text]);
    change(&[text, oval], DrawingEdit::BringToFront).unwrap();
    change(&[picture], DrawingEdit::SendBackward).unwrap();
    assert_eq!(order()[held.len()..], [picture, arrow, oval, text]);

    let find = |name: &str| drawings().into_iter().find(|drawing| drawing.name == name).unwrap();
    change(&[oval], DrawingEdit::Turn(-90)).unwrap();
    assert_eq!(find(oval).rotation, 270 * 60_000);
    change(&[oval], DrawingEdit::Turn(90)).unwrap();
    change(&[oval], DrawingEdit::FlipVertical).unwrap();
    assert!(find(oval).flip_vertical && find(oval).rotation == 0);
    change(&[text], DrawingEdit::Text("Plan\nand facts".into())).unwrap();
    assert_eq!(find(text).text, Some(vec!["Plan".into(), "and facts".into()]));
    let before = find(oval).appearance;
    change(&[oval, arrow, picture], DrawingEdit::Fill(Some(FormatColor::Theme { index: 5, tint: 13_107 }))).unwrap();
    change(&[oval, arrow], DrawingEdit::Outline(Some(FormatColor::Rgb([255, 0, 0])))).unwrap();
    change(&[oval], DrawingEdit::OutlineWidth(12)).unwrap();
    assert_ne!(find(oval).appearance, before);
    assert!(change(&[oval, "Nothing"], DrawingEdit::Fill(None)).is_err());

    // Dashes for every object, arrowheads for lines alone.
    change(&[oval, arrow, picture], DrawingEdit::OutlineDash(calc_skin::LineDash::LgDashDot)).unwrap();
    change(&[oval, arrow], DrawingEdit::Arrows { start: true, end: false }).unwrap();
    host.with_session(SelectionCause::Open, |session| {
        let shapes = session.host().shapes(session.host().sheets()[0].id());
        let line = |name: &str| &shapes.iter().find(|shape| shape.name == name).unwrap().line;
        assert!([oval, arrow, picture].iter().all(|name| line(name).dash.as_deref() == Some("lgDashDot")));
        assert_eq!((line(arrow).head.is_some(), line(arrow).tail.is_some(), line(oval).head.is_some()), (true, false, false));
    });

    change(&[oval, text], DrawingEdit::Group).unwrap();
    let group = drawings().pop().unwrap();
    assert_eq!((group.kind, group.children.len()), (DrawingKind::Group, 2));
    let saved = |host: &SkinHost| {
        let mut saved = Vec::new();
        host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
        let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let shapes = again.host().shapes(again.host().sheets()[0].id()).to_vec();
        shapes.into_iter().map(|shape| (shape.name, shape.children.len())).collect::<Vec<_>>()
    };
    assert_eq!(saved(&host).last(), Some(&(group.name.clone(), 2)));
    change(&[&group.name], DrawingEdit::Ungroup).unwrap();
    assert_eq!(saved(&host)[held.len()..].iter().map(|(name, _)| name).collect::<Vec<_>>(), [picture, arrow, oval, text]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__alt_text_of_shapes_pictures_and_charts_stays_in_the_file() {
    use calc_skin::{DrawingEdit, NewDrawing};
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/layers.xlsx"));
    let connection = port(&host);
    let batch = std::cell::Cell::new(0);
    let run = |change| {
        batch.set(batch.get() + 1);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(batch.get(), stamp, change));
        while host.advance() {}
        done
    };
    let described = |host: &SkinHost, sheet| {
        let objects = read_objects(&port(host), sheet);
        let charts = objects.charts.into_iter().map(|chart| match chart.source {
            SourceRef::Object { name, .. } => (name, chart.description),
            other => panic!("{other:?}"),
        });
        charts.chain(objects.drawings.into_iter().map(|drawing| (drawing.name, drawing.description))).collect::<std::collections::BTreeMap<_, _>>()
    };
    let describe = |names: &[&str], text: &str| {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        run(ModelChange::ChangeDrawings { sheet, names, change: DrawingEdit::AltText(text.into()) })
    };
    let chart = read_objects(&connection, sheet).charts.into_iter().find_map(|chart| match chart.source {
        SourceRef::Object { name, .. } => Some(name),
        _ => None,
    }).unwrap();
    let frame = ObjectFrame::Absolute { x: 10.0, y: 40.0, width: 96.0, height: 48.0 };
    run(ModelChange::InsertDrawing { sheet, drawing: NewDrawing::Shape { geometry: "ellipse".into(), caption: "Oval".into() }, frame }).unwrap();
    let oval = described(&host, sheet).into_keys().find(|name| name.starts_with("Oval ")).unwrap();

    // An object of the file, a chart of the file and a new object.
    let text = "Sales \"up\" & <rising>\nsince March";
    for name in ["Badge", &chart, &oval] {
        describe(&[name], text).unwrap();
        assert_eq!(described(&host, sheet)[name].as_deref(), Some(text), "{name}");
    }
    connection.run(Operation::Undo).unwrap();
    assert_eq!(described(&host, sheet)[&oval], None);
    connection.run(Operation::Redo).unwrap();
    assert!(describe(&["Badge", &oval], "two").is_err());
    assert!(describe(&["Nothing"], "none").is_err());

    let mut saved = Vec::new();
    host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let (again, own) = object_fixture(&saved);
    let kept = described(&again, own);
    assert!(["Badge", &chart, &oval].iter().all(|name| kept[*name].as_deref() == Some(text)), "{kept:?}");
    // Empty text takes it away.
    describe(&["Badge"], "").unwrap();
    assert_eq!(described(&host, sheet)["Badge"], None);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__a_typed_formula_gets_the_closing_parentheses_it_lacks() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let typed = |row, text: &str| ModelChange::Enter { at: at(row), text: text.into(), over: false };
    let formula = |row| host.with_session(SelectionCause::Open, |session| match session.host().model().cell(at(row).cell().unwrap()) {
        Some(calc_host::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
        other => panic!("{other:?}"),
    });
    operator.commit(revised(1, stamp(), typed(1, "=SUM(1,2"))).unwrap();
    operator.commit(revised(2, stamp(), typed(2, "=ROUND(SUM(1,2)*(3+4"))).unwrap();
    assert_eq!([formula(1), formula(2)], ["SUM(1,2)", "ROUND(SUM(1,2)*(3+4))"]);
    // Anything else that is wrong is refused as before.
    assert!(operator.commit(revised(3, stamp(), typed(3, "=SUM(1,2*"))).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__reviewed_cells_are_listed_row_by_row_with_their_kind() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let note = || ReviewChange::NewNote { author: "A".into(), text: "note".into(), shown: false };
    let comment = ReviewChange::Comment { author: "A".into(), text: "hello".into(), timestamp: "2026-12-23T10:00:00.000Z".into(), reply: false };
    for (number, (at, change)) in (1..).zip([(at(5, 1), note()), (at(2, 3), comment), (at(2, 1), note())]) {
        operator.commit(revised(number, stamp(), ModelChange::ReviewCell { at, change })).unwrap();
    }
    let found = ask(&operator, query::AllReviewedCells {}).cells;
    assert_eq!(found.iter().map(|cell| (cell.at, cell.threaded)).collect::<Vec<_>>(),
        [(at(2, 1), false), (at(2, 3), true), (at(5, 1), false)]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__goal_seek_enters_the_number_it_finds_or_nothing() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let mut data = batch(1, vec![enter(at(1), "3"), enter(at(2), "=A1*2+1"), enter(at(3), "=ABS(A1)+1"), enter(at(4), "text")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    while host.advance() {}
    let number = |row| {
        while host.advance() {}
        ask(&operator, query::Cells { interest: Interest::Area(Area(at(row), at(row))) }).cells[0].text.parse::<f64>().unwrap()
    };
    let seek = |number, target, goal: &str, changing| {
        operator.commit(revised(number, stamp(), ModelChange::GoalSeek { target, goal: goal.into(), changing, found: None }))
    };
    seek(2, at(2), "21", at(1)).unwrap();
    assert!((number(1) - 10.0).abs() < 0.001 && (number(2) - 21.0).abs() < 0.001, "{} {}", number(1), number(2));
    operator.run(Operation::Undo).unwrap();
    assert_eq!((number(1), number(2)), (3.0, 7.0));
    // No number makes it negative: nothing changes, and Excel's words say so.
    let before = stamp();
    assert!(matches!(seek(3, at(3), "-5", at(1)), Err(Refusal::Excel { reason }) if reason.contains("may not have found a solution")));
    assert!(seek(4, at(1), "5", at(4)).is_err());
    assert!(seek(5, at(2), "5", at(4)).is_err());
    assert!(seek(6, at(2), "abc", at(1)).is_err());
    assert_eq!((stamp().model, number(1)), (before.model, 3.0));
}

/// An add-in's function that adds one, and makes itself volatile when told to.
#[derive(Debug)]
struct OneMore {
    volatile: bool,
    calls: std::rc::Rc<std::cell::Cell<u32>>,
}

impl calc_func::UserFunction for OneMore {
    fn call(&self, _: &[calc_host::value::CalcValue]) -> Result<calc_host::value::CalcValue, String> {
        Err("it needs its context".into())
    }
    fn call_with_context(
        &self,
        arguments: &[calc_host::value::CalcValue],
        context: &mut dyn calc_func::UserFunctionContext,
    ) -> Result<calc_host::value::CalcValue, String> {
        self.calls.set(self.calls.get() + 1);
        if self.volatile {
            context.set_volatile(true);
        }
        let given = match arguments[0].core_ref() {
            calc_host::value::CoreRef::Reference(cells) => context.values_of(cells)?,
            _ => arguments[0].clone(),
        };
        Ok(calc_host::value::CalcValue::number(given.as_number().unwrap_or(0.0) + 1.0))
    }
}

/// Excel-DNA's `IsInFunctionWizard` in short: while a person explores it says `#N/A` at once.
#[derive(Debug)]
struct Shy {
    holds_back: bool,
}

impl calc_func::UserFunction for Shy {
    fn call(&self, _: &[calc_host::value::CalcValue]) -> Result<calc_host::value::CalcValue, String> {
        Err("it needs its context".into())
    }
    fn call_with_context(
        &self,
        arguments: &[calc_host::value::CalcValue],
        context: &mut dyn calc_func::UserFunctionContext,
    ) -> Result<calc_host::value::CalcValue, String> {
        use calc_host::value::CalcValue;
        let given = match arguments[0].core_ref() {
            calc_host::value::CoreRef::Reference(cells) => context.values_of(cells)?,
            _ => arguments[0].clone(),
        };
        if context.purpose().is_exploratory() {
            if self.holds_back {
                let reason = CalcValue::text(calc_host::value::ExcelText::from_interop_assignment("it asks the bank"));
                assert_eq!(calc_func::exploring_function("DnaCalc.HoldBack", &[reason], Some(context)), Some(CalcValue::logical(true)));
            }
            return Ok(CalcValue::error(calc_host::value::WorksheetErrorCode::NA));
        }
        Ok(CalcValue::number(given.as_number().unwrap_or(0.0) * 3.0))
    }
}

/// A function that takes its time.
#[derive(Debug)]
struct Slow(std::rc::Rc<std::cell::Cell<u32>>);

impl calc_func::UserFunction for Slow {
    fn call(&self, arguments: &[calc_host::value::CalcValue]) -> Result<calc_host::value::CalcValue, String> {
        self.0.set(self.0.get() + 1);
        std::thread::sleep(std::time::Duration::from_millis(60));
        Ok(calc_host::value::CalcValue::number(arguments[0].as_number().unwrap_or(0.0).powi(3)))
    }
}

/// A Goal Seek through a slow function comes back after every moment, so a person can pause or stop it. In turns it makes
/// the same trials as in one go and finds the same number.
#[test]
fn dc_k5ldq__a_goal_seek_in_turns_can_be_stopped_and_ends_as_one_in_one_go() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut functions = calc_host::CallableTable::new();
    functions.register_provider(calc_host::CallableProvider::Xll, None, "SLOW", std::rc::Rc::new(Slow(calls.clone())), None).unwrap();
    let restless = std::rc::Rc::new(OneMore { volatile: true, calls: Default::default() });
    functions.register_provider(calc_host::CallableProvider::Xll, None, "RESTLESS", restless, None).unwrap();
    host.set_external_functions(functions).unwrap();
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let mut data = batch(1, vec![enter(at(1), "3"), enter(at(2), "=Slow(A1)"), enter(at(3), "=Restless(A1)")]);
    (data.workbook, data.base) = (Some(stamp().workbook), Some(stamp().model));
    operator.commit(data).unwrap();
    while host.advance() {}
    calls.set(0);

    let turn = |target, goal: &str, gave| ask(&operator, query::GoalSeekOf { target: at(target), goal: goal.into(), changing: at(1), gave });
    let (mut answer, mut turns) = (turn(2, "100", vec![]), 1);
    assert!(answer.end.is_none() && (1..=2).contains(&answer.gave.len()) && answer.millis >= 50, "{answer:?}");
    while answer.end.is_none() {
        let before = (answer.gave.len(), calls.get());
        answer = turn(2, "100", answer.gave);
        turns += 1;
        assert_eq!(answer.gave.len() - before.0, (calls.get() - before.1) as usize, "what was tried is not tried again");
    }
    assert_eq!(answer.end, Some(calc_skin::GoalSeekEnd::Found));
    let trials = calls.replace(0);
    assert!(turns > 2 && trials as usize == answer.gave.len(), "{turns} {trials}");
    let Some((RawValue::Number { bits }, shown)) = answer.best.clone() else { panic!("{answer:?}") };
    assert!((f64::from_bits(bits) - 100_f64.cbrt()).abs() < 1e-4, "{shown}");

    let commit = |number, found| {
        operator.commit(revised(number, stamp(), ModelChange::GoalSeek { target: at(2), goal: "100".into(), changing: at(1), found })).unwrap();
        while host.advance() {}
        match ask(&operator, query::TrialsOf { states: vec![vec![]], results: vec![at(1)], calls: false, anyway: false })[0][0].clone() {
            TrialAnswer::Shows { value: RawValue::Number { bits }, .. } => bits,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(commit(2, answer.best.map(|best| best.0)), bits);
    assert_eq!(calls.replace(0), 1, "only the sheet calculates");
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    calls.set(0);
    assert_eq!(commit(3, None), bits);
    assert_eq!(calls.get(), trials + 1);

    let restless = turn(3, "22", vec![]);
    assert!(matches!(&restless.end, Some(calc_skin::GoalSeekEnd::InTheSheet(note)) if note.code == "Volatile"), "{restless:?}");
}

/// A function that answers differently while a person explores: the view hears of it and can have it calculated anyway.
/// One that holds back says why, and is not asked again.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3u1jy__a_function_that_acts_differently_while_a_person_explores_is_noticed() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let mut functions = calc_host::CallableTable::new();
    for (name, holds_back) in [("SHY", false), ("CLOSED", true)] {
        functions.register_provider(calc_host::CallableProvider::Xll, None, name, std::rc::Rc::new(Shy { holds_back }), None).unwrap();
    }
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let plain = std::rc::Rc::new(OneMore { volatile: false, calls: calls.clone() });
    functions.register_provider(calc_host::CallableProvider::Xll, None, "ONEMORE", plain, None).unwrap();
    host.set_external_functions(functions).unwrap();
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let mut data = batch(1, vec![
        enter(at(1), "3"), enter(at(2), "=Shy(A1)"), enter(at(3), "=A2+1"), enter(at(4), "=Closed(A1)"), enter(at(5), "=OneMore(A1)+1"),
    ]);
    data.workbook = Some(stamp.workbook);
    data.base = Some(stamp.model);
    operator.commit(data).unwrap();
    while host.advance() {}
    let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(2), at(5))) }).cells;
    assert_eq!(cells.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>(), ["9", "10", "9", "5"]);

    let about = |row, calls| ask(&operator, query::FastCalcOf { inputs: vec![at(1)], results: vec![at(row)], calls });
    let unlike = |answer: calc_skin::FastCalcAnswer| answer.remarks.into_iter().filter(|note| note.code == "UnlikeTheSheet").collect::<Vec<_>>();
    assert!(unlike(about(3, false)).is_empty());
    let noticed = unlike(about(3, true));
    assert_eq!((noticed.len(), noticed[0].at, noticed[0].results.as_slice()), (1, at(2), [0].as_slice()));
    assert!(noticed[0].text.to_lowercase().starts_with("a2 shows another value than shy gives here"), "{}", noticed[0].text);
    calls.set(0);
    assert!(unlike(about(5, true)).is_empty());
    assert_eq!(calls.get(), 1, "one call tells");
    // It says itself why there is no value.
    assert!(unlike(about(4, true)).is_empty());

    let tried = |anyway| ask(&operator, query::TrialsOf {
        states: vec![vec![(at(1), RawValue::Number { bits: 5_f64.to_bits() })]], results: vec![at(3), at(4)], calls: true, anyway,
    }).remove(0);
    let text = |answer: &TrialAnswer| match answer {
        TrialAnswer::Shows { text, .. } => text.clone(),
        TrialAnswer::Withheld { reason } => reason.to_lowercase(),
    };
    let first = tried(false);
    assert_eq!(text(&first[0]), "#N/A");
    assert!(text(&first[1]).ends_with("calls closed, which asks not to be called now: it asks the bank"), "{first:?}");
    assert_eq!(tried(true).iter().map(text).collect::<Vec<_>>(), ["16", "15"]);
}

/// Goal Seek works through functions of add-ins: beside the sheet where they work on their arguments, and in the sheet
/// where they do more. The dialog can tell which before it starts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_h25d7__goal_seek_goes_through_functions_of_add_ins() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut functions = calc_host::CallableTable::new();
    for (name, volatile) in [("ONEMORE", false), ("RESTLESS", true)] {
        let function = std::rc::Rc::new(OneMore { volatile, calls: calls.clone() });
        functions.register_provider(calc_host::CallableProvider::Xll, None, name, function, None).unwrap();
    }
    host.set_external_functions(functions).unwrap();
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let mut data = batch(1, vec![
        enter(at(1), "3"), enter(at(2), "=2*OneMore(A1)"), enter(at(3), "=2*Restless(A1)"), enter(at(4), "=A1*2"), enter(at(5), "=A1+RAND()"),
        enter(at(6), "=ABS(Restless(A1))+1"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let number = |row| {
        while host.advance() {}
        ask(&operator, query::Cells { interest: Interest::Area(Area(at(row), at(row))) }).cells[0].text.parse::<f64>().unwrap()
    };
    assert_eq!((number(2), number(3)), (8.0, 8.0));
    calls.set(0);
    let about = |row| ask(&operator, query::FastCalcOf { inputs: vec![at(1)], results: vec![at(row)], calls: false });
    let (plain, watched, restless, random) = (about(4), about(2), about(3), about(5));
    assert_eq!((plain.slower_goal_seek, plain.obstacles.len(), plain.remarks.len(), plain.formulas), (None, 0, 0, 1));
    assert_eq!((watched.slower_goal_seek, watched.obstacles.len(), watched.calls), (None, 0, 1));
    assert_eq!(watched.remarks[0].code, "UserFunction");
    let slower = restless.slower_goal_seek.unwrap();
    assert_eq!((slower.code.as_str(), slower.at, slower.text.to_lowercase()), ("Volatile", at(3), "a3 calls restless, which makes itself volatile".into()));
    assert_eq!((random.obstacles.len(), random.slower_goal_seek.unwrap().code), (0, "Random".into()));
    assert_eq!(calls.get(), 0, "the question calls nothing");
    // Trials call functions only when the person has asked for it.
    let tried = |calls| ask(&operator, query::TrialsOf {
        states: vec![vec![(at(1), RawValue::Number { bits: 9_f64.to_bits() })]], results: vec![at(2), at(4)], calls, anyway: false,
    }).remove(0);
    let withheld = tried(false);
    assert!(matches!(&withheld[0], TrialAnswer::Withheld { reason } if reason.ends_with("which isn't called at the moment")), "{withheld:?}");
    assert!(matches!(withheld[1], TrialAnswer::Shows { .. }));
    assert_eq!(calls.get(), 0);
    let called = tried(true);
    assert!(matches!(&called[0], TrialAnswer::Shows { text, .. } if text == "20"), "{called:?}");
    assert_eq!(calls.replace(0), 1);
    // So does the value of a formula that is being typed.
    let part = |formula: &str, calls| {
        let asked = query::EvaluateDraftPart { at: at(9), formula: formula.into(), start: 1, len: formula.len() - 1, calls };
        operator.ask(asked.request(), BUDGET).ok().map(|answer| query::EvaluateDraftPart::decode(answer).unwrap().body.literal)
    };
    assert_eq!((part("=OneMore(A1)", false), calls.get()), (None, 0));
    assert_eq!((part("=OneMore(A1)", true), part("=Restless(A1)*10", true)), (Some("4".into()), Some("40".into())));
    assert_eq!(calls.replace(0), 2);

    let seek = |number, target, goal: &str| {
        operator.commit(revised(number, stamp(), ModelChange::GoalSeek { target, goal: goal.into(), changing: at(1), found: None }))
    };
    seek(2, at(2), "22").unwrap();
    assert!((number(1) - 10.0).abs() < 0.001 && (number(2) - 22.0).abs() < 0.001, "{} {}", number(1), number(2));
    operator.run(Operation::Undo).unwrap();
    assert_eq!((number(1), number(2)), (3.0, 8.0));
    seek(3, at(3), "22").unwrap();
    assert!((number(1) - 10.0).abs() < 0.001 && (number(3) - 22.0).abs() < 0.001, "{} {}", number(1), number(3));
    operator.run(Operation::Undo).unwrap();
    assert_eq!((number(1), number(3)), (3.0, 8.0), "one step takes it back");
    // Without a solution the cell has its number again.
    assert!(matches!(seek(4, at(6), "-5"), Err(Refusal::Excel { reason }) if reason.contains("may not have found a solution")));
    assert_eq!((number(1), number(6)), (3.0, 5.0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__remove_duplicates_keeps_the_first_row_and_moves_the_rest_up_inside_the_range() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let rows = [["Name", "Qty", "City"], ["ann", "1", "X"], ["Bob", "2", "Y"], ["ANN", "1", "x"], ["Cy", "=1+2", "Z"], ["bob", "5", "Y"]];
    let mut data: Vec<_> = (1..).zip(rows).flat_map(|(row, texts)| (1..).zip(texts).map(move |(column, text)| enter(at(row, column), text))).collect();
    data.extend([enter(at(4, 5), "beside"), enter(at(8, 1), "below")]);
    let mut data = batch(1, data);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::ReviewCell {
        at: at(4, 1), change: ReviewChange::NewNote { author: "A".into(), text: "twice".into(), shown: false },
    })).unwrap();
    let shown = |first, last| {
        while host.advance() {}
        let mut rows = std::collections::BTreeMap::<u32, Vec<String>>::new();
        for cell in ask(&operator, query::Cells { interest: Interest::Area(Area(first, last)) }).cells {
            if !cell.text.is_empty() { rows.entry(cell.at.2).or_default().push(cell.text); }
        }
        rows.into_values().map(|texts| texts.join(" ")).collect::<Vec<_>>()
    };
    let before = shown(at(1, 1), at(8, 5));
    let notes = || ask(&operator, query::AllReviewedCells {}).cells.len();
    // One cell stands for the region around it, whose first row reads as headings; case makes no difference.
    let one = Area(at(2, 2), at(2, 2));
    let found = |columns: &[u32], header| ask(&operator, query::DuplicatesIn { selected: one, columns: columns.to_vec(), header });
    let all = found(&[], None);
    assert_eq!((all.area, all.header, all.table, all.removed, all.remaining), (Area(at(1, 1), at(6, 3)), true, false, 1, 4));
    assert_eq!(all.first_row, ["Name", "Qty", "City"]);
    assert_eq!((found(&[0], None).removed, found(&[1], Some(false)).remaining), (2, 5));
    let remove = |number, selected, columns: &[u32]| {
        operator.commit(revised(number, stamp(), ModelChange::RemoveDuplicates { selected, columns: columns.to_vec(), header: None }))
    };
    remove(3, one, &[]).unwrap();
    assert_eq!(shown(at(1, 1), at(8, 5)), ["Name Qty City", "ann 1 X", "Bob 2 Y", "Cy 3 Z beside", "bob 5 Y", "below"]);
    assert_eq!(notes(), 0, "the note went with its row");
    operator.run(Operation::Undo).unwrap();
    assert_eq!((shown(at(1, 1), at(8, 5)), notes()), (before, 1));
    // Nothing to remove changes nothing.
    let model = stamp().model;
    remove(4, one, &[1, 2, 0]).unwrap();
    assert_ne!(stamp().model, model);
    let model = stamp().model;
    remove(5, one, &[]).unwrap();
    assert_eq!(stamp().model, model);
    assert!(remove(6, one, &[3]).is_err());

    // A table loses the rows, and its totals row moves up.
    operator.commit(revised(7, stamp(), ModelChange::CreateTable { selected: Area(at(1, 1), at(5, 3)), headers: true, style: None, name: None })).unwrap();
    remove(8, one, &[2]).unwrap();
    let area = host.with_session(SelectionCause::Open, |session| session.host().model().definitions().tables()[0].area);
    assert_eq!((area.first().row(), area.last().row()), (1, 4));
    // What lies below the table stays where it is.
    assert_eq!(shown(at(1, 1), at(7, 3)), ["Name Qty City", "ann 1 X", "Bob 2 Y", "Cy 3 Z"]);
    assert_eq!(shown(at(8, 1), at(8, 1)), ["below"]);
    // A totals row moves up, unless that would move other cells.
    let part = host.with_session(SelectionCause::Open, |session| session.host().model().definitions().tables()[0].part.clone());
    host.with_session(SelectionCause::Open, |session| {
        let done = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Table {
            revision: session.host().revision().get(),
            change: calc_host::TableChange::Options {
                part, headers: true, totals: true, style: "TableStyleMedium2".into(),
                row_stripes: true, column_stripes: false, first_column: false, last_column: false,
            },
        }));
        assert!(done.accepted(), "{done:?}");
    });
    operator.commit(revised(9, stamp(), ModelChange::Enter { at: at(4, 1), text: "Bob".into(), over: false })).unwrap();
    assert!(matches!(remove(10, one, &[0]), Err(Refusal::Excel { reason }) if reason.contains("total row")));
    // The total row pushed it down.
    operator.commit(revised(11, stamp(), ModelChange::Enter { at: at(9, 1), text: String::new(), over: false })).unwrap();
    remove(12, one, &[0]).unwrap();
    let area = host.with_session(SelectionCause::Open, |session| session.host().model().definitions().tables()[0].area);
    assert_eq!((area.first().row(), area.last().row()), (1, 4));
    assert_eq!(shown(at(1, 1), at(3, 3)), ["Name Qty City", "ann 1 X", "Bob 2 Y"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__the_selected_worksheets_are_filled_in_one_step() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp(), ModelChange::InsertWorksheetBefore { before: sheet })).unwrap();
    let other = operator.ask(query::Summary.request(), BUDGET).unwrap();
    let other = query::Summary::decode(other).unwrap().body.sheets.into_iter().map(|entry| entry.sheet).find(|held| *held != sheet).unwrap();
    let at = |sheet: calc_skin::grid::Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(2, vec![enter(at(sheet, 1, 1), "3"), enter(at(sheet, 1, 2), "=A1+1")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let shown = |sheet| {
        while host.advance() {}
        ask(&operator, query::Cells { interest: Interest::Area(Area(at(sheet, 1, 1), at(sheet, 1, 2))) }).cells
            .into_iter().map(|cell| cell.text).filter(|text| !text.is_empty()).collect::<Vec<_>>()
    };
    let areas = vec![Area(at(sheet, 1, 1), at(sheet, 1, 2))];
    let fill = |number, sheets: Vec<_>| operator.commit(revised(number, stamp(), ModelChange::FillAcross {
        areas: areas.clone(), sheets, what: calc_skin::FillAcross::All,
    }));
    fill(3, vec![sheet, other]).unwrap();
    assert_eq!(shown(other), ["3", "4"]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!((shown(other), shown(sheet)), (Vec::new(), vec!["3".to_owned(), "4".to_owned()]));
    assert!(fill(5, vec![sheet]).is_err(), "no other worksheet is named");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__subtotals_are_added_replaced_and_removed_as_one_step() {
    use calc_skin::SubtotalFunction;
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let rows = [["Area", "Item", "Qty"], ["East", "a", "1"], ["east", "b", "2"], ["West", "c", "4"], ["West", "d", "=C2+7"], ["South", "e", "16"]];
    let mut data: Vec<_> = (1..).zip(rows).flat_map(|(row, texts)| (1..).zip(texts).map(move |(column, text)| enter(at(row, column), text))).collect();
    data.extend([enter(at(1, 6), "=SUM(C2:C6)"), enter(at(8, 1), "below"), enter(at(8, 2), "=C6")]);
    let mut data = batch(1, data);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let shown = || {
        while host.advance() {}
        let mut rows = std::collections::BTreeMap::<u32, Vec<String>>::new();
        for cell in ask(&operator, query::Cells { interest: Interest::Area(Area(at(1, 1), at(20, 6))) }).cells {
            if !cell.text.is_empty() { rows.entry(cell.at.2).or_default().push(cell.text); }
        }
        rows.into_iter().map(|(row, texts)| format!("{row}: {}", texts.join(" "))).collect::<Vec<_>>()
    };
    let levels = || host.with_session(SelectionCause::Open, |session| {
        let layouts = session.host().model().definitions().axis_layouts();
        (1..=11).map(|row| layouts.get(sheet.id(), calc_doc_model::Axis::Rows, row).outline_level()).collect::<Vec<_>>()
    });
    let breaks = || host.with_session(SelectionCause::Open, |session| {
        session.host().model().definitions().page_setup(sheet.id()).row_breaks.iter().map(|held| held.id).collect::<Vec<_>>()
    });
    let before = shown();
    let one = Area(at(2, 2), at(2, 2));
    let add = |number, function, columns: &[u32], replace, below| operator.commit(revised(number, stamp(), ModelChange::Subtotal {
        selected: one, by: 0, function, columns: columns.to_vec(), replace, page_breaks: below, below,
    }));
    add(2, SubtotalFunction::Sum, &[2], true, true).unwrap();
    let summed = [
        "1: Area Item Qty 46", "2: East a 1", "3: east b 2", "4: East Total 3", "5: West c 4", "6: West d 8", "7: West Total 12",
        "8: South e 16", "9: South Total 16", "10: Grand Total 31", "12: below 16",
    ];
    // The sum beside the labels takes the subtotals inside its range in; the reference below the list followed its cell.
    assert_eq!(shown(), summed);
    assert_eq!(levels(), [0, 2, 2, 1, 2, 2, 1, 2, 1, 0, 0]);
    assert_eq!(breaks(), [4, 7]);
    let source = |row, column| host.with_session(SelectionCause::Open, |session| {
        match session.host().model().cell(calc_host::value::CellKey::new(sheet.id(), row, column).unwrap()) {
            Some(calc_doc_model::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
            other => format!("{other:?}"),
        }
    });
    assert_eq!([source(4, 3), source(10, 3), source(6, 3)], ["SUBTOTAL(9,C2:C3)", "SUBTOTAL(9,C2:C9)", "C2+7"]);
    let bold = |row| ask(&operator, query::Cells { interest: Interest::Area(Area(at(row, 1), at(row, 1))) }).cells[0].font_effects.bold;
    assert_eq!([bold(3), bold(4), bold(10)], [false, true, true]);
    // One step back and forward.
    operator.run(Operation::Undo).unwrap();
    assert_eq!((shown(), levels(), breaks()), (before.clone(), vec![0; 11], vec![]));
    operator.run(Operation::Redo).unwrap();
    assert_eq!((shown(), breaks()), (summed.map(str::to_owned).to_vec(), vec![4, 7]));
    // Those that are there are not covered twice: they are replaced, or the command says why not.
    assert!(matches!(add(3, SubtotalFunction::Max, &[2], false, true), Err(Refusal::Excel { reason }) if reason.contains("Replace")));
    assert!(add(4, SubtotalFunction::Sum, &[0], true, true).is_err());
    assert!(add(5, SubtotalFunction::Sum, &[], true, true).is_err());
    add(6, SubtotalFunction::Average, &[2], true, false).unwrap();
    assert_eq!(shown()[1..], [
        "2: Grand Average 6.2", "3: East Average 1.5", "4: East a 1", "5: east b 2", "6: West Average 6", "7: West c 4", "8: West d 8",
        "9: South Average 16", "10: South e 16", "12: below 16",
    ]);
    assert_eq!(levels(), [0, 0, 1, 2, 2, 1, 2, 2, 1, 2, 0]);
    let remove = |number| operator.commit(revised(number, stamp(), ModelChange::RemoveSubtotals { selected: one }));
    remove(7).unwrap();
    assert_eq!((shown(), levels()), (before, vec![0; 11]));
    let model = stamp().model;
    remove(8).unwrap();
    assert_eq!(stamp().model, model);
    // A table has its own totals row.
    operator.commit(revised(9, stamp(), ModelChange::CreateTable { selected: Area(at(1, 1), at(6, 3)), headers: true, style: None, name: None })).unwrap();
    assert!(matches!(add(10, SubtotalFunction::Sum, &[2], true, true), Err(Refusal::Excel { reason }) if reason.contains("table")));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__text_to_columns_reads_each_field_and_stops_before_data() {
    use calc_skin::{DateOrder, SplitColumn, TextSplit};
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![
        enter(at(2, 1), "'00123,\"Smith, J\",3.4.2026,x,12"), enter(at(3, 1), "'007,Bo,31.12.1999,y,13"), enter(at(3, 3), "held"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let split = |number, column, replace| operator.commit(revised(number, stamp(), ModelChange::SplitText {
        column, to: at(2, 1), replace,
        split: TextSplit::Delimited { delimiters: ",".into(), join: false, qualifier: Some('"') },
        reads: vec![SplitColumn::Text, SplitColumn::General, SplitColumn::Date(DateOrder::Dmy), SplitColumn::Skip],
    }));
    // The whole column stands for its used cells.
    let column = Area(at(2, 1), at(calc_host::value::MAX_ROWS, 1));
    let before = stamp().model;
    assert!(matches!(split(2, column, false), Err(Refusal::Excel { reason }) if reason == calc_skin::SPLIT_REPLACES));
    assert_eq!(stamp().model, before);
    assert!(split(3, Area(at(2, 1), at(3, 2)), true).is_err(), "one column at a time");
    split(4, column, true).unwrap();
    let input = |row, column| host.with_session(SelectionCause::Open, |session| {
        session.host().model().cell(at(row, column).cell().unwrap()).map(|input| calc_host::search::entry_text(Some(input)))
    });
    let number = |row, column| host.with_session(SelectionCause::Open, |session| match session.host().model().cell(at(row, column).cell().unwrap()) {
        Some(calc_host::CellInput::Number(number)) => number.get(),
        other => panic!("{other:?}"),
    });
    let code = |row, column| host.with_session(SelectionCause::Open, |session| {
        session.host().number_format(at(row, column).cell().unwrap()).map(str::to_owned)
    });
    assert_eq!([input(2, 1), input(3, 1)].map(|text| text.unwrap().trim_start_matches('\'').to_owned()), ["00123", "007"]);
    assert_eq!(code(2, 1).as_deref(), Some("@"));
    assert_eq!([input(2, 2), input(3, 2)], [Some("Smith, J".into()), Some("Bo".into())]);
    assert_eq!([number(2, 3), number(3, 3)], [46115.0, 36525.0]);
    assert_eq!(number(2, 4), 12.0, "the skipped field leaves no gap");
    operator.run(Operation::Undo).unwrap();
    assert_eq!((input(3, 3), input(2, 2)), (Some("held".into()), None));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__create_sparklines_gives_each_cell_its_row_or_column() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, (1..=3).flat_map(|row| (1..=4).map(move |column| (row, column)))
        .map(|(row, column)| enter(at(row, column), &(row * 10 + column).to_string())).collect());
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    while host.advance() {}
    let range = Area(at(1, 1), at(3, 4));
    let insert = |number, cells, kind| {
        let done = operator.commit(revised(number, stamp(), ModelChange::InsertSparklines { data: range, cells, kind }));
        while host.advance() {}
        done
    };
    let groups = || host.with_session(SelectionCause::Open, |session| {
        session.host().model().definitions().sparklines(sheet.id()).iter().map(|group| {
            (group.kind.clone(), group.sparklines.iter().map(|one| format!("{} {}", one.cell, one.data)).collect::<Vec<_>>())
        }).collect::<Vec<_>>()
    });
    insert(2, Area(at(1, 6), at(3, 6)), SparklineKind::Line).unwrap();
    assert_eq!(groups(), [(None, vec!["F1 Sheet1!A1:D1".into(), "F2 Sheet1!A2:D2".into(), "F3 Sheet1!A3:D3".into()])]);
    // Four cells beside each other take the four columns; the cells' own drawing says what each shows.
    insert(3, Area(at(5, 1), at(5, 4)), SparklineKind::Column).unwrap();
    assert_eq!(groups()[1], (Some("column".into()), vec!["A5 Sheet1!A1:A3".into(), "B5 Sheet1!B1:B3".into(), "C5 Sheet1!C1:C3".into(), "D5 Sheet1!D1:D3".into()]));
    let shown = ask(&operator, query::Cells { interest: Interest::Area(Area(at(5, 2), at(5, 2))) });
    assert_eq!(shown.cells[0].mark.as_ref().unwrap().sparkline.as_ref().unwrap().values, [Some(12.0), Some(22.0), Some(32.0)]);
    // A cell that has a sparkline gets the new one instead of a second.
    insert(4, Area(at(1, 6), at(3, 6)), SparklineKind::WinLoss).unwrap();
    assert_eq!(groups().iter().map(|(kind, lines)| (kind.as_deref(), lines.len())).collect::<Vec<_>>(), [(Some("column"), 4), (Some("stacked"), 3)]);
    // Places that do not fit the data, and a block of cells, are refused.
    assert!(matches!(insert(5, Area(at(6, 1), at(7, 1)), SparklineKind::Line), Err(Refusal::Excel { .. })));
    assert!(matches!(insert(6, Area(at(6, 1), at(7, 2)), SparklineKind::Line), Err(Refusal::Excel { .. })));
    operator.run(Operation::Undo).unwrap();
    assert_eq!(groups().iter().map(|(kind, _)| kind.as_deref()).collect::<Vec<_>>(), [None, Some("column")]);
}

/// Excel's Sparkline tab works on every group with a sparkline in the selection; each change is one step of Undo.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_7__the_selected_sparklines_change_group_and_clear() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, (1..=3).flat_map(|row| (1..=4).map(move |column| (row, column)))
        .map(|(row, column)| enter(at(row, column), &(i64::from(row) * 10 - i64::from(column) * 7).to_string())).collect());
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    while host.advance() {}
    let number = std::cell::Cell::new(1);
    let commit = |change| {
        number.set(number.get() + 1);
        let done = operator.commit(revised(number.get(), stamp(), change));
        while host.advance() {}
        done
    };
    let range = Area(at(1, 1), at(3, 4));
    let (rows, columns) = (Area(at(1, 6), at(3, 6)), Area(at(5, 1), at(5, 4)));
    commit(ModelChange::InsertSparklines { data: range, cells: rows, kind: SparklineKind::Line }).unwrap();
    commit(ModelChange::InsertSparklines { data: range, cells: columns, kind: SparklineKind::Column }).unwrap();
    let edit = |selected: &[Area], change| commit(ModelChange::EditSparklines { selected: selected.to_vec(), active: selected[0].0, change });
    let shown = |row, column| {
        let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(row, column), at(row, column))) }).cells;
        cells.into_iter().next().and_then(|cell| cell.mark.and_then(|mark| mark.sparkline))
    };
    let groups = || host.with_session(SelectionCause::Open, |session| {
        session.host().model().definitions().sparklines(sheet.id()).iter().map(|group| group.sparklines.len()).collect::<Vec<_>>()
    });
    let one = |row, column| Area(at(row, column), at(row, column));

    // One cell of a group is enough; the other group stays as it was.
    edit(&[one(2, 6)], SparklineEdit::Show { point: SparklinePoint::High, on: true }).unwrap();
    edit(&[one(2, 6)], SparklineEdit::Color { point: Some(SparklinePoint::High), color: FormatColor::Rgb([255, 0, 0]) }).unwrap();
    edit(&[one(2, 6)], SparklineEdit::Color { point: None, color: FormatColor::Theme { index: 5, tint: 0 } }).unwrap();
    edit(&[one(2, 6)], SparklineEdit::Weight(2.25)).unwrap();
    let line = shown(3, 6).unwrap();
    assert_eq!((line.high, line.weight), (Some([255, 0, 0]), 2.25));
    assert_ne!(line.series, shown(5, 1).unwrap().series);
    assert_eq!(shown(5, 1).unwrap().high, None);
    let refused = edit(&[one(2, 6)], SparklineEdit::Color { point: None, color: FormatColor::Automatic });
    assert!(matches!(refused, Err(Refusal::Invalid { .. })), "{refused:?}");

    // The style gallery: the eight colors of the group and nothing else, in the workbook's own theme.
    let styles = |row, column| ask(&operator, query::SparklineStylesAt { at: at(row, column) });
    let offered = styles(2, 6);
    assert_eq!((offered.styles.len(), offered.chosen), (36, None));
    assert_eq!((offered.styles[0].label.as_str(), offered.styles[35].label.as_str()), ("Accent 1, Darker 50%", "Colorful #6"));
    edit(&[one(2, 6)], SparklineEdit::Style(34)).unwrap();
    let line = shown(3, 6).unwrap();
    assert_eq!((line.series, line.high, line.weight), ([0x00, 0xb0, 0x50], Some([0x00, 0xb0, 0x50]), 2.25));
    for style in 1..=36_u8 {
        edit(&[one(2, 6)], SparklineEdit::Style(style)).unwrap();
        let now = styles(2, 6);
        assert_eq!(now.chosen, Some(style.to_string()));
        let line = shown(2, 6).unwrap();
        let sample = &now.styles[usize::from(style) - 1].samples;
        assert_eq!((Some(line.series), line.high), (sample[0].ink, sample[6].ink), "style {style}");
    }
    for unknown in [0, 37] {
        assert!(edit(&[one(2, 6)], SparklineEdit::Style(unknown)).is_err());
    }
    edit(&[one(2, 6)], SparklineEdit::Color { point: Some(SparklinePoint::High), color: FormatColor::Rgb([255, 0, 0]) }).unwrap();

    // Edit Data: the references as the dialogs show them, one sparkline's data, the whole group elsewhere.
    let sources = |row, column| ask(&operator, query::SparklineSourcesAt { at: at(row, column) });
    assert_eq!(sources(4, 4), None);
    let facts = sources(2, 6).unwrap();
    assert_eq!((facts.data.as_deref(), facts.group_data.as_deref(), facts.cells.as_deref(), facts.dates, facts.square),
        (Some("A2:D2"), Some("A1:D3"), Some("$F$1:$F$3"), None, false));
    edit(&[one(2, 6)], SparklineEdit::Data("=A1:A3".into())).unwrap();
    assert_eq!(shown(2, 6).unwrap().values, [Some(3.0), Some(13.0), Some(23.0)]);
    assert_eq!(sources(2, 6).unwrap().group_data, None);
    operator.run(Operation::Undo).unwrap();
    edit(&[one(2, 6)], SparklineEdit::Place { data: "A1:C3".into(), cells: "G1:G3".into() }).unwrap();
    assert!(shown(2, 6).is_none());
    assert_eq!((shown(2, 7).unwrap().values.len(), shown(2, 7).unwrap().weight), (3, 2.25));
    assert!(sources(2, 7).unwrap().square);
    edit(&[one(2, 7)], SparklineEdit::SwitchRowColumn).unwrap();
    assert_eq!(shown(2, 7).unwrap().values, [Some(-4.0), Some(6.0), Some(16.0)]);
    edit(&[one(2, 7)], SparklineEdit::SwitchRowColumn).unwrap();
    assert_eq!(shown(2, 7).unwrap().values, [Some(13.0), Some(6.0), Some(-1.0)]);
    edit(&[one(2, 7)], SparklineEdit::Dates("A1:A3".into())).unwrap();
    assert_eq!((sources(1, 7).unwrap().dates.as_deref(), shown(1, 7).unwrap().positions.len()), (Some("A1:A3"), 3));
    let several = SparklineEdit::Several(vec![SparklineEdit::Dates(String::new()), SparklineEdit::Empty(EmptyPoints::Span), SparklineEdit::HiddenData(true)]);
    edit(&[one(2, 7)], several).unwrap();
    let line = shown(3, 7).unwrap();
    assert!((line.positions.is_empty(), line.empty, line.hidden_data) == (true, EmptyPoints::Span, true));
    for wrong in [
        SparklineEdit::Data("A1:B2".into()), SparklineEdit::Data("nothing".into()),
        SparklineEdit::Place { data: "A1:C3".into(), cells: "G1:G4".into() },
    ] {
        assert!(edit(&[one(2, 7)], wrong).is_err());
    }
    edit(&[one(2, 7)], SparklineEdit::Place { data: "A1:D3".into(), cells: "F1:F3".into() }).unwrap();

    // Both groups at once.
    edit(&[rows, columns], SparklineEdit::Axis(true)).unwrap();
    edit(&[rows, columns], SparklineEdit::Lowest(SparklineEnd::Value(-50.0))).unwrap();
    edit(&[rows, columns], SparklineEdit::Highest(SparklineEnd::Group)).unwrap();
    for (row, column) in [(1, 6), (5, 4)] {
        let line = shown(row, column).unwrap();
        assert!(line.axis.is_some());
        assert_eq!((line.min, line.lowest, line.highest), (-50.0, SparklineEnd::Value(-50.0), SparklineEnd::Group));
    }
    operator.run(Operation::Undo).unwrap();
    assert_eq!(shown(1, 6).unwrap().highest, SparklineEnd::Each);

    // The new group has the settings of the active cell's.
    edit(&[rows, columns], SparklineEdit::Group).unwrap();
    assert_eq!(groups(), [7]);
    let joined = shown(5, 1).unwrap();
    assert_eq!((joined.kind, joined.high, joined.weight), (SparklineKind::Line, Some([255, 0, 0]), 2.25));
    edit(&[one(1, 6)], SparklineEdit::Kind(SparklineKind::WinLoss)).unwrap();
    assert_eq!(shown(5, 4).unwrap().kind, SparklineKind::WinLoss);

    // Clear takes the selected cells alone, Clear Groups the whole group.
    edit(&[one(1, 6), one(5, 2)], SparklineEdit::Clear).unwrap();
    assert!(shown(1, 6).is_none() && shown(5, 2).is_none() && shown(2, 6).is_some());
    assert_eq!(groups(), [5]);
    // Ungroup and Group take the selected sparklines alone (Excel 16.0.20625, 23 December 2026).
    edit(&[one(2, 6)], SparklineEdit::Ungroup).unwrap();
    assert_eq!(groups(), [1, 4]);
    edit(&[one(2, 6), one(5, 1)], SparklineEdit::Group).unwrap();
    assert_eq!(groups(), [2, 3]);
    assert!(edit(&[one(2, 6)], SparklineEdit::Group).is_err());
    edit(&[one(2, 6), one(3, 6), one(5, 3)], SparklineEdit::Ungroup).unwrap();
    assert_eq!(groups(), [1, 1, 1, 1, 1]);
    edit(&[one(2, 6), columns], SparklineEdit::ClearGroups).unwrap();
    assert_eq!(groups(), [1]);
    let refused = edit(&[one(9, 9)], SparklineEdit::Clear);
    assert!(refused.is_err(), "{refused:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__table_rows_and_columns_come_and_go_in_the_table_alone() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    // A table in A1:C4 whose last column is calculated, a cell under it and one beside it.
    let mut data = batch(1, vec![
        enter(at(1, 1), "Item"), enter(at(1, 2), "Qty"), enter(at(1, 3), "Double"),
        enter(at(2, 1), "a"), enter(at(2, 2), "1"), enter(at(3, 1), "b"), enter(at(3, 2), "2"),
        enter(at(4, 1), "c"), enter(at(4, 2), "3"),
        enter(at(6, 1), "under"), enter(at(3, 5), "beside"), enter(at(8, 5), "=B4"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::CreateTable { selected: Area(at(1, 1), at(4, 3)), headers: true, style: None, name: None })).unwrap();
    host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let part = session.host().model().definitions().tables()[0].part.clone();
        let change = calc_host::TableChange::CalculatedColumn { part, column: 3, formula: Some("[@Qty]*2".into()) };
        let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Table { revision, change }));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    while host.advance() {}
    let text = |row, column| {
        while host.advance() {}
        ask(&operator, query::Cells { interest: Interest::Area(Area(at(1, 1), at(12, 8))) })
            .cells.into_iter().find(|cell| cell.at == at(row, column)).map(|cell| cell.text).unwrap_or_default()
    };
    let whole = || ask(&operator, query::Geometry { sheet }).table_bounds[0].0;
    let shift = |number, top: (u32, u32), bottom: (u32, u32), shift| operator.commit(revised(number, stamp(), ModelChange::ShiftTable {
        selected: Area(at(top.0, top.1), at(bottom.0, bottom.1)), shift,
    }));
    assert_eq!(text(4, 3), "6");

    // Two rows above the second data row: the rows under the table's columns move, the cells beside it stay.
    shift(3, (3, 1), (4, 2), TableShift::RowsAbove).unwrap();
    assert_eq!(whole(), Area(at(1, 1), at(6, 3)));
    assert_eq!([text(2, 1), text(3, 1), text(5, 1), text(6, 1), text(8, 1)], ["a", "", "b", "c", "under"]);
    assert_eq!([text(3, 5), text(8, 5)], ["beside", "3"]);
    // The new rows have the calculated column's formula.
    assert_eq!([text(3, 3), text(4, 3), text(6, 3)], ["0", "0", "6"]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!((whole(), text(3, 1), text(6, 1)), (Area(at(1, 1), at(4, 3)), "b".into(), "under".into()));

    // One row under the last, and only from there.
    assert!(shift(4, (3, 1), (3, 1), TableShift::RowBelow).is_err());
    shift(5, (4, 1), (4, 1), TableShift::RowBelow).unwrap();
    assert_eq!((whole(), text(5, 3), text(7, 1)), (Area(at(1, 1), at(5, 3)), "0".into(), "under".into()));
    // Rows go, but never the header.
    shift(6, (4, 2), (5, 2), TableShift::DeleteRows).unwrap();
    assert_eq!((whole(), text(3, 1), text(5, 1)), (Area(at(1, 1), at(3, 3)), "b".into(), "under".into()));
    assert!(shift(7, (1, 1), (2, 1), TableShift::DeleteRows).is_err());
    // Of all rows an empty one stays. The first entry there makes it a row, with the calculated column's formula.
    let empty = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let model = session.host().model();
        model.table_is_empty(&model.definitions().tables()[0])
    });
    shift(8, (2, 1), (3, 1), TableShift::DeleteRows).unwrap();
    assert_eq!((whole(), text(2, 1), text(2, 3), text(4, 1)), (Area(at(1, 1), at(2, 3)), "".into(), "".into(), "under".into()));
    assert!(empty(&host));
    let reopened = SkinHost::new(host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap()
    }));
    assert!(empty(&reopened));
    operator.commit(revised(9, stamp(), ModelChange::Enter { at: at(2, 2), text: "4".into(), over: false })).unwrap();
    assert_eq!((whole(), text(2, 2), text(2, 3)), (Area(at(1, 1), at(2, 3)), "4".into(), "8".into()));
    assert!(!empty(&host));
    operator.run(Operation::Undo).unwrap();
    assert!(empty(&host) && text(2, 3).is_empty());
    operator.run(Operation::Undo).unwrap();
    assert_eq!((whole(), text(3, 1), text(5, 1)), (Area(at(1, 1), at(3, 3)), "b".into(), "under".into()));

    // Two columns to the left of Qty get names; the cell beside the table moves along in the table's rows.
    shift(10, (2, 2), (2, 3), TableShift::ColumnsLeft).unwrap();
    assert_eq!(whole(), Area(at(1, 1), at(3, 5)));
    assert_eq!([text(1, 1), text(1, 2), text(1, 3), text(1, 4), text(1, 5)], ["Item", "Column1", "Column2", "Qty", "Double"]);
    assert_eq!([text(3, 5), text(3, 7)], ["4", "beside"]);
    assert!(shift(11, (2, 1), (2, 1), TableShift::ColumnRight).is_err());
    shift(12, (2, 2), (2, 3), TableShift::DeleteColumns).unwrap();
    assert_eq!((whole(), text(1, 2), text(3, 3), text(3, 5)), (Area(at(1, 1), at(3, 3)), "Qty".into(), "4".into(), "beside".into()));
    shift(13, (2, 3), (2, 3), TableShift::ColumnRight).unwrap();
    assert_eq!((whole(), text(1, 4)), (Area(at(1, 1), at(3, 4)), "Column1".into()));
    assert!(shift(14, (2, 1), (2, 4), TableShift::DeleteColumns).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__tables_and_pivot_tables_are_drawn_in_their_style() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![
        enter(at(1, 1), "Region"), enter(at(1, 2), "Amount"),
        enter(at(2, 1), "West"), enter(at(2, 2), "2"),
        enter(at(3, 1), "East"), enter(at(3, 2), "5"),
        enter(at(4, 1), "West"),
        enter(at(5, 1), "East"), enter(at(5, 2), "9"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::CreateTable { selected: Area(at(1, 1), at(5, 2)), headers: true, style: None, name: None })).unwrap();
    while host.advance() {}
    let cells = || ask(&operator, query::Cells { interest: Interest::Area(Area(at(1, 1), at(6, 3))) }).cells;
    let cell = |row, column| cells().into_iter().find(|cell| cell.at == at(row, column));
    let fill = |row| cell(row, 2).and_then(|cell| cell.display_fill());
    // Medium 2 by default: a filled header with white bold text, and every other row striped, blank cells too.
    let header = cell(1, 1).unwrap();
    assert!(header.font_effects.bold);
    assert_eq!(header.font_color, Some([255, 255, 255]));
    let accent = header.display_fill().expect("the header is filled");
    let stripe = fill(2).expect("the first data row is striped");
    assert_ne!(accent, stripe);
    assert_eq!([fill(3), fill(4), fill(5)], [None, Some(stripe), None]);
    assert!(cell(4, 2).is_some_and(|cell| cell.input.is_empty() && !cell.borders.is_empty()));
    assert_eq!(cell(2, 3), None);
    // Hidden rows don't count, so the stripes still alternate.
    operator.commit(revised(3, stamp(), ModelChange::SetRowsHidden { sheet, bands: vec![(3, 3)], hidden: true })).unwrap();
    assert_eq!([fill(2), fill(4), fill(5)], [Some(stripe), None, Some(stripe)]);
    operator.run(Operation::Undo).unwrap();
    // A cell's own format wins over the table's, one property at a time.
    operator.commit(format_cells(4, stamp(), vec![Area(at(1, 1), at(1, 1))], CellFormatting {
        fill_color: Some(FormatColor::Rgb([255, 0, 0])), ..Default::default()
    })).unwrap();
    let own = cell(1, 1).unwrap();
    assert_eq!((own.display_fill(), own.font_color, own.font_effects.bold), (Some([255, 0, 0]), Some([255, 255, 255]), true));
    // Another style, and none, are told to a watching page.
    let watch = operator.watch(WorkbookQuery::Cells { interest: Interest::Area(Area(at(1, 1), at(5, 2))) }, BUDGET).unwrap();
    operator.next_frame().unwrap();
    let restyle = |style: &str, stripes: bool| host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let change = calc_host::TableChange::Options {
            part: session.host().model().definitions().tables()[0].part.clone(),
            headers: true, totals: false, style: style.into(),
            row_stripes: stripes, column_stripes: false, first_column: true, last_column: false,
        };
        let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Table { revision, change }));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    restyle("TableStyleMedium3", true);
    let told = operator.next_frame().unwrap().is_some_and(|frame| {
        frame.updates.iter().any(|update| matches!(update, Update::Ready { watch: ready, .. } if *ready == watch))
    });
    assert!(told);
    assert_ne!(fill(2), Some(stripe));
    assert!(fill(2).is_some() && cell(3, 1).unwrap().font_effects.bold);
    restyle("", true);
    assert_eq!((fill(2), cell(1, 2).unwrap().font_effects.bold), (None, false));

    // A PivotTable's style, where it was measured in Excel.
    host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::PivotCreate {
            revision, source: Area(at(1, 1), at(5, 2)).area().unwrap(), destination: "M3".into(), row: 0, value: 1, subtotal: "sum".into(),
        }));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    while host.advance() {}
    // Its rows are only known by their kind once it was saved and opened again.
    let mut saved = Vec::new();
    host.save_as("Pivot.xlsx", calc_host::SpreadsheetFormat::Xlsx, |bytes| {
        saved = bytes.to_vec();
        Ok(())
    }).unwrap();
    let (opened, _) = object_fixture(&saved);
    let (area, looks) = opened.with_session(SelectionCause::Open, |session| {
        let host = session.host();
        let table = host.model().definitions().pivots().tables().next().unwrap();
        // Excel turns Label Filters gray for a table without a version (dc-2y7n7).
        assert_eq!(table.attributes.get("createdVersion").map(String::as_str), Some("6"));
        let area = table.area;
        let looks: Vec<_> = (area.first().row()..=area.last().row())
            .flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| (row, column)))
            .filter_map(|(row, column)| {
                let at = calc_host::value::CellKey::new(area.sheet(), row, column).unwrap();
                Some((Key::of(at), host.pivot_style_look(at)?))
            })
            .collect();
        (Area::of(area), looks)
    });
    assert!(looks.iter().any(|(_, look)| look.bold == Some(true)), "the default PivotTable style is measured");
    let drawn = ask(&port(&opened), query::Cells { interest: Interest::Area(area) }).cells;
    for (at, look) in looks {
        let cell = drawn.iter().find(|cell| cell.at == at).unwrap();
        assert_eq!(cell.font_effects.bold, look.bold.unwrap_or(false), "{at:?}");
        assert_eq!(cell.display_fill().is_some(), look.fill.is_some(), "{at:?}");
        assert_eq!(cell.borders.is_empty(), look.borders.iter().all(Option::is_none), "{at:?}");
    }
}

/// A sort whose rows stand in order already is remembered too: Reapply repeats the last sort, and the file keeps it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sort_that_moves_no_row_is_remembered() {
    for table in [false, true] {
        let (host, sheet) = workbook();
        let operator = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let sequence = std::cell::Cell::new(0);
        let commit = |changes: Vec<Change>| {
            sequence.set(sequence.get() + 1);
            let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            operator.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(sequence.get(), changes) }).unwrap();
            while host.advance() {}
        };
        let list = Area(at(1, 1), at(3, 2));
        // Axle has the smaller number as well.
        commit([(1, "Part", "Sold"), (2, "Bolt", "20"), (3, "Axle", "10")].into_iter()
            .flat_map(|(row, part, sold)| [enter(at(row, 1), part), enter(at(row, 2), sold)]).collect());
        commit(vec![Change::Model(if table {
            ModelChange::CreateTable { selected: list, headers: true, style: None, name: None }
        } else {
            ModelChange::ToggleAutoFilter { selected: list }
        })]);
        let sort = |keys: &[(u32, bool)]| commit(vec![Change::Model(ModelChange::SortRows {
            selected: Area(at(2, 1), at(3, 2)),
            keys: keys.iter().map(|(column, descending)| calc_skin::RowSort { column: *column, descending: *descending }).collect(),
            header: false, case_sensitive: false, orders: Vec::new(),
        })]);
        let remembered = || host.read_session(|book| {
            let model = book.host().model();
            let definitions = model.definitions();
            if table {
                definitions.tables()[0].sorted.iter().map(|key| (key.column, key.descending, key.look.clone())).collect::<Vec<_>>()
            } else {
                // The sheet's filter counts its columns from A as 1.
                let filter = definitions.auto_filter(book.host().sheets()[0].id()).unwrap();
                filter.sorted.iter().map(|key| (key.column - 1, key.descending, key.look.clone())).collect()
            }
        }).unwrap();
        sort(&[(0, false)]);
        assert_eq!(remembered(), [(0, false, None)], "table: {table}");
        for keys in [&[(1, false)][..], &[(1, false), (0, true)], &[(0, false)]] {
            sort(keys);
            assert_eq!(remembered(), keys.iter().map(|&(column, descending)| (column, descending, None)).collect::<Vec<_>>(), "table: {table}");
        }
        operator.run(Operation::Undo).unwrap();
        assert_eq!(remembered(), [(1, false, None), (0, true, None)], "table: {table}");
        operator.run(Operation::Redo).unwrap();
        assert_eq!(remembered(), [(0, false, None)], "table: {table}");
        // A sort by color is remembered with the color: here none.
        commit(vec![Change::Model(ModelChange::SortOnTop { selected: Area(at(2, 1), at(3, 2)), at: at(2, 1), by: CellFilter::Fill })]);
        let [(0, false, Some(look))] = &remembered()[..] else { panic!("{:?}, table: {table}", remembered()) };
        assert!(format!("{look:?}").ends_with("cell_color: true }"), "{look:?}, table: {table}");
    }
}

/// A-081: Ctrl+Alt+L reapplies the sheet's filter to the current values, as one edit; a sheet with no filter refuses.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn reapply_filter_hides_and_shows_rows_by_the_current_values_in_one_edit() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || -> Vec<u32> {
        ask(&operator, query::Geometry { sheet }).rows.iter().filter(|row| row.2).map(|row| row.0).collect()
    };
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![enter(at(1, 1), "h"), enter(at(2, 1), "a"), enter(at(3, 1), "b"), enter(at(4, 1), "a")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let refused = operator.commit(revised(2, stamp(), ModelChange::ReapplyFilter { at: at(1, 1) }));
    assert!(matches!(refused, Err(Refusal::Excel { .. })), "{refused:?}");
    operator.commit(revised(3, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(4, 1)) })).unwrap();
    operator
        .commit(revised(4, stamp(), ModelChange::SetColumnFilter { at: at(1, 1), values: vec!["a".into()], blank: false, clear: false }))
        .unwrap();
    assert_eq!(hidden(), vec![3]);
    // Editing a filtered cell leaves the rows as they were until the filter is reapplied.
    let mut edit = batch(5, vec![enter(at(2, 1), "b"), enter(at(3, 1), "a")]);
    let now = stamp();
    edit.workbook = Some(now.workbook);
    edit.base = Some(now.model);
    operator.commit(edit).unwrap();
    assert_eq!(hidden(), vec![3]);
    let before = stamp().model;
    operator.commit(revised(6, stamp(), ModelChange::ReapplyFilter { at: at(2, 1) })).unwrap();
    assert_eq!(hidden(), vec![2]);
    assert_eq!(stamp().model, Revision(before.0 + 1));
    operator.run(Operation::Undo).unwrap();
    assert_eq!(hidden(), vec![3]);
    // Clear shows every row and leaves the filter to be used again (dc-coi23).
    operator.commit(revised(7, stamp(), ModelChange::ClearFilter { at: at(2, 1) })).unwrap();
    assert_eq!(hidden(), Vec::<u32>::new());
    operator
        .commit(revised(8, stamp(), ModelChange::SetColumnFilter { at: at(1, 1), values: vec!["b".into()], blank: false, clear: false }))
        .unwrap();
    assert_eq!(hidden(), vec![3, 4]);
}

/// Reapply repeats the sort of a table and of a sheet's filter, also when the filter has nothing to do.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn reapply_sorts_a_table_again() {
    reapplied(true);
    reapplied(false);
}

fn reapplied(table: bool) {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let sequence = std::cell::Cell::new(0);
    let send = |changes: Vec<Change>| {
        sequence.set(sequence.get() + 1);
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(sequence.get(), changes) }
    };
    let commit = |changes: Vec<Change>| {
        operator.commit(send(changes)).unwrap();
        while host.advance() {}
    };
    let parts = || {
        let area = Area(at(2, 1), at(5, 1));
        ask(&operator, query::Cells { interest: Interest::Area(area) }).cells.iter().map(|cell| cell.text.chars().next().unwrap_or('-')).collect::<String>()
    };
    let revision = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model;
    let reapply = || ModelChange::ReapplyFilter { at: at(1, 2) };
    commit([(1, "Part", "Sold"), (2, "Bolt", "20"), (3, "Axle", "10"), (4, "Cap", "40"), (5, "Dowel", "20")].into_iter()
        .flat_map(|(row, part, sold)| [enter(at(row, 1), part), enter(at(row, 2), sold)]).collect());
    let selected = Area(at(1, 1), at(5, 2));
    commit(vec![Change::Model(match table {
        true => ModelChange::CreateTable { selected, headers: true, style: None, name: None },
        false => ModelChange::ToggleAutoFilter { selected },
    })]);
    let key = |column, descending| calc_skin::RowSort { column, descending };
    commit(vec![Change::Model(ModelChange::SortRows {
        selected: Area(at(2, 1), at(5, 2)), keys: vec![key(1, false), key(0, true)], header: false, case_sensitive: false, orders: Vec::new(),
    })]);
    assert_eq!(parts(), "ADBC");
    // Nothing to do is no step.
    let before = revision();
    commit(vec![Change::Model(reapply())]);
    assert_eq!(revision(), before);
    commit(vec![enter(at(2, 2), "30")]);
    assert_eq!(parts(), "ADBC", "an entry sorts nothing");
    let preview = operator.preview(&send(vec![Change::Model(reapply())]), PreviewDepth::WritesOnly).unwrap();
    assert_eq!(preview.writes.len(), 5, "three rows of two cells, of which one 20 comes where a 20 was: {:?}", preview.writes);
    commit(vec![Change::Model(reapply())]);
    assert_eq!(parts(), "DBAC");
    operator.run(Operation::Undo).unwrap();
    assert_eq!(parts(), "ADBC");
    operator.run(Operation::Redo).unwrap();
    assert_eq!(parts(), "DBAC");
    // Of a filtered table the rows that show are sorted.
    commit(vec![Change::Model(ModelChange::SetColumnFilter { at: at(1, 1), values: vec!["Axle".into(), "Dowel".into(), "Cap".into()], blank: false, clear: false })]);
    commit(vec![enter(at(2, 2), "50")]);
    commit(vec![Change::Model(reapply())]);
    assert_eq!(parts(), "ABCD");
}

/// A-068: Ctrl+8 hides and shows the outline symbols of one worksheet view; the grouping itself is untouched.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn toggle_outline_symbols_flips_the_sheet_view_flag_and_keeps_the_groups() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp(), ModelChange::GroupBands { sheet, rows: true, first: 2, last: 4, group: true })).unwrap();
    assert_ne!(geometry().show_outline_symbols, Some(false));
    let toggle = || Operation::ToggleOutlineSymbols { workbook: stamp().workbook, sheet };
    operator.run(toggle()).unwrap();
    assert_eq!(geometry().show_outline_symbols, Some(false));
    assert_eq!(geometry().row_groups.len(), 1);
    operator.run(toggle()).unwrap();
    assert_eq!(geometry().show_outline_symbols, Some(true));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn worksheet_geometry_follows_workbook_drawing_visibility() {
    use calc_host::DisplayObjects;

    let (host, sheet) = workbook();
    let operator = port(&host);
    let watch = operator.watch(query::Geometry { sheet }.request(), BUDGET).unwrap();
    let mut previous = operator.next_frame().unwrap().unwrap().stamp;

    for (mode, hidden) in [(DisplayObjects::Hidden, true), (DisplayObjects::All, false)] {
        host.with_session(SelectionCause::Open, |session| session.set_display_objects(mode));
        let frame = operator.next_frame().unwrap().expect("drawing visibility changed");
        assert_eq!(frame.stamp.model, previous.model);
        assert!(frame.stamp.view > previous.view);
        let [Update::Ready { watch: changed, body, .. }] = frame.updates.as_slice() else {
            panic!("expected an updated worksheet geometry");
        };
        assert_eq!(*changed, watch);
        assert_eq!(body["hide_drawing_objects"].as_bool().unwrap_or(false), hidden);
        previous = frame.stamp;
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chart_sheet_when_no_visible_worksheet_opens_with_its_chart() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use calc_host::{SavePolicy, SheetChange, SheetVisibility, SkinIntent, WorkbookCommand};

    let open = |bytes| HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    ).unwrap();
    let mut book = open(include_bytes!(
        "../../calc-doc/tests/fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx"
    ).to_vec());
    let hidden = book.host().sheets().iter().enumerate()
        .filter_map(|(index, sheet)| (index != 1).then_some(sheet.id()))
        .collect::<Vec<_>>();
    for sheet in hidden {
        let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
            sheet: Some(sheet),
            change: SheetChange::SetVisibility(SheetVisibility::Hidden),
        }));
        assert!(receipt.accepted(), "{receipt:?}");
    }
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    let reopened = open(bytes);
    let sheet = Sheet::of(reopened.host().sheets()[1].id());
    let host = SkinHost::new(reopened);
    let operator = port(&host);
    let summary = ask(&operator, query::Summary);
    assert_eq!(summary.chart_sheet, Some(sheet));
    assert!(!summary.edited);
    let objects = ask(&operator, query::Objects { sheet });
    let [chart] = objects.charts.as_slice() else { panic!("expected the chart sheet's chart"); };
    let svg = STANDARD.decode(chart.image.data_url.strip_prefix("data:image/svg+xml;base64,").unwrap()).unwrap();
    assert!(std::str::from_utf8(&svg).unwrap().contains(r#"data-point="0""#));
    assert!(!ask(&operator, query::Summary).edited);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn downloading_a_workbook_copy_preserves_the_active_chart_tab() {
    let bytes = include_bytes!("../../calc-doc/tests/fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx");
    let book = HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec()).named("ChartSource.xlsx")),
        &OpenPolicy::default(),
        HostOptions::default(),
    ).unwrap();
    let chart = Sheet::of(book.host().sheets()[1].id());
    let host = SkinHost::new(book);
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    port.welcome().unwrap();
    port.select(Selection {
        seq: 1,
        target: SourceRef::Sheet(chart),
        active: None,
        grouped: Vec::new(),
        item: None,
    }, 1).unwrap();
    let snapshot = || port.ask(query::Summary.request(), BUDGET).unwrap();
    let before = snapshot();
    assert_eq!(before.stamp.model.0, 0);
    let control = serde_json::json!({
        "schema": SCHEMA_VERSION,
        "request": 13,
        "message": { "WorkbookRequest": { "SaveCopy": { "workbook": before.stamp.workbook } } },
    });
    let request = decode(&serde_json::to_vec(&control).unwrap(), None).unwrap();
    let reply = port.handle(request);
    assert_eq!(reply.envelope.request, 13);
    let envelope = serde_json::to_value(&reply.envelope.message).unwrap();
    assert_eq!(envelope["WorkbookReply"]["SaveCopy"]["name"], "ChartSource (copy).xlsx");
    let copy = HostSession::open(
        Arc::new(MemorySource::new(reply.bytes.expect("the copy must contain the XLSX package"))),
        &OpenPolicy::default(),
        HostOptions::default(),
    ).unwrap();
    assert_eq!(copy.host().loaded().active_sheet(), Some(chart.id()));
    assert_eq!(snapshot().stamp.model, before.stamp.model);
    assert_eq!(ask(&port, query::Summary).chart_sheet, Some(chart));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn saved_chart_tab_opens_and_can_be_reselected_without_a_model_edit() {
    use calc_host::SavePolicy;

    let open = |bytes| HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    ).unwrap();
    let mut book = open(include_bytes!(
        "../../calc-doc/tests/fixtures/preserved_sheets/chart-and-dialog-sheets.xlsx"
    ).to_vec());
    let chart = Sheet::of(book.host().sheets()[1].id());
    let data = Sheet::of(book.host().sheets()[0].id());
    let policy = SavePolicy {
        views: Some(Arc::new(calc_doc::SaveViews {
            revision: book.host().revision().get(),
            active_sheet: Some(chart.id()),
            sheets: Default::default(),
            display_objects: None,
            protections: Default::default(),
            edit_ranges: Default::default(),
            book_protection: None,
        })),
        ..Default::default()
    };
    let mut bytes = Vec::new();
    book.save(&policy, &mut bytes).unwrap();
    let reopened = open(bytes);
    assert_eq!(reopened.host().loaded().active_sheet(), Some(chart.id()));
    let host = SkinHost::new(reopened);
    let operator = port(&host);
    let snapshot = || operator.ask(query::Summary.request(), BUDGET).unwrap();
    let summary = snapshot();
    let initial_stamp = summary.stamp;
    let summary = query::Summary::decode(summary).unwrap().body;
    assert_eq!(summary.chart_sheet, Some(chart));
    assert!(summary.sheets.iter().any(|entry| entry.sheet == data && entry.visible && entry.worksheet));
    let at = Key(data.0, data.1, 2, 2);
    operator.select(Selection {
        seq: 1,
        target: SourceRef::Cells { sheet: data, areas: vec![Area(at, at)] },
        active: Some(at),
        grouped: Vec::new(),
        item: None,
    }, 1).unwrap();
    let selected = snapshot();
    assert_eq!(selected.stamp.model, initial_stamp.model);
    assert_eq!(query::Summary::decode(selected).unwrap().body.chart_sheet, None);

    let watch = operator.watch(query::Summary.request(), BUDGET).unwrap();
    operator.next_frame().unwrap().unwrap();
    let activate = |sheet, client_seq| {
        operator.select(Selection {
            seq: client_seq,
            target: SourceRef::Sheet(sheet),
            active: None,
            grouped: Vec::new(),
            item: None,
        }, client_seq).unwrap();
    };
    activate(chart, 2);
    let selected = snapshot();
    assert_eq!(selected.stamp.model, initial_stamp.model);
    assert_eq!(query::Summary::decode(selected).unwrap().body.chart_sheet, Some(chart));
    let frame = operator.next_frame().unwrap().unwrap();
    assert!(frame.updates.iter().any(|update| matches!(update, Update::Ready { watch: id, .. } if *id == watch)));
    assert!(frame.events.iter().any(|event| matches!(event,
        Event::Selection { selection, cause: SelectionCause::ClientEcho { client_seq: 2 } }
            if selection.target == SourceRef::Sheet(chart) && selection.active.is_none()
    )));

    activate(data, 3);
    let frame = operator.next_frame().unwrap().unwrap();
    assert!(frame.events.iter().any(|event| matches!(event,
        Event::Selection { selection, cause: SelectionCause::ClientEcho { client_seq: 3 } }
            if selection.active == Some(at)
    )));
    assert_eq!(query::Summary::decode(snapshot()).unwrap().body.chart_sheet, None);

    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |book| {
        book.save(&SavePolicy::default(), &mut bytes).unwrap();
    });
    let reopened = open(bytes);
    assert_eq!(reopened.host().loaded().active_sheet(), Some(data.id()));
    let host = SkinHost::new(reopened);
    port(&host).select(Selection {
        seq: 1,
        target: SourceRef::Sheet(chart),
        active: None,
        grouped: Vec::new(),
        item: None,
    }, 1).unwrap();
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |book| {
        book.save(&SavePolicy::default(), &mut bytes).unwrap();
    });
    assert_eq!(open(bytes).host().loaded().active_sheet(), Some(chart.id()));
}

/// A-075: Normal, Page Layout and Page Break Preview are a stored per-sheet view mode.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn set_sheet_view_stores_the_mode_per_worksheet_and_restores_normal() {
    use calc_skin::SheetViewMode;
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    assert_eq!(geometry().view_mode, None);
    let before = stamp();
    // Excel 16.0.20625 Window.View and Window.Zoom observations, 2026-12-03.
    for (mode, zoom) in [
        (SheetViewMode::PageLayout, 100),
        (SheetViewMode::PageBreakPreview, 60),
        (SheetViewMode::Normal, 100),
    ] {
        operator.run(Operation::SetSheetView { workbook: before.workbook, sheet, mode }).unwrap();
        let current = geometry();
        assert_eq!(current.view_mode, Some(mode));
        assert_eq!(current.zoom, zoom, "{mode:?}");
        assert_eq!(stamp().model, before.model);
    }
}

/// dc-971p.57: Page Break Preview carries the print pagination's breaks (the first row and column of each page after
/// the first, and whether stored); Normal and Page Layout carry none.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn page_break_preview_geometry_carries_the_pagination_breaks() {
    use calc_skin::SheetViewMode;
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, (1..=120).map(|row| enter(at(row, 1), "x")).collect());
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    assert_eq!(geometry().page_breaks, None);
    assert!(geometry().page_bodies.is_empty());
    let set = |mode| operator.run(Operation::SetSheetView { workbook: stamp().workbook, sheet, mode }).unwrap();
    set(SheetViewMode::PageBreakPreview);
    let breaks = geometry().page_breaks.expect("breaks in Page Break Preview");
    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    let mut tiny = BUDGET;
    tiny.cells = 119;
    assert!(matches!(
        operator.ask(query::PrintPreviewOf { sheet }.request(), tiny),
        Err(Refusal::OverBudget { .. })
    ));
    assert_eq!(preview.plan.breaks().rows, breaks.rows);
    assert_eq!(preview.plan.breaks().columns, breaks.columns);
    assert_eq!(preview.cells.cells.len(), 120);
    assert!(preview.cells.cells.iter().all(|cell| cell.text == "x"));
    assert!(breaks.rows.len() >= 1, "{breaks:?}");
    assert!((40..=60).contains(&breaks.rows[0].0), "{breaks:?}");
    assert!(breaks.rows.iter().all(|&(_, manual)| !manual) && breaks.columns.is_empty(), "{breaks:?}");
    let bodies: Vec<_> = preview.plan.pages.iter().map(|p| p.body).collect();
    assert_eq!(geometry().page_bodies, bodies);
    set(SheetViewMode::PageLayout);
    assert_eq!(geometry().page_breaks, None);
    assert_eq!(geometry().page_bodies, bodies);
}

/// A-068: the outline level buttons show every level up to the one chosen and collapse the rest.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn outline_level_buttons_expand_to_the_chosen_level_in_one_edit() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = |row| geometry().rows.iter().any(|&(at, _, hidden)| at == row && hidden);
    let group = |first, last| ModelChange::GroupBands { sheet, rows: true, first, last, group: true };
    operator.commit(revised(1, stamp(), group(2, 6))).unwrap();
    operator.commit(revised(2, stamp(), group(3, 4))).unwrap();
    let level = |level| ModelChange::OutlineLevel { sheet, rows: true, level };
    operator.commit(revised(3, stamp(), level(1))).unwrap();
    assert!((2..=6).all(hidden) && !hidden(7));
    operator.commit(revised(4, stamp(), level(2))).unwrap();
    assert!(hidden(3) && hidden(4) && !hidden(2) && !hidden(5) && !hidden(6));
    operator.commit(revised(5, stamp(), level(3))).unwrap();
    assert!((2..=7).all(|row| !hidden(row)));
    operator.run(Operation::Undo).unwrap();
    assert!(hidden(3) && hidden(4) && !hidden(2));
    let refused = operator.commit(revised(6, stamp(), level(9)));
    assert!(matches!(refused, Err(Refusal::Excel { .. })), "{refused:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__auto_outline_groups_the_detail_of_summary_formulas() {
    use std::collections::BTreeSet;
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let auto = |area| ModelChange::AutoOutline { sheet, area };
    let groups = || {
        let geometry = ask(&operator, query::Geometry { sheet });
        let of = |bands: &[calc_skin::OutlineBand]| bands.iter().map(|band| (band.level, band.first, band.last)).collect::<BTreeSet<_>>();
        (of(&geometry.row_groups), of(&geometry.column_groups))
    };
    // Two subtotals and their total, and a total of each row beside it.
    let texts = [
        [(1, "1"), (2, "2"), (3, "=SUM(A1:B1)")], [(1, "3"), (2, "4"), (3, "=A2+B2")], [(1, "=SUM(A1:A2)"), (2, "=SUM(B1:B2)"), (3, "=SUM(A3:B3)")],
        [(1, "5"), (2, "6"), (3, "=SUM(A4:B4)")], [(1, "7"), (2, "8"), (3, "=SUM(A5:B5)")], [(1, "=SUM(A4:A5)"), (2, "=SUM(B4:B5)"), (3, "=SUM(A6:B6)")],
        [(1, "=A3+A6"), (2, "=B3+B6"), (3, "=SUM(A7:B7)")],
    ];
    let cells = (1..).zip(texts).flat_map(|(row, texts)| texts.map(move |(column, text)| enter(at(row, column), text))).collect();
    let mut data = batch(1, cells);
    (data.workbook, data.base) = (Some(stamp().workbook), Some(stamp().model));
    operator.commit(data).unwrap();
    while host.advance() {}
    operator.commit(revised(2, stamp(), ModelChange::GroupBands { sheet, rows: true, first: 20, last: 22, group: true })).unwrap();
    operator.commit(revised(3, stamp(), auto(None))).unwrap();
    // The group that was there is gone.
    assert_eq!(groups(), (BTreeSet::from([(1, 1, 6), (2, 1, 2), (2, 4, 5)]), BTreeSet::from([(1, 1, 2)])));
    operator.run(Operation::Undo).unwrap();
    assert_eq!(groups().0, BTreeSet::from([(1, 20, 22)]));
    operator.commit(revised(4, stamp(), auto(Some(Area(at(1, 1), at(3, 2)))))).unwrap();
    assert_eq!(groups(), (BTreeSet::from([(1, 1, 2)]), BTreeSet::new()));
    // Without a summary formula nothing changes.
    let refused = operator.commit(revised(5, stamp(), auto(Some(Area(at(1, 1), at(2, 2))))));
    assert!(matches!(&refused, Err(Refusal::Excel { reason }) if reason == "Cannot create an outline."), "{refused:?}");
    assert_eq!(groups().0, BTreeSet::from([(1, 1, 2)]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__clear_outline_removes_the_groups_and_keeps_hidden_rows() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let geometry = || ask(&operator, query::Geometry { sheet });
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || geometry().rows.iter().filter(|(_, _, hidden)| *hidden).map(|(row, ..)| *row).collect::<Vec<_>>();
    let group = |rows, first, last| ModelChange::GroupBands { sheet, rows, first, last, group: true };
    operator.commit(revised(1, stamp(), group(true, 2, 6))).unwrap();
    operator.commit(revised(2, stamp(), group(true, 3, 4))).unwrap();
    operator.commit(revised(3, stamp(), group(false, 2, 3))).unwrap();
    operator.commit(revised(4, stamp(), ModelChange::OutlineLevel { sheet, rows: true, level: 2 })).unwrap();
    assert_eq!(hidden(), [3, 4]);
    operator.commit(revised(5, stamp(), ModelChange::ClearOutline { sheet })).unwrap();
    assert!(geometry().row_groups.is_empty() && geometry().column_groups.is_empty());
    assert_eq!(hidden(), [3, 4]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!((geometry().row_groups.len(), geometry().column_groups.len()), (2, 1));
    // The outline's settings move the summary bands to the other side of their detail.
    let summaries = || {
        let geometry = geometry();
        let of = |bands: &[calc_skin::OutlineBand]| bands.iter().map(|band| (band.first, band.last, band.summary)).collect::<Vec<_>>();
        (geometry.summary_above, geometry.summary_left, of(&geometry.row_groups), of(&geometry.column_groups))
    };
    let before = summaries();
    assert!(!before.0 && !before.1 && before.2.iter().chain(&before.3).all(|(_, last, summary)| *summary == last + 1), "{before:?}");
    let settings = revised(6, stamp(), ModelChange::OutlineSummary { sheet, below: false, right: true });
    let preview = operator.preview(&settings, PreviewDepth::WritesOnly).unwrap();
    let source = SourceRef::Sheet(sheet);
    assert!(preview.properties.contains(&ModelPropertyDiff::Scope { source, property: ModelProperty::Outline }), "{preview:?}");
    operator.commit(settings).unwrap();
    let after = summaries();
    assert!(after.0 && !after.1 && after.2.iter().all(|(first, _, summary)| summary + 1 == *first), "{after:?}");
    assert_eq!(after.3, before.3);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(summaries(), before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__invalid_cells_and_statistics_are_counted() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![enter(at(2, 1), "a"), enter(at(3, 1), "c"), enter(at(4, 1), "=1+1"), enter(at(9, 4), "7")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::SetValidation {
        selected: Area(at(2, 1), at(5, 1)),
        settings: ValidationSettings::List { source: "a,b".into() },
    })).unwrap();
    let note = ReviewChange::NewNote { author: "Lee".into(), text: "First".into(), shown: false };
    operator.commit(revised(3, stamp(), ModelChange::ReviewCell { at: at(2, 1), change: note })).unwrap();
    let invalid = || ask(&operator, query::InvalidCellsOf { sheet });
    assert_eq!(invalid(), calc_skin::InvalidCells { cells: vec![at(3, 1), at(4, 1)], truncated: false });
    let mut right = batch(4, vec![enter(at(3, 1), "b")]);
    right.workbook = Some(stamp().workbook);
    right.base = Some(stamp().model);
    operator.commit(right).unwrap();
    assert_eq!(invalid().cells, [at(4, 1)]);
    let counts = calc_skin::ContentCounts { cells: 4, formulas: 1, notes: 1, ..Default::default() };
    assert_eq!(ask(&operator, query::StatisticsOf { sheet }), calc_skin::WorkbookStatistics {
        end: Some(at(9, 4)), sheet: counts, sheets: 1, book: counts,
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__an_advanced_filter_hides_rows_in_place_or_copies_the_records() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let rows = [["Name", "Qty"], ["Ann", "5"], ["Bo", "20"], ["Cy", "30"], ["bo", "20"]];
    let mut entries: Vec<_> = (1..).zip(rows).flat_map(|(row, cells)| (1..).zip(cells).map(move |(column, text)| enter(at(row, column), text))).collect();
    entries.extend([enter(at(1, 5), "Qty"), enter(at(2, 5), ">10"), enter(at(1, 7), "Name")]);
    let mut data = batch(1, entries);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let list = Area(at(1, 1), at(5, 2));
    let filter = |id, criteria, to, unique| operator.commit(revised(id, stamp(), ModelChange::AdvancedFilter { list, criteria, to, unique }));
    let criteria = Some(Area(at(1, 5), at(2, 5)));
    let hidden = || ask(&operator, query::Geometry { sheet }).rows.iter().filter(|(_, _, hidden)| *hidden).map(|(row, ..)| *row).collect::<Vec<_>>();
    let text = |row, column| ask(&operator, query::Cells { interest: Interest::Area(Area(at(row, column), at(row, column))) })
        .cells.first().map(|cell| cell.text.clone());
    filter(2, criteria, None, false).unwrap();
    assert_eq!(hidden(), [2]);
    filter(3, None, None, true).unwrap();
    assert_eq!(hidden(), [5], "bo with 20 again");
    filter(4, None, None, false).unwrap();
    assert_eq!(hidden(), [] as [u32; 0]);
    filter(5, criteria, Some(Area(at(1, 7), at(1, 7))), true).unwrap();
    assert_eq!([text(1, 7), text(2, 7), text(3, 7), text(4, 7)], [Some("Name".into()), Some("Bo".into()), Some("Cy".into()), None]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(text(2, 7), None);
    let refused = filter(6, Some(Area(at(2, 5), at(3, 5))), None, false);
    assert!(refused.is_err(), "{refused:?}");
}

/// Shift+F11: a new worksheet goes before the one named, takes the next free "SheetN", and Undo removes it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn insert_worksheet_before_places_a_new_sheet_ahead_of_the_active_one() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let names = || host.with_session(SelectionCause::Open, |s| {
        s.host().sheets().iter().map(|sheet| sheet.name().text().to_string_lossy()).collect::<Vec<_>>()
    });
    assert_eq!(names(), vec!["Sheet1"]);
    operator.commit(revised(1, stamp(), ModelChange::InsertWorksheetBefore { before: sheet })).unwrap();
    assert_eq!(names(), vec!["Sheet2", "Sheet1"]);
    operator.commit(revised(2, stamp(), ModelChange::InsertWorksheetBefore { before: sheet })).unwrap();
    assert_eq!(names(), vec!["Sheet2", "Sheet3", "Sheet1"]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(names(), vec!["Sheet2", "Sheet1"]);
}

/// HOST_LAYERS 4.10, 5.7 (dc-5namd): the skin host is a face over the runtime's session. A selection another
/// face makes through the runtime reaches a page connection as one `Event::Selection`, caused by that actor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_selection_made_through_the_runtime_reaches_the_page_connection() {
    use calc_host::automation::{Actor, HostRuntime, ViewCommand};
    use calc_host::portability::{HostKind, HostProfile};
    use calc_host::value::{CellKey, Selection as HostSelection};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = port(&host);
    page.next_frame().unwrap(); // the opening frame

    let at = CellKey::new(sheet, 4, 2).unwrap();
    runtime
        .execute_view(Actor::Macro, ViewCommand::Select { window: 1, workbook: issued, selection: HostSelection::cell(at) })
        .unwrap();

    let frame = page.next_frame().unwrap().expect("the selection is a frame");
    let selections: Vec<_> = frame
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Selection { selection, cause } => Some((selection.active, cause.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(selections, vec![(Some(Key::of(at)), SelectionCause::Macro { procedure: String::new() })]);
    // Once: the next frame has nothing more to say about it.
    assert!(page.next_frame().unwrap().is_none_or(|f| f.events.is_empty()));
}

/// dc-5namd: `Application.StatusBar` set by a macro through the runtime is seen on the page feed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_status_bar_set_through_the_runtime_reaches_the_page_connection() {
    use calc_host::automation::{Actor, AppCommand, HostRuntime};
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = port(&host);
    page.next_frame().unwrap();
    runtime.execute_app(Actor::Macro, AppCommand::SetStatusBar(Some("Working".into()))).unwrap();
    let frame = page.next_frame().unwrap().expect("the status is a frame");
    assert_eq!(frame.events, vec![Event::StatusBar { text: Some("Working".into()) }]);
    assert!(page.next_frame().unwrap().is_none_or(|f| f.events.is_empty()));
}

/// dc-e3kz8 (HOST_LAYERS 5.7): the page's settled scroll report is the runtime's record; an older report is refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_settled_scroll_report_is_kept_by_the_runtime() {
    use calc_host::automation::HostRuntime;
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet_id = session.host().sheets()[0].id();
    let shared = Rc::new(RefCell::new(session));
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(shared.clone());
    let host = SkinHost::attach(runtime, issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let shown = page.ask(query::CalcState.request(), BUDGET).unwrap().stamp.workbook;
    let report = |row, column, client_seq, workbook| {
        let reply = page.handle(Packet {
            envelope: Envelope::new(
                client_seq,
                Message::WorkbookRequest(WorkbookRequest::ReportScroll {
                    sheet: Sheet::of(sheet_id),
                    row,
                    column,
                    client_seq,
                    workbook,
                }),
            ),
            bytes: None,
        });
        reply.envelope.message
    };
    assert_eq!(report(40, 3, 1, Some(shown)), Message::WorkbookReply(WorkbookReply::Accepted));
    assert_eq!(shared.borrow().host().sheet_view(sheet_id).unwrap().top_left, Some((40, 3)));
    // An older report does not move it back.
    assert!(matches!(report(2, 2, 1, None), Message::Failure(_)));
    // Nor does one that left the page for a workbook that has closed since.
    assert!(matches!(report(9, 9, 2, Some(calc_skin::WorkbookId(shown.0 + 1))), Message::Failure(_)));
    assert_eq!(shared.borrow().host().sheet_view(sheet_id).unwrap().top_left, Some((40, 3)));
}

/// dc-tz46c: a page's Copy is the runtime's marked copy (one owner of CutCopyMode): the feed carries it, and clearing it
/// from the object model side (`Application.CutCopyMode = False`) ends what the page can paste.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_copy_is_the_runtimes_marked_copy() {
    use calc_host::automation::{Actor, AppCommand, HostRuntime, RuntimeEvent};
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let feed = runtime.subscribe();
    let page = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let b1 = Key(sheet.0, sheet.1, 1, 2);
    let c1 = Key(sheet.0, sheet.1, 1, 3);
    page.commit(batch(1, vec![enter(a1, "5")])).unwrap();
    while host.advance() {}
    let workbook = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    page.run(Operation::CopyCells { workbook, copy: 1, from: Area(a1, a1) }).unwrap();
    let marked: Vec<_> = feed
        .next_batch()
        .into_iter()
        .filter_map(|fed| match fed.event {
            RuntimeEvent::CopyMark(mark) => Some((fed.actor, mark.map(|m| (m.top, m.left, m.bottom, m.right, m.cut)))),
            _ => None,
        })
        .collect();
    assert_eq!(marked, vec![(Actor::User, Some((1, 1, 1, 1, false)))]);
    let paste = |batch_id, to| {
        let stamp = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut paste = batch(
            batch_id,
            vec![Change::Model(ModelChange::PasteCopied { copy: 1, to: Area(to, to), contents: PasteContents::Values })],
        );
        paste.workbook = Some(stamp.workbook);
        paste.base = Some(stamp.model);
        page.commit(paste)
    };
    paste(2, b1).unwrap();
    // The object model clears the mark: nothing is left to paste.
    runtime.execute_app(Actor::Macro, AppCommand::ClearMark).unwrap();
    assert!(paste(3, c1).is_err());
}

/// The commit of a change uses what its preview prepared, unless anything it was made from has changed since.
/// Native-only: drives the runtime's clipboard.
#[test]
fn dc_2y7n7_2__a_commit_after_its_preview_is_the_commit_alone() {
    use calc_host::automation::{Actor, AppCommand, HostRuntime};
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let run = |previews: bool| {
        let source = Arc::new(MemorySource::new(blank_package()));
        let session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        let sheet = Sheet::of(session.host().sheets()[0].id());
        let runtime = HostRuntime::new();
        let book = Rc::new(RefCell::new(session));
        let issued = runtime.adopt(book.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
        let (page, other) = (port(&host), port(&host));
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        page.commit(batch(1, vec![enter(at(1, 1), "5")])).unwrap();
        page.commit(batch(2, vec![enter(at(1, 3), "=A1*2")])).unwrap();
        while host.advance() {}
        let stamp = || page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        page.run(Operation::CopyCells { workbook: stamp().workbook, copy: 1, from: Area(at(1, 3), at(1, 3)) }).unwrap();
        let paste = |number, row| {
            let change = ModelChange::PasteCopied { copy: 1, to: Area(at(1, row), at(40, row)), contents: PasteContents::Formulas };
            let mut paste = batch(number, vec![Change::Model(change)]);
            (paste.workbook, paste.base) = (Some(stamp().workbook), Some(stamp().model));
            paste
        };
        let previewed = |paste: &Batch| {
            if previews {
                assert_eq!(page.preview(paste, PreviewDepth::WritesOnly).unwrap().writes.len(), 40);
            }
        };
        let first = paste(3, 4);
        previewed(&first);
        page.commit(first).unwrap();
        // Another connection's entry between the two: the paste was made for the workbook before it.
        let second = paste(4, 5);
        previewed(&second);
        other.commit(batch(1, vec![enter(at(2, 1), "7")])).unwrap();
        let after = page.commit(second).is_ok();
        // The copy is gone between the two.
        let third = paste(5, 6);
        previewed(&third);
        runtime.execute_app(Actor::Macro, AppCommand::ClearMark).unwrap();
        assert!(page.commit(third).is_err());
        while host.advance() {}
        let book = book.borrow();
        let held: Vec<_> = (1..=41).flat_map(|row| (1..=6).map(move |column| (row, column))).map(|(row, column)| {
            let at = calc_host::value::CellKey::new(sheet.id(), row, column).unwrap();
            calc_host::shown_formula(book.host().model(), at)
        }).collect();
        assert_eq!(held[39 * 6 + 3].as_deref(), Some("=B40*2"));
        (after, held)
    };
    assert_eq!(run(true), run(false));
}

/// dc-6974d: a page on window 2 edits and undoes against window 2's selection: the history entry records the
/// selection window 2 held, and Undo brings window 2 (not window 1) back to it.
/// Native-only: drives the runtime's window table.
#[test]
fn a_page_on_window_two_undoes_to_its_own_windows_selection() {
    use calc_host::automation::{Actor, HostRuntime, ViewCommand};
    use calc_host::portability::{HostKind, HostProfile};
    use calc_host::value::{CellKey, Selection as HostSelection};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    assert_eq!(runtime.open_window(issued), Some(2));
    let two = SkinHost::attach_window(
        runtime.clone(),
        issued,
        calc_skin_host::WindowAttachment::Window(2),
        false,
        HostProfile::new(HostKind::local()),
    )
    .unwrap();
    let page = port(&two);
    let key = |row, column| CellKey::new(sheet.id(), row, column).unwrap();
    let select = |window, at| {
        runtime
            .execute_view(Actor::User, ViewCommand::Select { workbook: issued, window, selection: HostSelection::cell(at) })
            .unwrap()
    };
    select(1, key(7, 7));
    select(2, key(2, 2));
    page.commit(batch(1, vec![enter(Key(sheet.0, sheet.1, 1, 1), "5")])).unwrap();
    while two.advance() {}
    select(2, key(9, 9));
    page.run(Operation::Undo).unwrap();
    assert_eq!(runtime.window_selection(issued, 2).active, Some(key(2, 2)), "window 2 went back to its own selection");
    assert_eq!(runtime.window_selection(issued, 1).active, Some(key(7, 7)), "window 1 was not touched");
}

/// dc-tz46c: the page's Find dialog and `Range.Find` share one set of settings, the runtime's: what a page searched with
/// is what a macro's `FindNext` repeats.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_find_leaves_its_settings_with_the_runtime() {
    use calc_host::automation::HostRuntime;
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    page.commit(batch(1, vec![enter(a1, "apple")])).unwrap();
    while host.advance() {}
    let settings = runtime.find_settings();
    assert_eq!((settings.what, settings.whole, settings.by_columns, settings.match_case), (None, false, false, false));
    let options = FindOptions {
        text: "app".into(),
        within: FindWithin::Sheet,
        order: FindOrder::ByColumns,
        look_in: FindLookIn::Values,
        match_case: true,
        entire_cell: true,
    };
    let scope = FindScope { sheet, areas: vec![Area(a1, a1)] };
    page.ask(WorkbookQuery::Find { offset: 0, scope, options }, BUDGET).unwrap();
    let settings = runtime.find_settings();
    assert_eq!(settings.what.as_deref(), Some("app"));
    assert!(settings.whole && settings.by_columns && settings.match_case && !settings.formulas);
}

/// dc-o8nc0: a page's own select is a runtime command: the session holds the one selection, `SelectionChange`
/// is raised once, and the page hears it once.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_select_is_the_sessions_one_selection_and_raises_selection_change_once() {
    use calc_host::WorkbookEventObserver;
    use calc_host::automation::HostRuntime;
    use calc_host::portability::{HostKind, HostProfile};
    use calc_host::value::{CellKey, GridArea};
    use std::cell::RefCell;
    use std::rc::Rc;
    struct Counter(Rc<RefCell<usize>>);
    impl WorkbookEventObserver for Counter {
        fn selection_changed(&self, _: &mut HostSession, _: calc_host::value::SheetId, _: &[GridArea]) -> Result<(), String> {
            *self.0.borrow_mut() += 1;
            Ok(())
        }
    }
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), issued, false, HostProfile::new(HostKind::local())).unwrap();
    let page = port(&host);
    page.next_frame().unwrap();
    let held = runtime.session_of(issued).unwrap();
    let changes = Rc::new(RefCell::new(0usize));
    held.borrow_mut().add_workbook_event_observer(Rc::new(Counter(changes.clone())));

    let at = CellKey::new(sheet, 4, 4).unwrap();
    page.select(
        Selection {
            seq: 1,
            target: SourceRef::Cells { sheet: Sheet::of(sheet), areas: vec![Area::of(GridArea::cell(at))] },
            active: Some(Key::of(at)),
            grouped: vec![],
            item: None,
        },
        1,
    )
    .unwrap();
    assert_eq!(held.borrow().selection().active, Some(at));
    assert_eq!(*changes.borrow(), 1);
    let mut heard = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        for event in frame.events {
            if let Event::Selection { selection, .. } = event {
                heard.push(selection.active);
            }
        }
    }
    assert_eq!(heard, vec![Some(Key::of(at))]);
}

/// dc-uhw52 (review 2026-12-02 F1): a real VBA project run from the page is a scope of the page's runtime. Its
/// `StatusBar` reaches the page connection as a status event, its `Select` as a selection caused by the macro, and its
/// `Range.Copy` replaces the page's copy on the one clipboard, with `CopyMark` on the feed the page listens to.
///
/// Native-only: loads a real vbaProject through calc-doc.
#[test]
fn a_macro_run_from_the_page_shares_the_pages_runtime() {
    use calc_host::automation::{Actor, RuntimeEvent};
    let package = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: "Option Explicit\nPublic Sub Go()\n Application.StatusBar = \"Working\"\n Range(\"B2:C3\").Select\n Range(\"B2:C3\").Copy\nEnd Sub\n",
    }])
    .unwrap();
    let session = HostSession::open_named(
        Arc::new(MemorySource::new(package)),
        &OpenPolicy::default(),
        HostOptions::default(),
        "Macro.xlsm",
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    let host = SkinHost::new(session);
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    let runtime = host.runtime();
    let feed = runtime.subscribe();
    page.next_frame().unwrap();
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let workbook = page.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    page.run(Operation::CopyCells { workbook, copy: 1, from: Area(a1, a1) }).unwrap();
    let adopted = runtime.marked_copy().expect("the page's copy is marked").workbook;
    assert!(runtime.page_copy(adopted).is_some());
    feed.next_batch();

    page.run(Operation::SetMacroSecurity(MacroSecurity::Guarded)).unwrap();
    let reply = page.handle(Packet {
        envelope: Envelope::new(9, Message::WorkbookRequest(WorkbookRequest::ReviewMacro { procedure: Some("Module1.Go".into()) })),
        bytes: None,
    });
    let Message::WorkbookReply(WorkbookReply::MacroReview(review)) = reply.envelope.message else { panic!("{:?}", reply.envelope.message) };
    let approval = review.approval.expect("a Guarded review approves");
    let reply = page.handle(Packet {
        envelope: Envelope::new(10, Message::WorkbookRequest(WorkbookRequest::Run(Operation::RunMacro { approval }))),
        bytes: None,
    });
    let Message::WorkbookReply(WorkbookReply::MacroRun(run)) = reply.envelope.message else { panic!("{:?}", reply.envelope.message) };
    assert_eq!(run.error, None);

    let mut events = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        events.extend(frame.events);
    }
    assert!(events.contains(&Event::StatusBar { text: Some("Working".into()) }), "{events:?}");
    let selected: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Selection { selection, cause } => Some((selection.active, cause.clone())),
            _ => None,
        })
        .collect();
    let b2 = Key(sheet.0, sheet.1, 2, 2);
    assert!(
        selected.iter().any(|(active, cause)| *active == Some(b2) && matches!(cause, SelectionCause::Macro { .. })),
        "{selected:?}"
    );
    let marks: Vec<_> = feed
        .next_batch()
        .into_iter()
        .filter_map(|fed| match fed.event {
            RuntimeEvent::CopyMark(mark) => Some((fed.actor, mark.map(|m| (m.top, m.left, m.bottom, m.right)))),
            _ => None,
        })
        .collect();
    assert_eq!(marks, vec![(Actor::Macro, Some((2, 2, 3, 3)))]);
    // The macro's Copy replaced the page's: nothing of the page's is left to paste.
    assert!(runtime.page_copy(adopted).is_none());
}

/// dc-iwwzy (review 2026-12-02 F2): the runtime issues a workbook's one identity when it adopts the session; a face
/// that opens a workbook in a runtime is handed that id, and window 1's selection under it is the page's selection
/// (no caller picks a key, no test aligns ids by hand). Two tabs get two ids.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_iwwzy__a_workbook_opened_in_a_runtime_has_the_id_the_runtime_issued() {
    use calc_host::automation::{Actor, HostRuntime, ViewCommand};
    use calc_host::value::{CellKey, Selection as HostSelection};
    let runtime = HostRuntime::new();
    let (first, first_id) = calc_skin_host::WireSession::open_blank_in(runtime.clone()).unwrap();
    let (_second, second_id) = calc_skin_host::WireSession::open_blank_in(runtime.clone()).unwrap();
    assert_ne!(first_id, second_id, "each workbook is issued its own id");
    let held = runtime.session_of(first_id).expect("the runtime holds the session under the issued id");
    let sheet = held.borrow().host().sheets()[0].id();
    let at = CellKey::new(sheet, 4, 2).unwrap();
    runtime
        .execute_view(Actor::Macro, ViewCommand::Select { window: 1, workbook: first_id, selection: HostSelection::cell(at) })
        .unwrap();
    assert_eq!(runtime.window_selection(first_id, 1).active, Some(at));
    assert_eq!(held.borrow().selection().active, Some(at), "the session reads the window's selection");
    assert_ne!(runtime.window_selection(second_id, 1).active, Some(at), "the other tab is untouched");
    drop(first);
}

/// dc-5namd (HOST_LAYERS 5.7): a page connection attaches to one window of the workbook; its settled scroll report
/// is that window's record, not window 1's. A connection that follows the active window reports to whichever window
/// is active when it acts, and attaching to a window that is not open is refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_attached_to_a_window_reports_scroll_to_that_window() {
    use calc_host::automation::HostRuntime;
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet_id = session.host().sheets()[0].id();
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let profile = || HostProfile::new(HostKind::local());
    assert!(
        SkinHost::attach_window(runtime.clone(), issued, WindowAttachment::Window(2), false, profile()).is_none(),
        "window 2 is not open yet"
    );
    assert_eq!(runtime.open_window(issued), Some(2));
    let on_two = SkinHost::attach_window(runtime.clone(), issued, WindowAttachment::Window(2), false, profile()).unwrap();
    let on_one = SkinHost::attach(runtime.clone(), issued, false, profile()).unwrap();
    let following =
        SkinHost::attach_window(runtime.clone(), issued, WindowAttachment::FollowActive, false, profile()).unwrap();
    let origin = || Origin::User { view: ViewId("classic".into()) };
    let report = |host: &SkinHost, row, column, client_seq| {
        let page = host.connect(origin(), WritePolicy::Commit);
        page.welcome().unwrap();
        let reply = page.handle(Packet {
            envelope: Envelope::new(
                client_seq,
                Message::WorkbookRequest(WorkbookRequest::ReportScroll { sheet: Sheet::of(sheet_id), row, column, client_seq, workbook: None }),
            ),
            bytes: None,
        });
        assert_eq!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Accepted));
    };
    report(&on_two, 40, 3, 1);
    assert_eq!(runtime.window_view(issued, 2, sheet_id), Some((100, (40, 3))));
    assert_eq!(runtime.window_view(issued, 1, sheet_id), Some((100, (1, 1))), "window 1 did not move");
    report(&on_one, 7, 2, 1);
    assert_eq!(runtime.window_view(issued, 1, sheet_id), Some((100, (7, 2))));
    assert_eq!(runtime.window_view(issued, 2, sheet_id), Some((100, (40, 3))));
    // Window 2 is the active one (NewWindow made it so); a following page reports to it.
    report(&following, 90, 5, 1);
    assert_eq!(runtime.window_view(issued, 2, sheet_id), Some((100, (90, 5))));
    assert_eq!(runtime.window_view(issued, 1, sheet_id), Some((100, (7, 2))));
}

/// dc-e3kz8 (HOST_LAYERS 5.7, 8.2 acceptance 4): a page that reconnects (a reload) to the same runtime window asks where
/// it was scrolled and gets the settled report of the page before it; a connection on another window gets that window's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_reconnected_page_is_told_where_its_window_was_scrolled() {
    use calc_host::automation::HostRuntime;
    use calc_host::portability::{HostKind, HostProfile};
    use std::cell::RefCell;
    use std::rc::Rc;
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet_id = session.host().sheets()[0].id();
    let sheet = Sheet::of(sheet_id);
    let runtime = HostRuntime::new();
    let issued = runtime.adopt(Rc::new(RefCell::new(session)));
    let profile = || HostProfile::new(HostKind::local());
    let origin = || Origin::User { view: ViewId("classic".into()) };
    let send = |page: &calc_skin_host::Connection, request, message| {
        page.handle(Packet { envelope: Envelope::new(request, Message::WorkbookRequest(message)), bytes: None })
            .envelope
            .message
    };
    let first = SkinHost::attach(runtime.clone(), issued, false, profile()).unwrap();
    let page = first.connect(origin(), WritePolicy::Commit);
    page.welcome().unwrap();
    assert_eq!(
        send(&page, 1, WorkbookRequest::AskScroll { sheet }),
        Message::WorkbookReply(WorkbookReply::Scroll { sheet, row: 1, column: 1, zoom: 100 })
    );
    send(&page, 2, WorkbookRequest::ReportScroll { sheet, row: 40, column: 3, client_seq: 1, workbook: None });
    // The page reloads: a new connection, a new host, the same runtime.
    drop(page);
    drop(first);
    let again = SkinHost::attach(runtime.clone(), issued, false, profile()).unwrap();
    let page = again.connect(origin(), WritePolicy::Commit);
    page.welcome().unwrap();
    assert_eq!(
        send(&page, 1, WorkbookRequest::AskScroll { sheet }),
        Message::WorkbookReply(WorkbookReply::Scroll { sheet, row: 40, column: 3, zoom: 100 })
    );
    runtime.open_window(issued).unwrap();
    let other = SkinHost::attach_window(runtime.clone(), issued, WindowAttachment::Window(2), false, profile()).unwrap();
    let page = other.connect(origin(), WritePolicy::Commit);
    page.welcome().unwrap();
    assert_eq!(
        send(&page, 1, WorkbookRequest::AskScroll { sheet }),
        Message::WorkbookReply(WorkbookReply::Scroll { sheet, row: 40, column: 3, zoom: 100 }),
        "a new window starts from what the active window shows"
    );
}


// dc-usr2c: the anchored binding check through the host (SKIN_ARCHITECTURE 12.2).

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_usr2c__a_relocated_anchor_fails_the_binding_check_until_it_is_confirmed() {
    use calc_host::{CellEdit, SkinIntent};
    let (host, sheet) = workbook();
    let connection = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let b1 = Key(sheet.0, sheet.1, 1, 2);
    let anchor = AnchorId(NonZeroU128::new(31).unwrap());
    connection
        .commit(batch(1, vec![
            enter(a1, "3"),
            Change::Presentation(PresentationChange::Bind { anchor, source: target(a1) }),
        ]))
        .unwrap();
    let read = |address: &str| {
        let request = query::BoundInput { bound: Bound { anchor, address: address.into() } };
        query::BoundInput::decode(connection.ask(request.request(), BUDGET)?)
    };
    assert_eq!(read("Sheet1!A1").unwrap().body.input, "3");

    // A load found the block one column over: the anchor points there, marked unconfirmed.
    host.with_session(SelectionCause::Open, |session| {
        let part = session.host().model().view_part().as_ref().clone();
        let moved = part.anchor(anchor).unwrap().relocated(
            calc_host::value::GridArea::cell(
                calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 2).unwrap(),
            ),
        );
        let part = part.with_anchor(moved.unwrap());
        assert!(session.dispatch(SkinIntent::Edit { edits: vec![CellEdit::View(Arc::new(part))] }).accepted());
    });
    // Neither the saved address nor the new one binds a page while the move is unconfirmed.
    assert!(read("Sheet1!A1").is_err());
    let unconfirmed = format!("{:?}", read("Sheet1!B1").unwrap_err());
    assert!(unconfirmed.contains("relocated"), "{unconfirmed}");

    // Confirming it is binding the anchor at the new address.
    connection
        .commit(batch(2, vec![Change::Presentation(PresentationChange::Bind { anchor, source: target(b1) })]))
        .unwrap();
    assert!(read("Sheet1!A1").is_err());
    read("Sheet1!B1").unwrap();
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_usr2c__a_name_anchor_resolves_while_the_name_exists() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let a1 = Key(sheet.0, sheet.1, 1, 1);
    let anchor = AnchorId(NonZeroU128::new(32).unwrap());
    let bind = |connection: &dyn Fn(Batch) -> Result<(), Refusal>, seq| {
        connection(batch(seq, vec![Change::Presentation(PresentationChange::Bind {
            anchor,
            source: SourceRef::Name { scope: NameScope::Workbook, name: "Rate".into() },
        })]))
    };
    let commit = |b: Batch| connection.commit(b).map(|_| ());
    // No such name yet: the bind is refused.
    assert!(bind(&commit, 1).is_err());
    let mut define = batch(2, vec![
            enter(a1, "0.25"),
            Change::Model(ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::Define { name: "Rate".into(), formula: "=Sheet1!$A$1".into(), comment: None },
            }),
        ]);
    define.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    connection.commit(define).unwrap();
    bind(&commit, 3).unwrap();
    let resolved = query::ResolveBound { bound: Bound { anchor, address: "Rate".into() } };
    let answer = query::ResolveBound::decode(connection.ask(resolved.request(), BUDGET).unwrap()).unwrap();
    assert_eq!(answer.body, SourceRef::Name { scope: NameScope::Workbook, name: "Rate".into() });
    // The name goes: the anchor stays, and the binding check refuses it.
    let mut remove = batch(4, vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Remove { name: "Rate".into() },
    })]);
    remove.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    connection.commit(remove).unwrap();
    assert!(connection.ask(resolved.request(), BUDGET).is_err());
}

/// Taking a name away asks first when a formula is left reading it, and not when the same change rewrites or
/// empties every cell that read it.
#[test]
fn removing_a_name_warns_only_about_readers_the_change_leaves() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row: u32| Key(sheet.0, sheet.1, row, 1);
    let on = |id: u64, changes: Vec<Change>| {
        let mut batch = batch(id, changes);
        batch.base = Some(port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
        batch
    };
    let name = |change| Change::Model(ModelChange::Name { scope: NameScope::Workbook, change });
    let remove = || name(NameChange::Remove { name: "Rate".into() });
    let clear = |row| Change::Model(ModelChange::ClearContents { areas: vec![Area(at(row), at(row))] });
    port.commit(on(1, vec![
        enter(at(1), "0.25"),
        name(NameChange::Define { name: "Rate".into(), formula: "=Sheet1!$A$1".into(), comment: None }),
    ])).unwrap();
    port.commit(on(2, vec![enter(at(2), "=Rate*2"), enter(at(3), "=Rate*3")])).unwrap();
    let mut id = 2;
    let mut warnings = |changes: Vec<Change>| {
        id += 1;
        port.preview(&on(id, changes), PreviewDepth::WritesOnly).unwrap().warnings
    };
    let warned = vec!["Other formulas read the name being removed.".to_owned()];
    assert_eq!(warnings(vec![remove()]), warned);
    assert_eq!(warnings(vec![remove(), enter(at(2), "=A1*2")]), warned);
    assert_eq!(warnings(vec![remove(), enter(at(2), "=A1*2"), enter(at(3), "=rate*4")]), warned);
    assert_eq!(warnings(vec![remove(), enter(at(2), "=A1*2"), clear(3)]), Vec::<String>::new());
}

/// A proposal group of an ordinary edit and a spill move: one preview, one atomic apply, one
/// Undo per unit in reverse commit order, and a refusal that applies neither when the workbook
/// changed after the move was reviewed.
fn spill_cell(operator: &calc_skin_host::Connection, key: Key) -> (String, RawValue) {
    let cells = ask(operator, query::Cells { interest: Interest::Area(Area(key, key)) }).cells;
    cells.first().map_or((String::new(), RawValue::Blank), |cell| (cell.input.clone(), cell.shown.value.clone()))
}

fn spill_group() -> (SkinHost, Sheet) {
    workbook()
}

fn spill_session(host: &SkinHost, sheet: Sheet) -> (calc_skin_host::Connection, calc_skin_host::Connection, Stamp) {
    let operator = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    operator.welcome().unwrap();
    let agent = host.connect(
        Origin::Agent { agent: "Jo".into(), proposal: "move-spill".into() },
        WritePolicy::Propose,
    );
    agent.welcome().unwrap();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(at(1, 5), "7"),
        enter(at(1, 1), "=SEQUENCE(3,2)"),
        enter(at(6, 1), "=SUM(A1#)"),
    ])).unwrap();
    while host.advance() {}
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    (operator, agent, stamp)
}

fn spill_units(sheet: Sheet, stamp: Stamp, edit_first: bool) -> Proposal {
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut edit = batch(1, vec![enter(at(1, 5), "9")]);
    edit.expects = vec![target(at(1, 5))];
    let mut cut = batch(1, vec![Change::Model(ModelChange::MoveSpillCell {
        anchor: at(1, 1), from: at(1, 1), to: at(1, 8), expected: stamp,
    })]);
    cut.expects = vec![SourceRef::Workbook];
    let unit = |id: &str, batch| ProposalUnit { id: UnitId(id.into()), needs: Vec::new(), batch };
    let mut units = vec![unit("edit", edit), unit("move", cut)];
    if !edit_first {
        units.reverse();
    }
    Proposal { at: stamp, intent: "Move the spill".into(), units }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_proposal_group_moves_a_spill_with_an_edit_and_undoes_each_unit() {
    for edit_first in [true, false] {
        let (host, sheet) = spill_group();
        let (operator, agent, stamp) = spill_session(&host, sheet);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        agent.run(Operation::Propose(spill_units(sheet, stamp, edit_first))).unwrap();
        let proposal = ProposalId("move-spill".into());
        let both = vec![UnitId("edit".into()), UnitId("move".into())];
        let packet = operator.handle(Packet {
            envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::PreviewProposal {
                proposal: proposal.clone(),
                units: if edit_first { both.clone() } else { both.iter().rev().cloned().collect() },
                depth: PreviewDepth::WritesOnly,
            })),
            bytes: None,
        });
        let Message::WorkbookReply(WorkbookReply::Preview(preview)) = packet.envelope.message else {
            panic!("expected a preview");
        };
        assert!(preview.refusal.is_none(), "{preview:?}");
        assert!(preview.writes.iter().any(|write| write.at == at(1, 5)), "{preview:?}");
        assert!(preview.properties.iter().any(|property| matches!(property,
            ModelPropertyDiff::CellMoved { from, to } if *from == at(1, 1) && *to == at(1, 8)
        )), "{preview:?}");
        operator.run(Operation::Decide { proposal, accept: both, reject: Vec::new() }).unwrap();
        while host.advance() {}
        let cell = |key: Key| spill_cell(&operator, key);
        assert_eq!(cell(at(1, 5)).0, "9");
        assert_eq!(cell(at(1, 1)).0, "");
        assert_eq!(cell(at(1, 8)).0, "=SEQUENCE(3,2)");
        assert_eq!(cell(at(3, 9)).1, RawValue::Number { bits: 6.0f64.to_bits() });
        // The caller of the spill follows the move, as Excel moves a referenced cut range.
        assert_eq!(cell(at(6, 1)).0, "=SUM(H1#)");
        let history = ask(&operator, query::History);
        assert_eq!(history.undo.len(), 3);
        assert_eq!(history.undo[0].group, history.undo[1].group);
        let last = if edit_first { "move" } else { "edit" };
        assert_eq!(history.undo[0].proposal_unit.as_ref().map(|unit| unit.0.as_str()), Some(last));
        operator.run(Operation::Undo).unwrap();
        while host.advance() {}
        if edit_first {
            assert_eq!(cell(at(1, 1)).0, "=SEQUENCE(3,2)");
            assert_eq!(cell(at(1, 8)).0, "");
            assert_eq!(cell(at(6, 1)).0, "=SUM(A1#)");
            assert_eq!(cell(at(1, 5)).0, "9");
        } else {
            assert_eq!(cell(at(1, 5)).0, "7");
            assert_eq!(cell(at(1, 8)).0, "=SEQUENCE(3,2)");
        }
        operator.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(cell(at(1, 1)).0, "=SEQUENCE(3,2)");
        assert_eq!(cell(at(1, 5)).0, "7");
        assert_eq!(cell(at(6, 1)).0, "=SUM(A1#)");
        assert_eq!(cell(at(3, 2)).1, RawValue::Number { bits: 6.0f64.to_bits() });
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_proposal_group_with_a_spill_move_refuses_both_units_after_a_conflicting_edit() {
    for edit_first in [true, false] {
        let (host, sheet) = spill_group();
        let (operator, agent, stamp) = spill_session(&host, sheet);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        agent.run(Operation::Propose(spill_units(sheet, stamp, edit_first))).unwrap();
        operator.commit(batch(2, vec![enter(at(2, 4), "5")])).unwrap();
        while host.advance() {}
        let now = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let accept = vec![UnitId("edit".into()), UnitId("move".into())];
        let result = operator.run(Operation::Decide {
            proposal: ProposalId("move-spill".into()),
            accept: if edit_first { accept } else { accept.into_iter().rev().collect() },
            reject: Vec::new(),
        });
        assert!(matches!(result, Err(Refusal::Conflict { .. })), "edit_first={edit_first}: {result:?}");
        assert_eq!(operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp, now);
        let cell = |key: Key| spill_cell(&operator, key);
        assert_eq!(cell(at(1, 5)).0, "7");
        assert_eq!(cell(at(1, 1)).0, "=SEQUENCE(3,2)");
        assert_eq!(cell(at(1, 8)).0, "");
        assert_eq!(ask(&operator, query::History).undo.len(), 2);
    }
}

fn accepted_spill_group(edit_first: bool) -> (SkinHost, calc_skin_host::Connection, Sheet) {
    let (host, sheet) = spill_group();
    let (operator, agent, stamp) = spill_session(&host, sheet);
    agent.run(Operation::Propose(spill_units(sheet, stamp, edit_first))).unwrap();
    let both = vec![UnitId("edit".into()), UnitId("move".into())];
    operator.run(Operation::Decide {
        proposal: ProposalId("move-spill".into()),
        accept: if edit_first { both } else { both.into_iter().rev().collect() },
        reject: Vec::new(),
    }).unwrap();
    while host.advance() {}
    (host, operator, sheet)
}

fn selected(operator: &impl WorkbookPort) -> Vec<Area> {
    let cells = ask(operator, query::Cells { interest: Interest::Selection }).cells;
    cells.iter().map(|cell| Area(cell.at, cell.at)).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn redo_of_a_grouped_spill_move_replays_each_unit_in_commit_order() {
    for edit_first in [true, false] {
        let (host, operator, sheet) = accepted_spill_group(edit_first);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let cell = |key: Key| spill_cell(&operator, key);
        operator.run(Operation::Undo).unwrap();
        operator.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(cell(at(1, 1)).0, "=SEQUENCE(3,2)");
        assert_eq!(cell(at(1, 5)).0, "7");
        operator.run(Operation::Redo).unwrap();
        while host.advance() {}
        if edit_first {
            assert_eq!(cell(at(1, 5)).0, "9");
            assert_eq!(cell(at(1, 1)).0, "=SEQUENCE(3,2)");
        } else {
            assert_eq!(cell(at(1, 1)).0, "");
            assert_eq!(cell(at(1, 8)).0, "=SEQUENCE(3,2)");
            assert_eq!(cell(at(1, 5)).0, "7");
        }
        operator.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(cell(at(1, 5)).0, "9");
        assert_eq!(cell(at(1, 1)).0, "");
        assert_eq!(cell(at(1, 8)).0, "=SEQUENCE(3,2)");
        assert_eq!(cell(at(6, 1)).0, "=SUM(H1#)");
        assert_eq!(cell(at(3, 9)).1, RawValue::Number { bits: 6.0f64.to_bits() });
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_grouped_spill_move_leaves_the_selection_on_the_moved_spill_and_undo_follows_each_unit() {
    for edit_first in [true, false] {
        let (host, operator, sheet) = accepted_spill_group(edit_first);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let moved = selected(&operator);
        assert!(moved.iter().any(|area| area.0 == at(1, 8)), "edit_first={edit_first}: {moved:?}");
        // The unit committed last is undone first. With the move first, undoing the edit keeps the
        // selection the move left; with the edit first, undoing the move gives back the old one.
        operator.run(Operation::Undo).unwrap();
        while host.advance() {}
        let after_one = selected(&operator);
        if edit_first {
            assert!(!after_one.iter().any(|area| area.0 == at(1, 8)), "{after_one:?}");
        } else {
            assert_eq!(after_one, moved, "undoing the edit must not undo the move's selection");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_spill_move_group_previews_its_effects() {
    let (host, sheet) = spill_group();
    let (operator, agent, stamp) = spill_session(&host, sheet);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    agent.run(Operation::Propose(spill_units(sheet, stamp, true))).unwrap();
    let packet = operator.handle(Packet {
        envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::PreviewProposal {
            proposal: ProposalId("move-spill".into()),
            units: vec![UnitId("edit".into()), UnitId("move".into())],
            depth: PreviewDepth::WithEffects { budget: BUDGET },
        })),
        bytes: None,
    });
    let Message::WorkbookReply(WorkbookReply::Preview(preview)) = packet.envelope.message else {
        panic!("expected a preview");
    };
    assert!(preview.refusal.is_none(), "{preview:?}");
    assert!(preview.properties.iter().any(|property| matches!(property,
        ModelPropertyDiff::CellMoved { from, to } if *from == at(1, 1) && *to == at(1, 8)
    )), "{preview:?}");
    // The moved spill's new cells are among the effects.
    assert!(preview.effects.iter().any(|effect| effect.at == at(3, 9)), "{:?}", preview.effects);
    // A preview changes nothing.
    assert_eq!(spill_cell(&operator, at(1, 1)).0, "=SEQUENCE(3,2)");
    assert_eq!(spill_cell(&operator, at(1, 5)).0, "7");
}

/// A fetch route that records what reached it.
#[derive(Debug, Default)]
struct RecordingFetch(std::cell::RefCell<Vec<String>>);

impl calc_func::FetchRoute for RecordingFetch {
    fn begin(&self, request: calc_func::FetchRequest) -> u64 {
        let mut seen = self.0.borrow_mut();
        seen.push(request.url);
        seen.len() as u64
    }
}

/// dc-psyfa: a workbook the page switches to Guarded decides its outside-reach formulas before any
/// macro runs, as the worker does: WEBSERVICE is denied and audited, and Unguarded lets it through.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn choosing_guarded_mediates_the_workbooks_formula_routes() {
    let (host, sheet) = workbook();
    let route = std::rc::Rc::new(RecordingFetch::default());
    host.with_session(SelectionCause::Open, |session| session.set_fetch_route(route.clone()));
    let page = port(&host);
    let level = || host.with_session(SelectionCause::Open, |session| session.formula_policy().level());
    // The connection starts at Off, which denies outside reach as Guarded does (dc-psyfa D1).
    assert_eq!(level(), MacroSecurity::Off);

    page.run(Operation::SetMacroSecurity(MacroSecurity::Guarded)).unwrap();
    assert_eq!(level(), MacroSecurity::Guarded);
    let b1 = Key(sheet.0, sheet.1, 1, 2);
    page.commit(batch(1, vec![enter(b1, "=WEBSERVICE(\"https://example.invalid/a\")")])).unwrap();
    while page.next_frame().unwrap().is_some() {}
    assert!(route.0.borrow().is_empty(), "no fetch starts under Guarded");
    let audit = host.with_session(SelectionCause::Open, |session| session.drain_formula_audit());
    assert!(
        audit.iter().any(|record| record.route == "WEBSERVICE" && record.capability == "network" && !record.allowed),
        "{audit:?}"
    );

    page.run(Operation::SetMacroSecurity(MacroSecurity::Unguarded)).unwrap();
    assert_eq!(level(), MacroSecurity::Unguarded);
    page.run(Operation::SetMacroSecurity(MacroSecurity::Off)).unwrap();
    assert_eq!(level(), MacroSecurity::Off);
}

/// dc-dac89, dc-7e5b6: a workbook the program saves counts as unchanged until it is edited again,
/// takes the name and place it was saved under, and its file holds what was shown. A failed write
/// leaves it changed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_saved_workbook_is_unchanged_until_it_is_edited_again() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    assert!(!host.file().unwrap().unsaved, "a workbook just opened has no changes");
    operator.commit(batch(1, vec![enter(at, "5")])).unwrap();
    while host.advance() {}
    assert!(host.file().unwrap().unsaved);
    assert!(ask(&operator, query::CloseSummaryOf).has_changes);

    let refused = host.save_as("C:\\Work\\Sales.xlsx", calc_host::SpreadsheetFormat::Xlsx, |_| Err("the disk is full".into()));
    assert_eq!(refused, Err("the disk is full".to_owned()));
    assert!(host.file().unwrap().unsaved, "a failed write leaves the workbook changed");
    assert_eq!(host.file().unwrap().location, None);

    let mut written = Vec::new();
    let saved = host.save_as("C:\\Work\\Sales.xlsx", calc_host::SpreadsheetFormat::Xlsx, |bytes| {
        written = bytes.to_vec();
        Ok(())
    });
    assert_eq!(saved, Ok(true));
    let file = host.file().unwrap();
    assert!(!file.unsaved, "saved: no changes");
    assert_eq!(file.name, "Sales.xlsx");
    assert_eq!(file.location.as_deref(), Some("C:\\Work\\Sales.xlsx"));
    assert!(!ask(&operator, query::CloseSummaryOf).has_changes);

    let reopened = SkinHost::new(
        HostSession::open(Arc::new(MemorySource::new(written)), &OpenPolicy::default(), HostOptions::default()).unwrap(),
    );
    let reread = port(&reopened);
    let sheet = Sheet::of(reopened.with_session(SelectionCause::Open, |session| session.host().sheets()[0].id()));
    let at_again = Key(sheet.0, sheet.1, 1, 1);
    let cells = ask(&reread, query::Cells { interest: Interest::Area(Area(at_again, at_again)) }).cells;
    assert_eq!(cells[0].shown.value, RawValue::Number { bits: 5.0f64.to_bits() }, "the file holds what was shown");

    operator.commit(batch(2, vec![enter(at, "6")])).unwrap();
    assert!(host.file().unwrap().unsaved, "an edit after the save is a change again");
}

/// dc-7e5b6: in the program, NOW reads the machine's clock the program gives the workbook, at once
/// and at each recalculation the person asks for (F9), as the old page's worker does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn now_reads_the_clock_the_program_gives() {
    fn noon() -> Option<f64> {
        Some(46_000.5)
    }
    let (host, sheet) = workbook();
    host.set_wall_clock(noon);
    let operator = port(&host);
    let at = Key(sheet.0, sheet.1, 1, 1);
    operator.commit(batch(1, vec![enter(at, "=NOW()")])).unwrap();
    while host.advance() {}
    let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at, at)) }).cells;
    assert_eq!(cells[0].shown.value, RawValue::Number { bits: 46_000.5f64.to_bits() });
}

/// dc-7e5b6: a General cell typed =NOW() shows a date and time and =TODAY() a date, as in Excel
/// (Windows, 2026-12-11: Classic showed 46367.20518); a cell formatted otherwise keeps its format,
/// and one Undo takes the entry and its format away together.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn now_and_today_typed_into_a_general_cell_show_a_date() {
    fn noon() -> Option<f64> {
        Some(46_000.5)
    }
    let (host, sheet) = localized_workbook();
    host.set_wall_clock(noon);
    let operator = port(&host);
    let key = |row| Key(sheet.0, sheet.1, row, 1);
    let shown = |row| {
        while host.advance() {}
        let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(key(row), key(row))) }).cells;
        cells.first().map(|cell| cell.text.clone()).unwrap_or_default()
    };
    let widths = || ask(&operator, query::Geometry { sheet }).columns;
    let original = widths();
    operator.commit(batch(1, vec![enter(key(1), "=NOW()")])).unwrap();
    assert_eq!(shown(1), "12/9/2025 12:00");
    assert!(widths().iter().any(|&(first, last, size, hidden)| {
        first == 1 && last == 1 && !hidden && size.is_some_and(|width| width >= 15.)
    }));
    operator.run(Operation::Undo).unwrap();
    assert_eq!(shown(1), "");
    assert_eq!(widths(), original, "the entry and its column width undo together");
    operator.commit(batch(2, vec![enter(key(1), "=NOW()")])).unwrap();
    assert_eq!(shown(1), "12/9/2025 12:00");
    operator.commit(batch(3, vec![enter(key(2), "=today( )")])).unwrap();
    assert_eq!(shown(2), "12/9/2025");
    // A3 formatted 0.00 first keeps that format.
    operator.commit(batch(4, vec![enter(key(3), "1")])).unwrap();
    let at = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(format_cells(5, at, vec![Area(key(3), key(3))], CellFormatting {
        number_format: Some("0.00".into()),
        ..Default::default()
    })).unwrap();
    operator.commit(batch(6, vec![enter(key(3), "=NOW()")])).unwrap();
    assert_eq!(shown(3), "46000.50");
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    operator.run(Operation::Undo).unwrap();
    assert_eq!(shown(2), "");
    // Typed again after the Undo, 2 shows as a number: the date format went with the entry.
    operator.commit(batch(7, vec![enter(key(2), "2")])).unwrap();
    assert_eq!(shown(2), "2");
    let fresh = Key(sheet.0, sheet.1, 1, 2);
    operator.commit(batch(8, vec![enter(fresh, "123456789012")])).unwrap();
    assert!(widths().iter().any(|&(first, last, size, hidden)| {
        first == 2 && last == 2 && !hidden && size.is_some_and(|width| width >= 12.)
    }), "{:?}", widths());
    operator.run(Operation::Undo).unwrap();
    assert!(!widths().iter().any(|&(first, last, _, _)| first <= 2 && last >= 2));
}

/// The form controls that print come with the page, with what they show now. Draft leaves them out, as it does shapes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_57__form_controls_print() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/form-controls.xlsx"));
    let operator = port(&host);
    let shown = read_objects(&operator, sheet).controls;
    assert!(!shown.is_empty());
    let mut printed = shown.clone();
    host.with_session(SelectionCause::Open, |session| {
        let controls = session.host().model().definitions().controls(sheet.id());
        printed.retain(|control| controls.iter().any(|held| held.id == control.id && held.prints));
    });
    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    assert_eq!(preview.controls, printed);
    // The pages reach the last of them.
    let layout = worksheet_metrics(&preview.geometry);
    for control in &printed {
        let rect = control.frame.unwrap().rect(&layout, 1.);
        assert!(preview.plan.pages.iter().flat_map(|page| &page.regions).any(|region| rect.intersects(&layout, region)), "{}", control.name);
    }
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let beside = Area(at(60, 1), at(61, 1));
    assert!(ask(&operator, query::PrintSelectionOf { sheet, areas: vec![beside] }).controls.is_empty());
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let draft = PageSettings { draft_quality: Some(true), ..Default::default() };
    operator.commit(revised(1, stamp, ModelChange::PageSetup { sheet, settings: Box::new(draft) })).unwrap();
    assert!(ask(&operator, query::PrintPreviewOf { sheet }).controls.is_empty());
}

/// A sparkline leaves out what a filter or a collapsed group hides, as what is hidden by hand, unless it shows hidden
/// data ([MS-XLSX] `displayHidden`; docs/reviews/codex/sparkline-filter.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_sparkline_leaves_out_filtered_and_collapsed_cells() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let one = |row, column| Area(at(row, column), at(row, column));
    let commit = |id, change| {
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, change)).unwrap();
    };
    // The same counts down column A and across row 7.
    let counts = ["8", "97", "19", "23"];
    let mut entries = vec![enter(at(1, 1), "Count")];
    entries.extend((2..).zip(counts).flat_map(|(place, count)| [enter(at(place, 1), count), enter(at(7, place), count)]));
    operator.commit(batch(1, entries)).unwrap();
    let kind = calc_skin::SparklineKind::Line;
    commit(2, ModelChange::InsertSparklines { data: Area(at(2, 1), at(5, 1)), cells: one(1, 8), kind });
    commit(3, ModelChange::InsertSparklines { data: Area(at(7, 2), at(7, 5)), cells: one(7, 8), kind });
    let line = |row| {
        let shown = ask(&operator, query::Cells { interest: Interest::Area(one(row, 8)) }).cells;
        let line = shown[0].mark.as_ref().unwrap().sparkline.as_deref().unwrap();
        (line.values.iter().map(|value| value.unwrap()).collect::<Vec<_>>(), line.max)
    };
    let (all, visible) = ((vec![8., 97., 19., 23.], 97.), (vec![8., 19., 23.], 23.));
    assert_eq!((line(1), line(7)), (all.clone(), all.clone()));

    commit(4, ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(5, 1)) });
    let values = ["8", "19", "23"].map(String::from).to_vec();
    commit(5, ModelChange::SetColumnFilter { at: at(1, 1), values, blank: false, clear: false });
    assert_eq!(line(1), visible, "filtered");
    commit(6, ModelChange::EditSparklines { active: at(1, 8), selected: vec![one(1, 8)], change: SparklineEdit::HiddenData(true) });
    assert_eq!(line(1), all, "filtered, with hidden data");
    commit(7, ModelChange::EditSparklines { active: at(1, 8), selected: vec![one(1, 8)], change: SparklineEdit::HiddenData(false) });
    commit(8, ModelChange::SetColumnFilter { at: at(1, 1), values: Vec::new(), blank: false, clear: true });
    assert_eq!(line(1), all, "every row again");

    for (id, rows, row) in [(9, true, 1), (12, false, 7)] {
        commit(id, ModelChange::GroupBands { sheet, rows, first: 3, last: 3, group: true });
        assert_eq!(line(row), all, "a group that is open");
        commit(id + 1, ModelChange::OutlineDetail { sheet, rows, first: 3, last: 3, show: false });
        assert_eq!(line(row), visible, "collapsed, rows {rows}");
        commit(id + 2, ModelChange::OutlineDetail { sheet, rows, first: 3, last: 3, show: true });
        assert_eq!(line(row), all, "open again");
    }
}

/// Each sparkline comes with its cell, on the sheet and in print, with the ends of its axis and its group's colors, and
/// it follows a number that changes elsewhere.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_57__sparklines_come_with_their_cells_and_print() {
    use calc_skin::{EmptyPoints, SparklineKind as Kind};
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/sparklines.xlsx"));
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let column = Area(at(1, 6), at(9, 6));
    let read = |area| ask(&operator, query::Cells { interest: Interest::Area(area) }).cells;
    let of = |cells: &[calc_skin::WorkbookCell], row| cells.iter().find(|cell| cell.at == at(row, 6)).unwrap()
        .mark.as_ref().unwrap().sparkline.as_deref().cloned().unwrap();
    let cells = read(column);
    assert_eq!(cells.iter().filter(|cell| cell.mark.is_some()).count(), 7);
    let (line, bars, wins, custom, dated) =
        (of(&cells, 2), of(&cells, 4), of(&cells, 6), of(&cells, 7), of(&cells, 8));
    assert_eq!((line.kind, bars.kind, wins.kind), (Kind::Line, Kind::Column, Kind::WinLoss));
    assert_eq!((line.min, line.max, line.high), (2., 8., Some([0, 0xB0, 0x50])));
    assert_eq!(of(&cells, 3).values, [Some(1.), None, Some(4.), Some(2.), Some(5.)]);
    // Two rows share both ends. A group with ends of its own keeps them.
    assert_eq!((bars.min, bars.max, bars.axis), (-2., 15., Some([0; 3])));
    assert_eq!((of(&cells, 5).min, of(&cells, 5).max), (-2., 15.));
    assert_eq!((custom.min, custom.max, custom.empty, custom.weight), (0., 10., EmptyPoints::Span, 2.25));
    assert_eq!(dated.positions, [Some(0.), Some(0.125), Some(0.5), Some(0.625), Some(1.)]);
    // One cell of a group is as it is among all.
    assert_eq!(of(&read(Area(at(5, 6), at(5, 6))), 5), of(&cells, 5));

    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    assert_eq!(preview.plan.pages.len(), 1);
    assert_eq!(preview.plan.pages[0].body, Area(at(1, 1), at(9, 6)));
    assert_eq!(of(&preview.cells.cells, 4), bars);

    operator.commit(batch(1, vec![enter(at(5, 4), "30")])).unwrap();
    assert_eq!(of(&read(Area(at(4, 6), at(4, 6))), 4).max, 30.);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_print_confines_objects_to_the_selected_regions_and_repeated_titles() {
    for (bytes, column, row, omitted_in_draft, prints) in [
        (include_bytes!("../../calc-doc/tests/fixtures/drawing/sparklines.xlsx").as_slice(), 6, 2, false, true),
        (include_bytes!("../../calc-doc/tests/fixtures/drawing/form-controls.xlsx").as_slice(), 7, 2, false, true),
        (include_bytes!("../../calc-doc/tests/fixtures/drawing/shapes-paint4.xlsx").as_slice(), 2, 4, true, true),
    ] {
        let (host, sheet) = object_fixture(bytes);
        let operator = port(&host);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let request = |areas| query::PrintSelectionOf { sheet, areas };
        let plain = Area(at(1, 1), at(2, 1));
        let overlap = Area(at(row, column), at(row, column));
        let selection = ask(&operator, request(vec![plain]));
        assert_eq!(selection.plan.pages[0].body, plain);
        let layout = worksheet_metrics(&selection.geometry);
        assert_eq!(layout.width(1), selection.plan.pages[0].regions[0].width);
        assert!(selection.pictures.is_empty() && selection.charts.is_empty());
        // Shapes, sparklines and controls print.
        let shapes = omitted_in_draft;
        let refused = |query| match operator.ask(query, BUDGET) {
            Err(Refusal::NotModelled { owner, what }) => {
                assert_eq!(owner, "dc-971p.57");
                assert!(!prints || !what.starts_with("Printing worksheet"), "{what}");
            }
            answer => assert!(prints && answer.is_ok()),
        };
        if shapes {
            assert!(ask(&operator, request(vec![overlap])).pictures.iter().any(|shape| shape.appearance.is_some()));
        }
        refused(request(vec![plain, overlap]).request());
        refused(query::PrintPreviewOf { sheet }.request());

        let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let settings = PageSettings {
            print_area: Some("A35:A36".into()),
            print_titles: Some(format!("${row}:${row}")),
            ..Default::default()
        };
        operator.commit(revised(1, stamp(), ModelChange::PageSetup { sheet, settings: Box::new(settings) })).unwrap();
        let before = stamp();
        let saved = ask(&operator, query::PrintPreviewOf { sheet });
        assert_eq!(saved.plan.pages[0].body, Area(at(35, 1), at(36, 1)));
        assert_eq!(saved.plan.pages[0].regions[0].area, Area(at(row, 1), at(row, 1)));
        refused(query::PrintIgnoringAreaOf { sheet }.request());
        // The object is outside this body but inside its repeated title row.
        let below = Area(at(35, column), at(36, column));
        let plan = ask(&operator, query::PrintPlanOf { source: SourceRef::Cells { sheet, areas: vec![below] } });
        assert_eq!(plan.pages[0].regions[0].area, overlap);
        refused(request(vec![below]).request());
        assert_eq!(stamp(), before);

        if !omitted_in_draft {
            // The same scope applies to Draft.
            let draft = PageSettings { draft_quality: Some(true), ..Default::default() };
            operator.commit(revised(2, stamp(), ModelChange::PageSetup { sheet, settings: Box::new(draft) })).unwrap();
            let preview = ask(&operator, query::PrintPreviewOf { sheet });
            assert!(preview.settings.flag("pageSetup", "draft", false));
            assert_eq!(preview.plan, saved.plan);
            let selected = Area(at(35, 1), at(35, 1));
            assert_eq!(ask(&operator, request(vec![selected])).plan.pages[0].body, selected);
            refused(request(vec![below]).request());
            // Clear titles before testing the body and the full worksheet.
            let no_titles = PageSettings { print_titles: Some(String::new()), ..Default::default() };
            operator.commit(revised(3, stamp(), ModelChange::PageSetup { sheet, settings: Box::new(no_titles) })).unwrap();
            assert_eq!(ask(&operator, request(vec![plain])).plan.pages[0].body, plain);
            refused(request(vec![plain, overlap]).request());
            refused(query::PrintIgnoringAreaOf { sheet }.request());
            operator.run(Operation::Undo).unwrap();
            operator.run(Operation::Undo).unwrap();
            assert!(!ask(&operator, query::PrintPreviewOf { sheet }).settings.flag("pageSetup", "draft", false));
        }
        operator.run(Operation::Undo).unwrap();
        refused(query::PrintPreviewOf { sheet }.request());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_print_selection_includes_cropped_pictures_and_refuses_unrenderable_media_in_scope() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/pictures-paint.xlsx"));
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let request = |area| query::PrintSelectionOf { sheet, areas: vec![area] };
    let before = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let selected = Area(at(16, 6), at(31, 9));
    let preview = ask(&operator, request(selected));
    assert_eq!(preview.plan.pages.len(), 1);
    assert_eq!(preview.plan.pages[0].body, selected);
    let objects = read_objects(&operator, sheet);
    let picture = |name| objects.drawings.iter().find(|drawing| drawing.name == name).unwrap().clone();
    // Rotating the picture at J24 brings its left corner across the I/J boundary.
    assert_eq!(preview.pictures, [picture("Pic PNG"), picture("Pic PNG crop"), picture("Pic PNG rot 30 outlined")]);
    let clipped = ask(&operator, request(Area(at(16, 6), at(31, 8))));
    assert_eq!(clipped.pictures, [picture("Pic PNG"), picture("Pic PNG crop")]);
    let rotated = ask(&operator, request(Area(at(34, 15), at(43, 16))));
    assert_eq!(rotated.pictures, [picture("Pic PNG rot 90 crop")]);
    let plain = ask(&operator, request(Area(at(1, 1), at(15, 9))));
    assert!(plain.pictures.is_empty());
    let plan = ask(&operator, query::PrintPlanOf { source: SourceRef::Sheet(sheet) });
    assert!(plan.pages.iter().any(|page| page.body.1.2 >= 43));
    assert!(plan.pages.iter().any(|page| page.body.1.3 >= 21));
    // The full drawing includes bare metafiles Classic cannot render.
    for query in [query::PrintPreviewOf { sheet }.request(), request(Area(at(26, 18), at(31, 21))).request()] {
        assert!(matches!(operator.ask(query, BUDGET),
            Err(Refusal::NotModelled { owner, .. }) if owner == "dc-971p.57"));
    }
    assert_eq!(operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model, before.model);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_print_at_end_lists_each_legacy_note_once_after_the_worksheet() {
    let (host, sheet) = workbook();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    add_review_note(&host, at(3, 2), "COMMENT Q8 B3", false);
    add_review_note(&host, at(1, 1), "First line\nSecond line", false);
    let operator = port(&host);
    operator.commit(batch(1, vec![enter(at(1, 1), "Title"), enter(at(5, 2), "=6*7")])).unwrap();
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let request = query::PrintPreviewOf { sheet };
    let normal = ask(&operator, request.clone());
    let settings = PageSettings {
        comments: Some(PrintComments::AtEndOfSheet),
        first_page_number: Some(FirstPageNumber::Number(4)),
        print_titles: Some("$1:$1".into()),
        row_breaks: Some(vec![4]),
        ..Default::default()
    };
    operator.commit(revised(2, stamp(), ModelChange::PageSetup { sheet, settings: Box::new(settings) })).unwrap();
    let before = stamp();
    let preview = ask(&operator, request.clone());
    assert_eq!(preview.plan.pages.len(), 2);
    assert_eq!(preview.plan.page_count(), 3);
    assert_eq!(preview.plan, ask(&operator, query::PrintPlanOf { source: SourceRef::Sheet(sheet) }));
    assert_eq!(preview.plan.page_number(2), 6);
    assert_eq!(preview.plan.note_pages, [vec![at(1, 1), at(3, 2)]]);
    assert_eq!(preview.notes, ["First line\nSecond line", "COMMENT Q8 B3"]);
    assert_eq!(preview.plan.breaks.rows, [(4, true)]);
    assert!(matches!(operator.ask(request.request(), Budget { nodes: 1, ..BUDGET }),
        Err(Refusal::OverBudget { .. })));
    let selected = ask(&operator, query::PrintSelectionOf { sheet, areas: vec![Area(at(3, 2), at(5, 2))] });
    assert_eq!(selected.notes, ["COMMENT Q8 B3"]);
    assert_eq!(selected.plan.note_pages, [vec![at(3, 2)]]);
    assert!(preview.cells.cells.iter().any(|cell| cell.at == at(5, 2) && cell.text == "42"));
    assert_eq!(stamp().model, before.model);
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        assert_eq!(calc_host::print_plan::page_count(session.host(), sheet.id()), Ok(3));
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (reopened, id) = object_fixture(&bytes);
    let restored = ask(&port(&reopened), query::PrintPreviewOf { sheet: id });
    assert_eq!(restored.notes, preview.notes);
    assert_eq!(restored.plan, preview.plan);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, request).plan, normal.plan);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_print_notes_follow_each_other_wrap_and_go_on_over_pages() {
    let (host, sheet) = workbook();
    let at = |r| Key(sheet.0, sheet.1, r, 1);
    let numbered = |count| (1..=count).map(|n| format!("Line {n}")).collect::<Vec<_>>().join("\n");
    let long = numbered(30);
    add_review_note(&host, at(1), &long, false);
    add_review_note(&host, at(2), &long, false);
    add_review_note(&host, at(3), &"W".repeat(100), false);
    add_review_note(&host, at(4), "Thread", true);
    let operator = port(&host);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let setup = |id, comments| operator.commit(revised(id, stamp(), ModelChange::PageSetup {
        sheet, settings: Box::new(PageSettings { comments: Some(comments), ..Default::default() }),
    })).unwrap();
    let selected = |start, end| query::PrintSelectionOf { sheet, areas: vec![Area(at(start), at(end))] };
    setup(1, PrintComments::AtEndOfSheet);
    let preview = ask(&operator, selected(1, 2));
    assert_eq!(preview.plan.pages.len(), 1);
    // The second note begins under the first and goes on over the next page, as in Excel (dc-971p.57).
    assert_eq!(preview.plan.note_pages, [vec![at(1), at(2)], vec![at(2)]]);
    assert_eq!(preview.notes[0], long);
    assert_eq!(preview.notes[1..].join("\n"), long);
    assert_eq!(preview.note_marks.iter().map(|marks| marks.continued).collect::<Vec<_>>(), [false, false, true]);
    let before = stamp();
    // A long line wraps, and nothing of it is lost.
    let wrapped = ask(&operator, selected(3, 3));
    assert_eq!(wrapped.plan.note_pages, [vec![at(3)]]);
    assert!(wrapped.notes[0].lines().count() > 1);
    assert_eq!(wrapped.notes[0].replace('\n', ""), "W".repeat(100));
    // A range without notes prints without a notes page.
    let bare = ask(&operator, selected(5, 6));
    assert!(bare.plan.note_pages.is_empty() && bare.notes.is_empty());
    assert_eq!(stamp().model, before.model);
    // A note longer than a page goes on over the next one, and the next note follows it.
    let lines = numbered(100);
    add_review_note(&host, at(7), &lines, false);
    add_review_note(&host, at(8), "Short", false);
    let split = ask(&operator, selected(7, 8));
    let entries = split.plan.note_pages.concat();
    assert!(split.plan.note_pages.len() > 2);
    assert_eq!(entries.last(), Some(&at(8)));
    assert!(entries[..entries.len() - 1].iter().all(|entry| *entry == at(7)));
    assert_eq!(split.notes[..split.notes.len() - 1].join("\n"), lines);
    // Only its first page repeats the address and the label, so the later ones hold a line more.
    let marks = &split.note_marks;
    assert_eq!(marks.iter().map(|marks| marks.continued).collect::<Vec<_>>(), [false, true, true, false]);
    assert_eq!(marks.iter().map(|marks| marks.labels.len()).collect::<Vec<_>>(), [1, 0, 0, 1]);
    let counts = split.notes.iter().map(|text| text.lines().count()).collect::<Vec<_>>();
    assert_eq!(counts[1], counts[0] + 1);
    // Closed notes print nothing on the sheet.
    setup(2, PrintComments::AsDisplayed);
    let closed = ask(&operator, selected(1, 2));
    assert!(closed.plan.note_pages.is_empty() && closed.notes.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_57__threads_print_with_the_notes_at_the_end_of_the_sheet() {
    use calc_host::{ReviewAction, SkinIntent, WorkbookCommand};
    let (host, sheet) = workbook();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    add_review_note(&host, at(4, 4), "A note", false);
    add_review_note(&host, at(2, 2), "Is this right?\nPlease look.", true);
    add_review_note(&host, at(3, 3), "Another", true);
    host.with_session(SelectionCause::Open, |session| {
        let parent = session.host().model().definitions().review_notes(sheet.id()).iter()
            .position(|note| Key::of(note.at) == at(2, 2)).map(|index| index as u32);
        let receipt = session.dispatch(SkinIntent::Command(WorkbookCommand::ReviewAction {
            at: at(2, 2).cell().unwrap(),
            revision: session.host().revision().get(),
            action: ReviewAction::Create {
                parent, threaded: true, author: "Second author".into(),
                text: "Yes.".into(), timestamp: "2026-12-23T08:42:00Z".into(),
            },
        }));
        assert!(receipt.accepted(), "{receipt:?}");
    });
    let operator = port(&host);
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp, ModelChange::PageSetup { sheet, settings: Box::new(PageSettings {
        comments: Some(PrintComments::AtEndOfSheet), print_area: Some("A1:D5".into()), ..Default::default()
    }) })).unwrap();
    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    // Threads and notes stand together, by row and then by column.
    assert_eq!(preview.plan.note_pages, [vec![at(2, 2), at(3, 3), at(4, 4)]]);
    assert_eq!(preview.notes, [
        "Scratch author\nIs this right?\nPlease look.\n2026-11-29T00:00:00Z\nSecond author\nYes.\n2026-12-23T08:42:00Z",
        "Scratch author\nAnother\n2026-11-29T00:00:00Z",
        "A note",
    ]);
    let label = |line, label: &str| (line, label.to_owned());
    let marks = |labels, times| calc_skin::PrintNoteMarks { continued: false, labels, times };
    assert_eq!(preview.note_marks, [
        marks(vec![label(0, "Comment:"), label(4, "Reply:")], vec![3, 6]),
        marks(vec![label(0, "Comment:")], vec![2]),
        marks(vec![label(0, "Note:")], vec![]),
    ]);
}

/// On a date axis each count keeps its own date when another count is hidden, wherever the dates stand
/// (docs/reviews/codex/sparkline-dates.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_hidden_count_leaves_the_other_dates_of_a_sparkline() {
    // The dates beside the counts, below them, and across a row.
    for dates in ["B2:B5", "B8:B11", "D12:G12"] {
        let (host, sheet) = workbook();
        let operator = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let one = |row, column| Area(at(row, column), at(row, column));
        let commit = |id, change| {
            let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            operator.commit(revised(id, stamp, change)).unwrap();
        };
        let mut entries = Vec::new();
        for (place, (count, date)) in (0..).zip([("8", "45658"), ("97", "45660"), ("19", "45664"), ("23", "45666")]) {
            entries.push(enter(at(2 + place, 1), count));
            let cell = match dates {
                "B2:B5" => at(2 + place, 2),
                "B8:B11" => at(8 + place, 2),
                _ => at(12, 4 + place),
            };
            entries.push(enter(cell, date));
        }
        operator.commit(batch(1, entries)).unwrap();
        let kind = calc_skin::SparklineKind::Line;
        commit(2, ModelChange::InsertSparklines { data: Area(at(2, 1), at(5, 1)), cells: one(1, 9), kind });
        commit(3, ModelChange::EditSparklines { active: at(1, 9), selected: vec![one(1, 9)], change: SparklineEdit::Dates(dates.into()) });
        let line = || {
            let shown = ask(&operator, query::Cells { interest: Interest::Area(one(1, 9)) }).cells;
            let line = shown[0].mark.as_ref().unwrap().sparkline.as_deref().unwrap();
            line.values.iter().zip(&line.positions).map(|(value, place)| (value.unwrap(), place.unwrap())).collect::<Vec<_>>()
        };
        let hide = |id, row, hidden| commit(id, ModelChange::SetRowsHidden { sheet, bands: vec![(row, row)], hidden });
        let all = [(8., 0.), (97., 0.25), (19., 0.75), (23., 1.)];
        assert_eq!(line(), all, "{dates}");
        hide(4, 3, true);
        assert_eq!(line(), [(8., 0.), (19., 0.75), (23., 1.)], "{dates}");
        hide(5, 3, false);
        // Without the first count the axis begins at the second date.
        hide(6, 2, true);
        assert_eq!(line(), [(97., 0.), (19., 4. / 6.), (23., 1.)], "{dates}");
        hide(7, 2, false);
        assert_eq!(line(), all, "{dates}");
    }
}

/// Excel, 23 December 2026: draft quality prints the values alone, and hidden objects leave the sparklines.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_57__draft_quality_and_hidden_objects_print_what_excel_prints() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/sparklines.xlsx"));
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(format_cells(1, stamp(), vec![Area(at(1, 1), at(2, 2))], CellFormatting {
        fill_color: Some(FormatColor::Rgb([255, 255, 0])), ..Default::default()
    })).unwrap();
    let preview = || ask(&operator, query::PrintPreviewOf { sheet });
    let lines = |print: &calc_skin::WorksheetPrint| print.cells.cells.iter()
        .filter(|cell| cell.mark.as_ref().is_some_and(|mark| mark.sparkline.is_some())).count();
    let filled = |print: &calc_skin::WorksheetPrint| print.cells.cells.iter()
        .filter(|cell| cell.display_fill().is_some()).count();
    let normal = preview();
    assert_eq!((lines(&normal), filled(&normal)), (7, 4));
    for (mode, kept) in [(calc_host::DisplayObjects::Hidden, 7), (calc_host::DisplayObjects::Placeholders, 7)] {
        host.with_session(SelectionCause::Open, |session| session.set_display_objects(mode));
        assert_eq!(lines(&preview()), kept);
    }
    operator.commit(revised(2, stamp(), ModelChange::PageSetup {
        sheet, settings: Box::new(PageSettings { draft_quality: Some(true), ..Default::default() }),
    })).unwrap();
    let draft = preview();
    assert_eq!((lines(&draft), filled(&draft)), (0, 0));
    assert!(draft.cells.cells.iter().all(|cell| cell.borders.is_empty()));
    assert_eq!(draft.plan, normal.plan);
    let texts = |print: &calc_skin::WorksheetPrint| print.cells.cells.iter()
        .filter(|cell| !cell.text.is_empty()).map(|cell| (cell.at, cell.text.clone())).collect::<Vec<_>>();
    assert_eq!(texts(&draft), texts(&normal));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_print_draft_omits_graphics_but_keeps_cells_budgets_and_page_setup() {
    let (host, sheet) = object_fixture(include_bytes!("../../calc-doc/tests/fixtures/drawing/pictures-paint.xlsx"));
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let selected = Area(at(16, 6), at(31, 9));
    let request = query::PrintSelectionOf { sheet, areas: vec![selected] };
    operator.commit(batch(1, vec![enter(selected.0, "=6*7")])).unwrap();
    let normal = ask(&operator, request.clone());
    assert_eq!(normal.pictures.len(), 3);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let setup = |id, settings| operator.commit(revised(id, stamp(), ModelChange::PageSetup {
        sheet, settings: Box::new(settings),
    })).unwrap();
    setup(2, PageSettings { draft_quality: Some(true), ..Default::default() });
    let before = stamp();
    let draft = ask(&operator, request.clone());
    assert!(draft.settings.flag("pageSetup", "draft", false));
    assert_eq!(draft.plan, normal.plan);
    assert!(draft.pictures.is_empty() && draft.charts.is_empty());
    assert!(draft.cells.cells.iter().any(|cell| cell.at == selected.0 && cell.text == "42"));
    assert!(matches!(operator.ask(request.request(), Budget { cells: 1, ..BUDGET }),
        Err(Refusal::OverBudget { .. })));
    assert_eq!(stamp().model, before.model);
    // A bare metafile needs no renderer on a draft page.
    let emf = query::PrintSelectionOf { sheet, areas: vec![Area(at(26, 18), at(31, 21))] };
    assert!(ask(&operator, emf.clone()).pictures.is_empty());
    setup(3, PageSettings { comments: Some(PrintComments::AtEndOfSheet), ..Default::default() });
    // There are no notes here, so there is no notes page.
    assert!(ask(&operator, request.clone()).plan.note_pages.is_empty());
    operator.run(Operation::Undo).unwrap();
    assert!(ask(&operator, request.clone()).pictures.is_empty());
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, request).pictures, normal.pictures);
    assert!(matches!(operator.ask(emf.request(), BUDGET),
        Err(Refusal::NotModelled { owner, .. }) if owner == "dc-971p.57"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_print_chart_uses_the_grid_image_and_extends_the_default_page_plan() {
    use calc_host::{Points, SkinIntent, WorkbookCommand as W};
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let data = Area(at(1, 1), at(3, 2));
    operator.commit(batch(1, vec![
        enter(at(1, 1), "Batch"), enter(at(1, 2), "Units"),
        enter(at(2, 1), "North"), enter(at(2, 2), "=2+2"),
        enter(at(3, 1), "South"), enter(at(3, 2), "9"),
    ])).unwrap();
    host.with_session(SelectionCause::Open, |session| {
        let created = session.dispatch(SkinIntent::Command(W::ChartCreate {
            revision: session.host().revision().get(),
            area: data.area().unwrap(),
            kind: "column".into(), rows: false, headers: true, categories: true,
        }));
        assert!(created.accepted(), "{created:?}");
        let chart = &session.host().model().definitions().charts(sheet.id())[0];
        let placed = session.dispatch(SkinIntent::Command(W::ChartFrame {
            sheet: sheet.id(), revision: session.host().revision().get(),
            part: chart.part.clone(), name: None,
            place: Some([360., 15., 240., 150.].map(Points::new)),
        }));
        assert!(placed.accepted(), "{placed:?}");
    });
    while host.advance() {}
    let before = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let objects = read_objects(&operator, sheet);
    assert_eq!(objects.charts.len(), 1);
    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    let chart = &objects.charts[0];
    assert!(!chart.image.uses_saved_values);
    assert_eq!(preview.charts, [(chart.frame, chart.image.clone())]);
    let selected = ask(&operator, query::PrintSelectionOf { sheet, areas: vec![data] });
    assert_eq!(selected.plan.pages.len(), 1);
    assert_eq!(selected.plan.pages[0].body, data);
    assert!(selected.charts.is_empty());
    assert!(matches!(operator.ask(query::PrintPreviewOf { sheet }.request(), Budget { nodes: 0, ..BUDGET }),
        Err(Refusal::OverBudget { .. })));
    let plan = ask(&operator, query::PrintPlanOf { source: SourceRef::Sheet(sheet) });
    assert_eq!(preview.plan, plan);
    assert_eq!(plan.pages.len(), 2);
    assert!(plan.pages.last().unwrap().body.1.3 > 2);
    assert_eq!(operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model, before.model);
    host.with_session(SelectionCause::Open, |session| {
        session.set_display_objects(calc_host::DisplayObjects::Hidden);
    });
    // Hidden objects stay off the paper; placeholders print as the objects they stand for.
    assert!(ask(&operator, query::PrintPreviewOf { sheet }).charts.is_empty());
    host.with_session(SelectionCause::Open, |session| {
        session.set_display_objects(calc_host::DisplayObjects::Placeholders);
    });
    assert_eq!(ask(&operator, query::PrintPreviewOf { sheet }).charts, preview.charts);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn print_selection_uses_the_sheet_setup_without_replacing_the_saved_print_area() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let request = query::PageSetupOf { sheet };
    let stamp = || operator.ask(request.request(), BUDGET).unwrap().stamp;
    let mut data = batch(1, vec![
        enter(at(1, 1), "Outside"),
        enter(at(1, 2), "Region"),
        enter(at(3, 2), "West"),
        enter(at(6, 3), "=6*7"),
        enter(at(9, 5), "East"),
    ]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let settings = PageSettings {
        print_area: Some("A1:A2".into()),
        print_titles: Some("$1:$1".into()),
        row_breaks: Some(vec![5]),
        ..Default::default()
    };
    operator.commit(revised(2, stamp(), ModelChange::PageSetup { sheet, settings: Box::new(settings) })).unwrap();
    let saved = ask(&operator, request.clone());
    let before = stamp();
    let areas = vec![Area(at(3, 2), at(6, 3)), Area(at(9, 5), at(10, 6))];
    let source = SourceRef::Cells { sheet, areas: areas.clone() };
    let plan = ask(&operator, query::PrintPlanOf { source });
    assert_eq!(plan.pages.iter().map(|p| p.body).collect::<Vec<_>>(), [
        Area(at(3, 2), at(4, 3)), Area(at(5, 2), at(6, 3)), areas[1],
    ]);
    assert_eq!(plan.pages[1].regions[0].area, Area(at(1, 2), at(1, 3)));
    let selection = query::PrintSelectionOf { sheet, areas };
    let preview = ask(&operator, selection.clone());
    assert_eq!(preview.plan, plan);
    let text = |at| preview.cells.cells.iter().find(|c| c.at == at).map(|c| c.text.as_str());
    assert_eq!(text(at(1, 1)), None);
    assert_eq!(text(at(1, 2)), Some("Region"));
    assert_eq!(text(at(3, 2)), Some("West"));
    assert_eq!(text(at(6, 3)), Some("42"));
    assert_eq!(text(at(9, 5)), Some("East"));
    let tiny = Budget { cells: 3, ..BUDGET };
    assert!(matches!(operator.ask(selection.request(), tiny), Err(Refusal::OverBudget { .. })));
    for areas in [vec![], vec![Area(Key(99, 0, 1, 1), Key(99, 0, 1, 2))]] {
        assert!(operator.ask(query::PrintSelectionOf { sheet, areas }.request(), BUDGET).is_err());
    }
    assert_eq!(stamp(), before);
    assert_eq!(ask(&operator, request.clone()), saved);
    let whole = ask(&operator, query::PrintPreviewOf { sheet });
    assert_eq!(whole.plan.pages.len(), 1);
    assert_eq!(whole.plan.pages[0].body, Area(at(1, 1), at(2, 1)));

    // Ignore Print Area substitutes the normal sheet extent, including cells
    // outside both the selection and the stored area. Breaks and titles stay.
    let ignore = query::PrintIgnoringAreaOf { sheet };
    let full = ask(&operator, ignore.clone());
    for doc in [&preview, &whole, &full] {
        assert_eq!(Some(&doc.print_area), saved.print_area.as_ref());
    }
    assert_eq!(full.plan.pages.iter().map(|p| p.body).collect::<Vec<_>>(), [
        Area(at(1, 1), at(4, 5)), Area(at(5, 1), at(9, 5)),
    ]);
    assert_eq!(full.plan.pages[1].regions[0].area, Area(at(1, 1), at(1, 5)));
    for (key, value) in [(at(1, 1), "Outside"), (at(6, 3), "42"), (at(9, 5), "East")] {
        assert!(full.cells.cells.iter().any(|c| c.at == key && c.text == value));
    }
    assert!(matches!(operator.ask(ignore.request(), tiny), Err(Refusal::OverBudget { .. })));
    assert_eq!(stamp(), before);
    assert_eq!(ask(&operator, request), saved);
    assert_eq!(ask(&operator, query::PrintPreviewOf { sheet }), whole);
}

/// UI27 g03-regions -> g03-clear. Reopen before clearing so this exercises
/// the spans read from the file as well as those written by Page Setup.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn clear_print_area_restores_the_sheet_width_of_area_bounded_breaks() {
    let (book, sheet) = workbook();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let initial = port(&book);
    initial.commit(batch(1, vec![enter(at(1, 1), "West"), enter(at(1, 4), "East")])).unwrap();
    let apply = |operator: &dyn WorkbookPort, id, settings| {
        let stamp = operator.ask(query::PageSetupOf { sheet }.request(), BUDGET).unwrap().stamp;
        let change = ModelChange::PageSetup { sheet, settings: Box::new(settings) };
        operator.commit(revised(id, stamp, change)).unwrap();
    };
    let reopen = |host: &SkinHost| {
        let mut bytes = Vec::new();
        host.with_session(SelectionCause::History, |session| {
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        });
        object_fixture(&bytes).0
    };
    let check = |host: &SkinHost, cleared: bool| {
        let operator = port(host);
        let settings = ask(&operator, query::PageSetupOf { sheet });
        let area = if cleared { "" } else { "$A$1:$B$8,$D$1:$E$12" };
        assert_eq!(settings.print_area.as_deref(), Some(area));
        host.with_session(SelectionCause::History, |session| {
            let setup = session.host().model().definitions().page_setup(sheet.id());
            let spans = setup.row_breaks.iter().map(|b| (b.id, b.min, b.max, b.manual)).collect::<Vec<_>>();
            assert_eq!(spans, [(3, 0, if cleared { 16_383 } else { 1 }, true), (9, 0, 16_383, true)]);
            assert!(setup.column_breaks.is_empty());
        });
        let preview = ask(&operator, query::PrintPreviewOf { sheet });
        let bodies = preview.plan.pages.iter().map(|p| p.body).collect::<Vec<_>>();
        if cleared {
            assert_eq!(bodies, [Area(at(1, 1), at(1, 4))]);
        } else {
            assert_eq!(bodies, [
                Area(at(1, 1), at(3, 2)), Area(at(4, 1), at(8, 2)),
                Area(at(1, 4), at(9, 5)), Area(at(10, 4), at(12, 5)),
            ]);
        }
        for (key, text) in [(at(1, 1), "West"), (at(1, 4), "East")] {
            assert!(preview.cells.cells.iter().any(|c| c.at == key && c.text == text));
        }
    };
    apply(&initial, 2, PageSettings {
        print_area: Some("A1:B8,D1:E12".into()),
        row_breaks: Some(vec![4, 10]),
        ..Default::default()
    });
    let imported = reopen(&book);
    check(&imported, false);
    let operator = port(&imported);
    apply(&operator, 3, PageSettings { print_area: Some(String::new()), ..Default::default() });
    check(&imported, true);
    operator.run(Operation::Undo).unwrap();
    check(&imported, false);
    operator.run(Operation::Redo).unwrap();
    check(&imported, true);
    check(&reopen(&imported), true);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn add_print_area_bridges_rectangles_and_refuses_incomplete_or_stale_edits() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let request = query::PageSetupOf { sheet };
    let stamp = || operator.ask(request.request(), BUDGET).unwrap().stamp;
    let add = |areas| ModelChange::AddPrintArea { sheet, areas };
    let middle = Area(at(2, 3), at(4, 3));
    let before = stamp();
    assert!(operator.commit(revised(1, before, add(vec![middle]))).is_err());
    let settings = PageSettings {
        print_area: Some("B2:B4,D2:D4,G2:G4,H2:H4".into()),
        print_titles: Some("$1:$1".into()),
        ..Default::default()
    };
    operator.commit(revised(2, before, ModelChange::PageSetup { sheet, settings: Box::new(settings) })).unwrap();
    let saved = ask(&operator, request.clone());
    let current = stamp();
    assert!(operator.commit(revised(3, before, add(vec![middle]))).is_err());
    for (n, areas) in [
        vec![],
        vec![Area(Key(99, 0, 1, 1), Key(99, 0, 1, 2))],
        vec![middle, Area(at(4, 4), at(5, 5))],
    ].into_iter().enumerate() {
        assert!(operator.commit(revised(4 + n as u64, current, add(areas))).is_err());
        assert_eq!(stamp(), current);
        assert_eq!(ask(&operator, request.clone()), saved);
    }
    let changes = add(vec![middle, Area(at(2, 7), at(4, 7))]);
    operator.commit(revised(7, current, changes)).unwrap();
    let result = ask(&operator, request.clone());
    assert_eq!(result.print_area.as_deref(), Some("$B$2:$D$4,$G$2:$G$4,$H$2:$H$4"));
    assert_eq!(result.print_titles, saved.print_titles);
    let preview = ask(&operator, query::PrintPreviewOf { sheet });
    assert_eq!(Some(&preview.print_area), result.print_area.as_ref());
    assert_eq!(preview.plan.pages.len(), 3);
    assert_eq!(preview.plan.pages[0].body, Area(at(2, 2), at(4, 4)));
    operator.run(Operation::Undo).unwrap();
    assert_eq!(ask(&operator, request), saved);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn grouped_formats_require_the_whole_confirmed_selection_and_matching_rectangles() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp(), ModelChange::InsertWorksheetBefore { before: sheet })).unwrap();
    let new = ask(&operator, query::Summary).sheets[0].sheet;
    let cell = |sheet: Sheet, column| {
        let at = Key(sheet.0, sheet.1, 2, column);
        Area(at, at)
    };
    let a = cell(sheet, 1);
    let b = cell(new, 1);
    let mut selection = Selection {
        seq: 0,
        target: target(a.0),
        active: Some(a.0),
        grouped: Vec::new(),
        item: None,
    };
    operator.select(selection.clone(), 1).unwrap();
    selection.grouped = vec![new, sheet];
    operator.select(selection, 2).unwrap();
    let seq = operator.next_frame().unwrap().unwrap().events.into_iter().find_map(|event| match event {
        Event::Selection { selection, cause: SelectionCause::ClientEcho { client_seq: 2 } } => Some(selection.seq),
        _ => None,
    }).unwrap();
    let prepare = |areas, selection_seq| {
        let mut batch = format_cells(2, stamp(), areas, CellFormatting { bold: Some(true), ..Default::default() });
        batch.selection_seq = selection_seq;
        operator.preview(&batch, PreviewDepth::WritesOnly).unwrap().refusal
    };
    assert_eq!(prepare(vec![b, a], Some(seq)), None);
    assert_eq!(prepare(vec![a], Some(seq)), Some(Refusal::StaleSelection));
    assert_eq!(prepare(vec![a, b], Some(seq)), Some(Refusal::StaleSelection));
    assert_eq!(prepare(vec![cell(new, 3), cell(sheet, 3)], Some(seq)), Some(Refusal::StaleSelection));
    assert!(matches!(prepare(vec![b, cell(sheet, 2)], None), Some(Refusal::Invalid { .. })));
    assert!(matches!(prepare(vec![b, a, b], None), Some(Refusal::Invalid { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_tab_menu_inserts_after_moves_hides_unhides_and_deletes_worksheets() {
    let (host, first) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let tabs = || ask(&operator, query::Summary).sheets.iter()
        .map(|entry| format!("{}{}", entry.name, if entry.visible { "" } else { "~" }))
        .collect::<Vec<_>>().join("|");
    let sheet = |name: &str| ask(&operator, query::Summary).sheets.iter()
        .find(|entry| entry.name == name).unwrap().sheet;
    operator.commit(revised(1, stamp(), ModelChange::InsertWorksheetAfter { after: first })).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::InsertWorksheetAfter { after: first })).unwrap();
    assert_eq!(tabs(), "Sheet1|Sheet3|Sheet2");
    operator.commit(revised(3, stamp(), ModelChange::MoveSheet { sheet: first, position: 3 })).unwrap();
    assert_eq!(tabs(), "Sheet3|Sheet2|Sheet1");
    operator.commit(revised(4, stamp(), ModelChange::SetSheetHidden { sheet: sheet("Sheet2"), hidden: true })).unwrap();
    assert_eq!(tabs(), "Sheet3|Sheet2~|Sheet1");
    operator.commit(revised(5, stamp(), ModelChange::SetSheetHidden { sheet: sheet("Sheet2"), hidden: false })).unwrap();
    // Unhiding a sheet goes to it. Hiding the active sheet selects the visible sheet next to it, as Excel does.
    let selected = || host.with_session(SelectionCause::History, |session| session.selection().active.map(|at| Sheet::of(at.sheet())));
    assert_eq!(selected(), Some(sheet("Sheet2")));
    let at = Key(first.0, first.1, 1, 1);
    operator.select(Selection { seq: 0, target: target(at), active: Some(at), grouped: Vec::new(), item: None }, 1).unwrap();
    assert_eq!(selected(), Some(first));
    operator.commit(revised(6, stamp(), ModelChange::SetSheetHidden { sheet: first, hidden: true })).unwrap();
    assert_eq!((tabs().as_str(), selected()), ("Sheet3|Sheet2|Sheet1~", Some(sheet("Sheet2"))));
    operator.commit(revised(7, stamp(), ModelChange::SetSheetHidden { sheet: first, hidden: false })).unwrap();
    operator.commit(revised(8, stamp(), ModelChange::DeleteSheet { sheet: sheet("Sheet3"), confirmed: false })).unwrap();
    assert_eq!(tabs(), "Sheet2|Sheet1");
    operator.commit(revised(9, stamp(), ModelChange::SetSheetHidden { sheet: sheet("Sheet2"), hidden: true })).unwrap();
    // Excel keeps one visible worksheet.
    assert!(operator.commit(revised(10, stamp(), ModelChange::DeleteSheet { sheet: first, confirmed: true })).is_err());
    assert!(operator.commit(revised(11, stamp(), ModelChange::SetSheetHidden { sheet: first, hidden: true })).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_status_bar_figures_count_cells_and_sum_numbers() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    for (row, text) in [(1, "1"), (2, "2"), (3, "text"), (4, "=A1+A2*2.5")] {
        let id = u64::from(row);
        operator.commit(revised(id, stamp(), ModelChange::Enter { at: at(row, 1), text: text.into(), over: false })).unwrap();
    }
    let stats = ask(&operator, query::SelectionStatsOf { areas: vec![Area(at(1, 1), at(6, 1))] });
    assert_eq!((stats.count, stats.numbers, stats.errors), (4, 3, false));
    assert_eq!((stats.text.sum.as_str(), stats.text.average.as_str()), ("9", "3"));
    assert_eq!((stats.text.min.as_str(), stats.text.max.as_str()), ("1", "6"));
    let whole = ask(&operator, query::SelectionStatsOf { areas: vec![Area(at(1, 1), at(1_048_576, 2))] });
    assert_eq!((whole.count, whole.numbers, whole.text.sum.as_str()), (4, 3, "9"));
}/// Excel 16.0.20625 (dc-t8a64): neighbours join whatever their order in the formula, separate cells keep it.
#[test]
fn dc_t8a64__direct_precedents_follow_the_formula() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let one = |row, column| Area(key(row, column), key(row, column));
    operator.commit(batch(1, vec![
        enter(key(1, 1), "1"), enter(key(2, 1), "2"), enter(key(3, 1), "=A2+A1"), enter(key(4, 1), "=A3*2"),
        enter(key(6, 1), "=C5+A1+B3"),
    ])).unwrap();
    while host.advance() {}
    let find = |areas: Vec<Area>, active: Key, kind| {
        let request = query::SpecialCellsOf { areas, active, kind };
        operator.ask(request.request(), BUDGET).map(|answer| query::SpecialCellsOf::decode(answer).unwrap().body).unwrap()
    };
    let reads = SpecialCells::Precedents { all_levels: false };
    let first = SpecialCellsFound { areas: vec![Area(key(1, 1), key(2, 1))], active: key(1, 1) };
    assert_eq!(find(vec![one(3, 1)], key(3, 1), reads), first);
    assert_eq!(find(vec![one(6, 1)], key(6, 1), reads), SpecialCellsFound {
        areas: vec![one(5, 3), one(1, 1), one(3, 2)],
        active: key(5, 3),
    });
    assert_eq!(find(first.areas.clone(), key(2, 1), SpecialCells::Dependents { all_levels: false }).areas, vec![one(3, 1), one(6, 1)]);
    // Twice from A4.
    let back = find(vec![one(4, 1)], key(4, 1), reads);
    assert_eq!(back, SpecialCellsFound { areas: vec![one(3, 1)], active: key(3, 1) });
    assert_eq!(find(back.areas, back.active, reads), first);
}

/// Excel 16.0.20729: Ctrl+] takes what reads any cell of the selection, and through a formula that fills several cells
/// all of them.
#[test]
fn dependents_are_those_of_the_whole_selection_and_pass_through_filled_cells() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |first: (u32, u32), last: (u32, u32)| Area(key(first.0, first.1), key(last.0, last.1));
    let mut entries: Vec<_> = (2..=4).map(|row| enter(key(row, 1), "2")).collect();
    entries.push(enter(key(2, 3), "=A2:A4*2"));
    entries.extend((2..=4).map(|row| enter(key(row, 5), &format!("=C{row}+1"))));
    entries.push(enter(key(6, 7), "=A3+A4"));
    operator.commit(batch(1, entries)).unwrap();
    while host.advance() {}
    let find = |from: Area, kind| {
        let request = query::SpecialCellsOf { areas: vec![from], active: from.0, kind };
        operator.ask(request.request(), BUDGET).map(|answer| query::SpecialCellsOf::decode(answer).unwrap().body.areas).unwrap()
    };
    let (direct, all) = (SpecialCells::Dependents { all_levels: false }, SpecialCells::Dependents { all_levels: true });
    assert_eq!(find(area((2, 1), (4, 1)), direct), [area((2, 3), (4, 3)), area((6, 7), (6, 7))]);
    assert_eq!(find(area((2, 1), (2, 1)), all), [area((2, 3), (4, 3)), area((2, 5), (4, 5))]);
    assert_eq!(find(area((3, 5), (3, 5)), SpecialCells::Precedents { all_levels: true }), [area((3, 3), (3, 3)), area((2, 1), (4, 1))]);
}

/// Excel 16.0.20729: Find passes a row that a filter hides, and among values a row hidden by hand. Replace All leaves the
/// rows of a filter alone.
#[test]
fn find_and_replace_pass_hidden_rows() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    operator.commit(batch(1, vec![enter(at(1), "item"), enter(at(2), "milk"), enter(at(3), "tea")])).unwrap();
    while host.advance() {}
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let scope = FindScope { sheet, areas: vec![Area(at(1), at(1))] };
    let options = |look_in| FindOptions {
        text: "tea".into(), order: FindOrder::ByRows, within: FindWithin::Sheet, look_in, match_case: false, entire_cell: false,
    };
    let found = || [FindLookIn::Values, FindLookIn::Formulas].map(|look_in| {
        ask(&operator, query::FindIn { scope: scope.clone(), options: options(look_in), offset: 0 }).total
    });
    assert_eq!(found(), [1, 1]);
    operator.commit(revised(2, stamp(), ModelChange::SetRowsHidden { sheet, bands: vec![(3, 3)], hidden: true })).unwrap();
    assert_eq!(found(), [0, 1]);
    operator.commit(revised(3, stamp(), ModelChange::SetRowsHidden { sheet, bands: vec![(3, 3)], hidden: false })).unwrap();
    operator.commit(revised(4, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1), at(3)) })).unwrap();
    operator.commit(revised(5, stamp(), ModelChange::FilterByCell { at: at(2), by: calc_skin::CellFilter::Value })).unwrap();
    assert_eq!(found(), [0, 0]);
    let replace = ModelChange::Replace { scope: scope.clone(), options: options(FindLookIn::Formulas), replacement: "rice".into(), only: None };
    let _ = operator.commit(revised(6, stamp(), replace));
    assert_eq!(ask(&operator, query::Formula { at: at(3) }).input, "tea");
}

/// Excel 16.0.20625 (dc-g0n31, docs/research/entry-formats-2026-12-22): a typed or pasted sign makes a formula, a pasted
/// apostrophe stays, and Replace works on `50%` as it is edited.
#[test]
fn dc_g0n31__typed_pasted_and_replaced_texts() {
    let locale = calc_host::FormatProfile::for_culture("en-US");
    let (host, sheet) = workbook_with_options(HostOptions { locale, ..HostOptions::default() });
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    operator.commit(batch(1, vec![
        enter(at(1), "7"),
        enter(at(2), "+A1"),
        Change::Model(ModelChange::PasteText { at: at(3), text: "-A1".into() }),
        Change::Model(ModelChange::PasteText { at: at(4), text: "'50%".into() }),
        enter(at(5), "50%"),
    ])).unwrap();
    while host.advance() {}
    let cell = |row| ask(&operator, query::Formula { at: at(row) });
    assert_eq!((cell(2).input.as_str(), cell(3).input.as_str()), ("=+A1", "=-A1"));
    let shown = |row| {
        let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(row), at(row))) });
        cells.cells[0].text.clone()
    };
    assert_eq!([shown(2), shown(3), shown(4), shown(5)], ["7", "-7", "'50%", "50%"]);
    for (id, refused) in [(2, "+1:30"), (3, "@abc")] {
        let answer = operator.commit(batch(id, vec![enter(at(6), refused)]));
        assert!(matches!(answer, Err(Refusal::Excel { .. })), "{refused}: {answer:?}");
    }
    let options = FindOptions {
        text: "50%".into(), order: FindOrder::ByRows, within: FindWithin::Sheet, look_in: FindLookIn::Formulas,
        match_case: true, entire_cell: true,
    };
    let scope = FindScope { sheet, areas: vec![Area(at(5), at(5))] };
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(4, stamp, ModelChange::Replace { scope, options, replacement: "1:30".into(), only: None })).unwrap();
    while host.advance() {}
    assert_eq!(shown(5), "1:30");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_r6b20__a_number_typed_over_a_percent_cell_is_a_percentage() {
    let locale = calc_host::FormatProfile::for_culture("en-US");
    let (host, sheet) = workbook_with_options(HostOptions { locale, ..HostOptions::default() });
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    operator.commit(batch(1, (1..=4).map(|row| enter(at(row), "50%")).collect())).unwrap();
    while host.advance() {}
    assert!(ask(&operator, query::Formula { at: at(1) }).percent);
    assert!(!ask(&operator, query::Formula { at: at(9) }).percent);
    let over = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: true });
    // Typed over the cell, entered from F2, and typed over a General cell.
    operator.commit(batch(2, vec![over(at(1), "7"), enter(at(2), "7"), over(at(9), "7")])).unwrap();
    // Ctrl+Enter: the cell typed in decides for the others too.
    operator.commit(batch(3, vec![Change::Model(ModelChange::EnterSelection {
        at: at(3), areas: vec![Area(at(3), at(5))], text: "8".into(), over: true,
    })])).unwrap();
    while host.advance() {}
    let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(1), at(9))) }).cells;
    let shown = cells.iter().map(|cell| (cell.at.2, cell.text.as_str())).collect::<Vec<_>>();
    assert_eq!(shown, [(1, "7%"), (2, "700%"), (3, "8%"), (4, "8%"), (5, "8%"), (9, "7")]);
    let refused = operator.commit(batch(4, vec![over(at(1), "-5-")]));
    assert!(refused.is_err(), "{refused:?}");
}

/// The formula bar and F2 show a date, a time and a percentage as text that reads back as the same number (dc-7xbin).
#[test]
fn dc_7xbin__an_entry_is_edited_as_its_format_shows_it() {
    let locale = calc_host::FormatProfile::for_culture("en-US");
    let (host, sheet) = workbook_with_options(HostOptions { locale, ..HostOptions::default() });
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let typed = ["1/2/2026", "1/2/2026 12:30", "50%", "0.5", "1:30"];
    let edited = ["1/2/2026", "1/2/2026  12:30:00 PM", "50%", "0.5", "1:30:00 AM"];
    operator.commit(batch(1, typed.iter().enumerate().map(|(row, text)| enter(at(row as u32 + 1), text)).collect())).unwrap();
    while host.advance() {}
    let bar = || (1..=5).map(|row| ask(&operator, query::Formula { at: at(row) }).input).collect::<Vec<_>>();
    let cells = || ask(&operator, query::Cells { interest: Interest::Area(Area(at(1), at(5))) }).cells;
    assert_eq!(bar(), edited);
    let before = cells();
    assert_eq!(before.iter().map(|cell| cell.input.as_str()).collect::<Vec<_>>(), edited);
    // F2 and Enter without a change.
    operator.commit(batch(2, bar().iter().enumerate().map(|(row, text)| enter(at(row as u32 + 1), text)).collect())).unwrap();
    while host.advance() {}
    let after = cells();
    assert_eq!(
        after.iter().map(|cell| (&cell.shown.value, &cell.text)).collect::<Vec<_>>(),
        before.iter().map(|cell| (&cell.shown.value, &cell.text)).collect::<Vec<_>>(),
    );
}

/// Go To and the Name Box select the cells that a name stands for (dc-sei2d).
#[test]
fn dc_sei2d__a_defined_name_leads_to_its_cells() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
    });
    let stamp = operator.commit(batch(1, vec![
        enter(at(1, 1), "=SEQUENCE(4,4)"),
        enter(at(10, 1), "=SEQUENCE(3,2)"),
    ])).unwrap();
    let mut names = batch(2, vec![
        define("Rates", "=Sheet1!$B$2:$B$3"),
        define("Two", "=Sheet1!$A$1:$A$2,Sheet1!$C$1"),
        define("Spilled", "=Sheet1!$A$10#"),
        define("Five", "=5"),
    ]);
    names.base = Some(stamp.model);
    operator.commit(names).unwrap();
    while host.advance() {}
    let go = |name: &str| {
        let target = ask(&operator, query::Resolve { address: name.into() });
        operator.navigate(Target::Source(target))
    };
    for (name, cells) in [
        ("rates", vec![at(2, 2), at(3, 2)]),
        ("Two", vec![at(1, 1), at(2, 1), at(1, 3)]),
        ("Spilled", (10..=12).flat_map(|row| [at(row, 1), at(row, 2)]).collect()),
    ] {
        go(name).unwrap();
        let mut selected: Vec<_> = selected(&operator).into_iter().map(|cell| cell.0).collect();
        let mut cells: Vec<_> = cells;
        selected.sort();
        cells.sort();
        assert_eq!(selected, cells, "{name}");
    }
    let refused = go("Five").unwrap_err();
    assert!(matches!(&refused, Refusal::Invalid { reason } if reason == "Five does not refer to a range of cells"), "{refused:?}");
}

/// The Table Design tab on a table with a formula that names it (dc-sei2d).
#[test]
fn dc_sei2d__table_design_changes_the_table_at_the_active_cell() {
    use calc_skin::{TableEdit, TableOption};
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let sequence = std::cell::Cell::new(0);
    let next = || { sequence.set(sequence.get() + 1); sequence.get() };
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let change = |change| {
        let result = operator.commit(revised(next(), stamp(), change));
        while host.advance() {}
        result
    };
    let design = |edit| change(ModelChange::ChangeTable { at: at(2, 1), change: edit });
    let facts = || ask(&operator, query::Geometry { sheet }).tables;
    let texts = |row| ask(&operator, query::Cells { interest: Interest::Area(Area(at(row, 1), at(row, 3))) })
        .cells.iter().map(|cell| cell.text.clone()).collect::<Vec<_>>();
    let entries = [["Area", "Qty"], ["East", "4"], ["West", "9"]];
    operator.commit(batch(next(), entries.iter().enumerate().flat_map(|(row, line)| {
        line.iter().enumerate().map(move |(column, text)| (row as u32 + 1, column as u32 + 1, *text))
    }).map(|(row, column, text)| enter(at(row, column), text)).collect())).unwrap();
    change(ModelChange::CreateTable { selected: Area(at(1, 1), at(3, 2)), headers: true, style: None, name: None }).unwrap();
    operator.commit(batch(next(), vec![enter(at(1, 5), "=SUM(Table1[Qty])")])).unwrap();
    while host.advance() {}
    let made = facts();
    assert_eq!((made.len(), made[0].name.as_str(), made[0].area), (1, "Table1", Area(at(1, 1), at(3, 2))));
    assert_eq!(made[0].options, [TableOption::HeaderRow, TableOption::BandedRows, TableOption::FilterButton]);

    design(TableEdit::Rename("Orders".into())).unwrap();
    assert_eq!(facts()[0].name, "Orders");
    let formula = || ask(&operator, query::Formula { at: at(1, 5) }).input;
    assert_eq!(formula(), "=SUM(Orders[Qty])");
    for name in ["Two words", "A1", "3rd", ""] {
        assert!(matches!(design(TableEdit::Rename(name.into())), Err(Refusal::Excel { .. })), "{name}");
    }

    design(TableEdit::Set { option: TableOption::TotalRow, on: true }).unwrap();
    assert_eq!(texts(4), ["Total", "13"]);
    design(TableEdit::Set { option: TableOption::TotalRow, on: false }).unwrap();
    assert_eq!(texts(4), Vec::<String>::new());
    for (option, on) in [
        (TableOption::BandedRows, false), (TableOption::BandedColumns, true), (TableOption::FirstColumn, true),
        (TableOption::LastColumn, true), (TableOption::FilterButton, false),
    ] {
        design(TableEdit::Set { option, on }).unwrap();
        assert_eq!(facts()[0].options.contains(&option), on, "{option:?}");
    }

    // The header row stays where it is.
    assert!(design(TableEdit::Resize(Area(at(2, 1), at(4, 2)))).is_err());
    design(TableEdit::Resize(Area(at(1, 1), at(4, 3)))).unwrap();
    assert_eq!(facts()[0].area, Area(at(1, 1), at(4, 3)));

    design(TableEdit::ConvertToRange).unwrap();
    assert!(facts().is_empty());
    assert_eq!(formula(), "=SUM(Sheet1!$B$2:$B$4)");
    // The empty cell keeps the look of the table's style.
    assert_eq!(texts(2), ["East", "4", ""]);
    operator.run(Operation::Undo).unwrap();
    assert_eq!(facts()[0].name, "Orders");
}

/// The menu of a filter arrow: what it says of its column, and the filters by condition, rank, average and period.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_q4i5y__the_menu_of_a_filter_arrow_reads_and_filters_its_column() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || -> Vec<u32> {
        ask(&operator, query::Geometry { sheet }).rows.iter().filter(|row| row.2).map(|row| row.0).collect()
    };
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let columns = [
        ["Name", "pear", "Apple", "apple", "fig", ""],
        ["Amount", "10", "9", "100", "9", "7"],
        ["Day", "2025-03-04", "2025-01-15", "2024-03-01", "2025-07-01", "2023-02-28"],
    ];
    let mut entries = Vec::new();
    for (column, texts) in (1..).zip(&columns) {
        for (row, text) in (1..).zip(texts) {
            entries.push(enter(at(row, column), *text));
        }
    }
    let mut data = batch(1, entries);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(6, 3)) })).unwrap();
    let menu = |column| {
        ask(&operator, query::ColumnEntries { at: at(1, column), use_validation: true }).filter.expect("a filter arrow")
    };
    let texts = |menu: &query::ColumnFilterChoices| menu.values.iter().map(|value| value.0.clone()).collect::<Vec<_>>();

    // Small letters and capitals are one entry; numbers stand by size; dates show as their cells do.
    let names = menu(1);
    assert_eq!((names.name.as_str(), names.content, names.blank), ("Name", FilterContent::Text, Some(true)));
    assert_eq!(texts(&names), ["Apple", "fig", "pear"]);
    let amounts = menu(2);
    assert_eq!((amounts.content, texts(&amounts)), (FilterContent::Number, ["7", "9", "10", "100"].map(String::from).to_vec()));
    assert!(amounts.labels.is_empty() && !amounts.filtered && amounts.fills.len() == 1);
    let days = menu(3);
    assert_eq!((days.content, days.labels.len()), (FilterContent::Date, 5));
    assert!(days.labels[0].contains("2023"), "{:?}", days.labels);

    let mut id = 3;
    let mut filter = |column, filter: ColumnFilter| {
        operator.commit(revised(id, stamp(), ModelChange::FilterColumn { at: at(1, column), filter: filter.clone() })).unwrap();
        let rows = hidden();
        let now = menu(column);
        assert!(now.filtered);
        assert_eq!(now.current, Some(filter), "the menu states the filter it set");
        operator.commit(revised(id + 1, stamp(), ModelChange::SetColumnFilter { at: at(1, column), values: vec![], blank: false, clear: true })).unwrap();
        id += 2;
        assert_eq!((hidden(), menu(column).filtered), (vec![], false));
        rows
    };
    let one = |test, value: &str| ColumnFilter::Custom { and: true, conditions: vec![FilterCondition { test, value: value.into() }] };
    assert_eq!(filter(1, one(FilterTest::BeginsWith, "a")), [2, 5, 6]);
    assert_eq!(filter(1, one(FilterTest::NotContains, "p")), [2, 3, 4]);
    assert_eq!(filter(1, one(FilterTest::EndsWith, "R")), [3, 4, 5, 6]);
    assert_eq!(filter(2, one(FilterTest::GreaterThan, "9")), [3, 5, 6]);
    let between = |and, low: &str, high: &str| ColumnFilter::Custom {
        and,
        conditions: vec![
            FilterCondition { test: FilterTest::GreaterThanOrEqual, value: low.into() },
            FilterCondition { test: FilterTest::LessThanOrEqual, value: high.into() },
        ],
    };
    assert_eq!(filter(2, between(true, "9", "10")), [4, 6]);
    assert_eq!(filter(2, between(false, "100", "7")), [2, 3, 5]);
    assert_eq!(filter(2, ColumnFilter::Ranked { bottom: false, percent: false, count: 2 }), [3, 5, 6]);
    assert_eq!(filter(2, ColumnFilter::Ranked { bottom: true, percent: false, count: 1 }), [2, 3, 4, 5]);
    assert_eq!(filter(2, ColumnFilter::Average { below: false }), [2, 3, 5, 6]);
    assert_eq!(filter(3, ColumnFilter::Period(FilterPeriod::InMonth(3))), [3, 5, 6]);
    assert_eq!(filter(3, ColumnFilter::Period(FilterPeriod::InQuarter(3))), [2, 3, 4, 6]);
    // A date is typed as a cell takes it, kept as its number and shown again as a date.
    let label = days.labels[2].clone();
    assert_eq!(filter(3, one(FilterTest::LessThan, &label)), [2, 3, 5]);

    for refused in [
        ColumnFilter::Ranked { bottom: false, percent: true, count: 101 },
        ColumnFilter::Ranked { bottom: false, percent: false, count: 0 },
        ColumnFilter::Period(FilterPeriod::InMonth(13)),
        ColumnFilter::Custom { and: true, conditions: vec![] },
    ] {
        let answer = operator.commit(revised(90, stamp(), ModelChange::FilterColumn { at: at(1, 2), filter: refused }));
        assert!(matches!(answer, Err(Refusal::Invalid { .. })), "{answer:?}");
    }
}

/// The dates of a filter arrow stand by year, month and day. The chosen ones are kept in the file as whole years,
/// months, days or times, and the icons of the cells are offered with the cells without one last.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__a_filter_arrow_keeps_dates_by_year_month_and_day_and_offers_icons() {
    let (host, sheet) = localized_workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let columns = [
        ["Day", "2026-01-05", "2026-01-06", "2026-02-05", "2025-02-11", "2025-03-12 09:30", "none"],
        ["Count", "3", "1", "2", "3", "", "1"],
    ];
    let entries = (1..).zip(&columns).flat_map(|(column, texts)| {
        (1..).zip(texts).map(move |(row, text)| enter(at(row, column), *text))
    }).collect();
    let mut data = batch(1, entries);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::AddConditionalRule {
        sheet,
        rule: Box::new(NewConditionalRule {
            areas: vec![Area(at(2, 2), at(7, 2))],
            test: ConditionalTest::IconSet { set: "3Arrows".into(), reverse: false, icon_only: false },
            fill_rgb: None, look: Default::default(), stop_if_true: false,
        }),
    })).unwrap();
    operator.commit(revised(3, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(7, 2)) })).unwrap();
    let hidden = |host: &SkinHost, sheet| -> Vec<u32> {
        ask(&port(host), query::Geometry { sheet }).rows.iter().filter(|row| row.2).map(|row| row.0).collect()
    };
    let menu = |host: &SkinHost, sheet: Sheet, column| {
        ask(&port(host), query::ColumnEntries { at: Key(sheet.0, sheet.1, 1, column), use_validation: true }).filter.expect("a filter arrow")
    };
    let days = menu(&host, sheet, 1);
    assert_eq!(days.content, FilterContent::Date);
    assert_eq!(days.dates, [
        vec![2025, 2, 11], vec![2025, 3, 12, 9, 30, 0], vec![2026, 1, 5], vec![2026, 1, 6], vec![2026, 2, 5], vec![],
    ]);
    assert!(days.icons.is_empty() || days.icons.len() == 1);

    let mut id = 4;
    let mut choose = |chosen: [bool; 6], rows: &[u32], kept: &[&str], gone: &[&str]| {
        let values = days.values.iter().zip(chosen).filter(|(_, chosen)| *chosen).map(|(value, _)| value.0.clone()).collect();
        operator.commit(revised(id, stamp(), ModelChange::SetColumnFilter { at: at(1, 1), values, blank: false, clear: false })).unwrap();
        id += 1;
        assert_eq!(hidden(&host, sheet), rows);
        let ticks = |menu: query::ColumnFilterChoices| menu.values.iter().map(|value| value.1).collect::<Vec<_>>();
        assert_eq!(ticks(menu(&host, sheet, 1)), chosen);
        let saved = host.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        });
        let source = std::sync::Arc::new(calc_doc::MemorySource::new(saved.clone()));
        let package = calc_doc::open(source, &calc_doc::OpenPolicy::default()).unwrap();
        let xml = String::from_utf8(package.package().read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        for part in kept {
            assert!(xml.contains(part), "{part} in {xml}");
        }
        for part in gone {
            assert!(!xml.contains(part), "{part} in {xml}");
        }
        let (reopened, sheet) = object_fixture(&saved);
        assert_eq!((hidden(&reopened, sheet), ticks(menu(&reopened, sheet, 1))), (rows.to_vec(), chosen.to_vec()));
    };
    choose([true, true, false, false, true, true], &[2, 3],
        &["dateTimeGrouping=\"year\" year=\"2025\"", "dateTimeGrouping=\"month\" year=\"2026\" month=\"2\"", "val=\"none\""],
        &["dateTimeGrouping=\"day\""]);
    choose([false, false, true, false, false, false], &[3, 4, 5, 6, 7],
        &["dateTimeGrouping=\"day\" year=\"2026\" month=\"1\" day=\"5\""], &["dateTimeGrouping=\"month\"", "val=\"none\""]);
    operator.commit(revised(20, stamp(), ModelChange::SetColumnFilter { at: at(1, 1), values: vec![], blank: false, clear: true })).unwrap();

    let counts = menu(&host, sheet, 2);
    let icons: Vec<_> = counts.icons.iter().map(|(icon, at)| (icon.as_ref().map(|icon| (icon.set.as_str(), icon.index)), at.2)).collect();
    // From the lowest up, and No Icon last.
    assert_eq!(icons, [(Some(("3Arrows", 0)), 3), (Some(("3Arrows", 1)), 4), (Some(("3Arrows", 2)), 2), (None, 6)]);
    for (id, icon, rows) in [(21, 0, vec![2, 4, 5, 6]), (22, 3, vec![2, 3, 4, 5, 7])] {
        operator.commit(revised(id, stamp(), ModelChange::FilterByCell { at: counts.icons[icon].1, by: CellFilter::Icon })).unwrap();
        assert_eq!((hidden(&host, sheet), menu(&host, sheet, 2).icon), (rows, Some(icon as u32)));
    }
}

/// A list of values holds the shown texts, in the file too, and a filter matches on them; a plain number among dates
/// stands by itself (Excel 16.0.20625).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__a_filter_matches_the_shown_text_and_plain_numbers_are_no_dates() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let columns = [["Amount", "1234.5", "1234.504", "99", "1234.51", "5"], ["Day", "46027", "46028", "46400", "5", "46027"]];
    let entries = (1..).zip(&columns).flat_map(|(column, texts)| (1..).zip(texts).map(move |(row, text)| enter(at(row, column), *text))).collect();
    let mut data = batch(1, entries);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    for (id, area, code) in [(2, Area(at(2, 1), at(5, 1)), "#,##0.00"), (3, Area(at(2, 2), at(4, 2)), "yyyy-mm-dd")] {
        operator.commit(format_cells(id, stamp(), vec![area], CellFormatting { number_format: Some(code.into()), ..Default::default() })).unwrap();
    }
    operator.commit(revised(4, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(6, 2)) })).unwrap();
    let hidden = |host: &SkinHost, sheet| -> Vec<u32> {
        ask(&port(host), query::Geometry { sheet }).rows.iter().filter(|row| row.2).map(|row| row.0).collect()
    };
    let menu = |column| ask(&operator, query::ColumnEntries { at: at(1, column), use_validation: true }).filter.expect("a filter arrow");
    let save = || host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let xml = |saved: &[u8]| {
        let package = calc_doc::open(std::sync::Arc::new(calc_doc::MemorySource::new(saved.to_vec())), &calc_doc::OpenPolicy::default()).unwrap();
        String::from_utf8(package.package().read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap()
    };
    let texts = |column| menu(column).values.into_iter().map(|value| value.0).collect::<Vec<_>>();
    assert_eq!(texts(1), ["5", "99.00", "1,234.50", "1,234.51"]);
    let choose = |id, column, values: &[&str], clear| {
        let values = values.iter().map(|value| value.to_string()).collect();
        operator.commit(revised(id, stamp(), ModelChange::SetColumnFilter { at: at(1, column), values, blank: false, clear })).unwrap();
    };
    choose(5, 1, &["1,234.50"], false);
    assert_eq!(hidden(&host, sheet), [4, 5, 6]);
    let saved = save();
    assert!(xml(&saved).contains("<filter val=\"1,234.50\"/>"), "{}", xml(&saved));
    let (reopened, again) = object_fixture(&saved);
    assert_eq!(hidden(&reopened, again), [4, 5, 6]);
    choose(6, 1, &["1234.5"], false);
    assert_eq!(hidden(&host, sheet), [2, 3, 4, 5, 6]);
    choose(7, 1, &[], true);
    operator.commit(revised(8, stamp(), ModelChange::FilterByCell { at: at(3, 1), by: CellFilter::Value })).unwrap();
    assert_eq!(hidden(&host, sheet), [4, 5, 6]);
    choose(9, 1, &[], true);

    assert_eq!(menu(2).dates, [vec![], vec![2026, 1, 5], vec![], vec![2026, 1, 6], vec![2027, 1, 13]]);
    choose(10, 2, &["2026-01-05 00:00:00", "2026-01-06 00:00:00"], false);
    assert_eq!(hidden(&host, sheet), [4, 5, 6]);
    // The whole year does not take the plain number of one of its days along.
    choose(11, 2, &["2026-01-06 00:00:00"], false);
    assert_eq!(hidden(&host, sheet), [2, 4, 5, 6]);
    operator.commit(revised(12, stamp(), ModelChange::FilterByCell { at: at(2, 2), by: CellFilter::Value })).unwrap();
    assert_eq!(hidden(&host, sheet), [3, 4, 5, 6]);
    // By the date's text, as Excel saves it.
    assert!(xml(&save()).contains("<filter val=\"2026-01-05\"/>"), "{}", xml(&save()));
    assert_eq!(menu(2).values.iter().filter(|value| value.1).map(|value| value.0.as_str()).collect::<Vec<_>>(), ["2026-01-05 00:00:00"]);
}

/// A filter keeps the texts that are let through, so what it can't tell apart is one entry of the list: a number and a
/// text that read alike, TRUE and the text TRUE (docs/reviews/codex/filter-code-ticks.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_filter_lists_what_it_cannot_tell_apart_once() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || ask(&operator, query::Geometry { sheet }).rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
    let cells = ["Code", "7", "=\"7\"", "=\"07\"", "=TRUE", "'TRUE", "=\"K07\"", "=\"k07\"", "=NA()", "'#N/A"];
    operator.commit(batch(1, (1..).zip(cells).map(|(row, text)| enter(at(row, 1), text)).collect())).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(10, 1)) })).unwrap();
    let list = || {
        let entries = query::ColumnEntries { at: at(1, 1), use_validation: true };
        ask(&operator, entries).filter.unwrap().values
    };
    let texts: Vec<_> = list().into_iter().map(|(text, _)| text).collect();
    assert_eq!(texts, ["7", "#N/A", "07", "K07", "TRUE"]);
    let rows = [vec![2, 3], vec![9, 10], vec![4], vec![7, 8], vec![5, 6]];
    for ((id, text), rows) in (3..).zip(&texts).zip(rows) {
        let choose = ModelChange::SetColumnFilter { at: at(1, 1), values: vec![text.clone()], blank: false, clear: false };
        operator.commit(revised(id, stamp(), choose)).unwrap();
        let gone = hidden();
        assert_eq!((2..=10).filter(|row| !gone.contains(row)).collect::<Vec<_>>(), rows, "{text}");
        let ticked: Vec<_> = list().into_iter().filter_map(|(text, ticked)| ticked.then_some(text)).collect();
        assert_eq!(ticked, [text.clone()]);
    }
}

/// Excel on a computer that parts thousands with a space: the text of a filter is what the cell shows there.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__a_filter_keeps_the_text_of_the_region_without_padding() {
    use calc_host::value::CellKey;
    let (host, sheet) = workbook();
    let list = |host: &SkinHost, sheet: Sheet, column| host.with_session(SelectionCause::Open, |session| {
        let at = CellKey::new(sheet.id(), 1, column).unwrap();
        calc_host::filter_menu(session.host(), at).unwrap().values.into_iter().map(|value| (value.text, value.label)).collect::<Vec<_>>()
    });
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let columns = [["Amount", "1234.5", "-7"], ["Third", "=1/3", "1.5"]];
    let entries = (1..).zip(&columns).flat_map(|(column, texts)| (1..).zip(texts).map(move |(row, text)| enter(at(row, column), *text))).collect();
    let mut data = batch(1, entries);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let accounting = r##"_(* #,##0.00_);_(* \(#,##0.00\);_(* "-"??_);_(@_)"##;
    operator.commit(format_cells(2, stamp(), vec![Area(at(2, 1), at(3, 1))], CellFormatting { number_format: Some(accounting.into()), ..Default::default() })).unwrap();
    operator.commit(revised(3, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(3, 2)) })).unwrap();
    let same = |texts: &[&str]| texts.iter().map(|text| (text.to_string(), text.to_string())).collect::<Vec<_>>();
    assert_eq!(list(&host, sheet, 1), same(&["(7.00)", "1,234.50"]));
    assert_eq!(list(&host, sheet, 2), same(&["0.333333333", "1.5"]));

    for ((decimal, thousands), shown) in [((".", "\u{a0}"), ["1 234.50", "1.5"]), ((",", "."), ["1.234,50", "1,5"])] {
        let profile = calc_host::FormatProfile::for_culture("en-ZA").unwrap().with_separators(decimal, thousands).unwrap();
        let (host, sheet) = workbook_with_options(HostOptions { locale: Some(profile), ..Default::default() });
        let operator = port(&host);
        let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let entries = vec![enter(at(1, 1), "Amount"), enter(at(2, 1), "=2469/2"), enter(at(1, 2), "Half"), enter(at(2, 2), "=3/2")];
        operator.commit(batch(1, entries)).unwrap();
        operator.commit(format_cells(2, stamp(), vec![Area(at(2, 1), at(2, 1))], CellFormatting {
            number_format: Some("#,##0.00".into()), ..Default::default()
        })).unwrap();
        operator.commit(revised(3, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(2, 2)) })).unwrap();
        assert_eq!([1, 2].map(|column| list(&host, sheet, column).remove(0).0), shown);
    }
}

/// A condition takes in the rows right below the list, so the list of values names what they hold: a choice from it hid a
/// row that it had not shown (review of 1 January 2027).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_filter_lists_the_rows_below_that_it_takes_in() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || ask(&operator, query::Geometry { sheet }).rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
    let list = || ask(&operator, query::ColumnEntries { at: at(1), use_validation: true }).filter.unwrap().values;
    let named = |values: &[(&str, bool)]| values.iter().map(|(text, on)| ((*text).to_owned(), *on)).collect::<Vec<_>>();
    operator.commit(batch(1, (1..).zip(["Part", "Axle", "Bolt", "Cap"]).map(|(row, text)| enter(at(row), text)).collect())).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::ToggleAutoFilter { selected: Area(at(1), at(4)) })).unwrap();
    operator.commit(batch(3, vec![enter(at(5), "Dowel"), enter(at(7), "Elbow")])).unwrap();
    assert_eq!(list(), named(&[("Axle", true), ("Bolt", true), ("Cap", true), ("Dowel", true)]));
    let values = ["Axle", "Cap", "Dowel"].map(String::from).to_vec();
    operator.commit(revised(4, stamp(), ModelChange::SetColumnFilter { at: at(1), values, blank: false, clear: false })).unwrap();
    assert_eq!(hidden(), [3]);
    operator.commit(batch(5, vec![enter(at(6), "Flange")])).unwrap();
    // Now the next row reaches the last one, and none of the two is chosen.
    assert_eq!(list(), named(&[("Axle", true), ("Bolt", false), ("Cap", true), ("Dowel", true), ("Elbow", false), ("Flange", false)]));
}

/// OK in a filter's list with the boxes as they were leaves the filter as it was. A date that the filter let through by
/// its text did not become a whole year (docs/reviews/codex/filter-code-ticks.md).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_unchanged_filter_list_keeps_its_filter() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || ask(&operator, query::Geometry { sheet }).rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
    let commit = |id, change| { operator.commit(revised(id, stamp(), change)).unwrap(); };
    // 31 December 2025, a Wednesday, and 1 January 2026.
    let cells = [["Seen", "46022", "=\"Wed\"", "46023"], ["Day", "46022", "46023", "46024"]];
    let entries = (1..).zip(cells).flat_map(|(column, texts)| (1..).zip(texts).map(move |(row, text)| enter(at(row, column), text))).collect();
    operator.commit(batch(1, entries)).unwrap();
    let days = |id, column, format: &str| {
        let format = CellFormatting { number_format: Some(format.into()), ..Default::default() };
        operator.commit(format_cells(id, stamp(), vec![Area(at(2, column), at(4, column))], format)).unwrap();
    };
    days(2, 1, "ddd");
    days(3, 2, "yyyy-mm-dd");
    commit(4, ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(4, 2)) });
    let criteria = |column| host.with_session(SelectionCause::Open, |session| {
        let id = calc_host::value::CellKey::new(sheet.id(), 1, column).unwrap();
        calc_host::filter_menu(session.host(), id).unwrap().criteria
    });
    let confirm = |id, column| {
        let list = ask(&operator, query::ColumnEntries { at: at(1, column), use_validation: true }).filter.unwrap().values;
        let values = list.into_iter().filter_map(|(text, ticked)| ticked.then_some(text)).collect();
        commit(id, ModelChange::SetColumnFilter { at: at(1, column), values, blank: false, clear: false });
    };
    // The search found only the text.
    commit(5, ModelChange::SetColumnFilter { at: at(1, 1), values: vec!["Wed".into()], blank: false, clear: false });
    let chosen = criteria(1);
    assert_eq!(chosen, Some(calc_host::FilterCriteria::Values { values: vec!["Wed".into()], blank: false }));
    assert_eq!(hidden(), [4]);
    confirm(6, 1);
    assert_eq!(criteria(1), chosen);
    // On Monday 29 December only the text is left.
    commit(7, ModelChange::Enter { at: at(2, 1), text: "46020".into(), over: false });
    commit(8, ModelChange::ReapplyFilter { at: at(1, 1) });
    assert_eq!(hidden(), [2, 4]);
    commit(9, ModelChange::SetColumnFilter { at: at(1, 1), values: Vec::new(), blank: false, clear: true });

    // The same after Filter by Selected Cell's Value, which keeps the date's text.
    commit(10, ModelChange::FilterByCell { at: at(2, 2), by: CellFilter::Value });
    let chosen = criteria(2);
    assert_eq!(chosen, Some(calc_host::FilterCriteria::Values { values: vec!["2025-12-31".into()], blank: false }));
    confirm(11, 2);
    assert_eq!(criteria(2), chosen);
    // Another choice is a new filter: 2026 is ticked whole.
    let values = ["2026-01-01 00:00:00", "2026-01-02 00:00:00"].map(String::from).to_vec();
    commit(12, ModelChange::SetColumnFilter { at: at(1, 2), values, blank: false, clear: false });
    assert_eq!(criteria(2), Some(calc_host::FilterCriteria::Dates { groups: vec![vec![2026]], values: Vec::new(), blank: false }));
    confirm(13, 2);
    assert_eq!(hidden(), [2]);
}

/// OK in an unchanged filter list drops a value that has left the column (Excel 16.0.20729, 1 January 2027).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_unchanged_filter_list_drops_a_value_that_left_the_column() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let hidden = || ask(&operator, query::Geometry { sheet }).rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
    let commit = |id, change| { operator.commit(revised(id, stamp(), change)).unwrap(); };
    let criteria = || host.with_session(SelectionCause::Open, |session| {
        let id = calc_host::value::CellKey::new(sheet.id(), 1, 1).unwrap();
        calc_host::filter_menu(session.host(), id).unwrap().criteria
    });
    let confirm = |id| {
        let list = ask(&operator, query::ColumnEntries { at: at(1, 1), use_validation: true }).filter.unwrap().values;
        let values = list.into_iter().filter_map(|(text, ticked)| ticked.then_some(text)).collect();
        commit(id, ModelChange::SetColumnFilter { at: at(1, 1), values, blank: false, clear: false });
    };
    let texts = (1..).zip(["Fruit", "apple", "gone", "kiwi", "pear"]);
    operator.commit(batch(1, texts.map(|(row, text)| enter(at(row, 1), text)).collect())).unwrap();
    commit(2, ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(5, 1)) });
    let values = ["gone", "kiwi", "pear"].map(String::from).to_vec();
    commit(3, ModelChange::SetColumnFilter { at: at(1, 1), values: values.clone(), blank: false, clear: false });
    confirm(4);
    assert_eq!((criteria(), hidden()), (Some(calc_host::FilterCriteria::Values { values, blank: false }), vec![2]));
    commit(5, ModelChange::Enter { at: at(3, 1), text: "plum".into(), over: false });
    commit(6, ModelChange::SetColumnFilter { at: at(1, 1), values: vec!["kiwi".into(), "pear".into()], blank: false, clear: false });
    assert_eq!(hidden(), [2, 3]);
    let values = ["kiwi", "pear"].map(String::from).to_vec();
    assert_eq!(criteria(), Some(calc_host::FilterCriteria::Values { values, blank: false }));
    commit(7, ModelChange::Enter { at: at(3, 1), text: "gone".into(), over: false });
    commit(8, ModelChange::ReapplyFilter { at: at(1, 1) });
    assert_eq!(hidden(), [2, 3]);
}

/// The colors a filter arrow offers are those of the cells: a white fill counts, a table's style does not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_q4i5y__a_filter_arrow_offers_the_colors_of_the_cells_and_not_of_the_table_style() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row| Key(sheet.0, sheet.1, row, 2);
    let mut data = batch(1, vec![enter(at(1), "Label"), enter(at(2), "a"), enter(at(3), "b"), enter(at(4), "c"), enter(at(5), "d")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::CreateTable { selected: Area(at(1), at(5)), headers: true, style: None, name: None })).unwrap();
    let menu = || ask(&operator, query::ColumnEntries { at: at(1), use_validation: true }).filter.expect("a filter arrow");
    let plain = menu();
    assert_eq!((plain.fills.len(), plain.fonts.len(), plain.fills[0].color.as_ref()), (1, 1, None));
    for (id, rows, color) in [(3, (3, 3), [255, 0, 0]), (4, (4, 4), [255, 255, 255])] {
        operator.commit(format_cells(id, stamp(), vec![Area(at(rows.0), at(rows.1))], CellFormatting {
            fill_color: Some(FormatColor::Rgb(color)), ..Default::default()
        })).unwrap();
    }
    operator.commit(format_cells(5, stamp(), vec![Area(at(5), at(5))], CellFormatting {
        font_color: Some(FormatColor::Rgb([0, 0, 255])), ..Default::default()
    })).unwrap();
    let shown = menu();
    let colors = |list: &[FilterColor]| list.iter().map(|entry| (entry.color.clone(), entry.at.2)).collect::<Vec<_>>();
    assert_eq!(colors(&shown.fills), [(Some("#ff0000".into()), 3), (Some("#ffffff".into()), 4), (None, 2)]);
    assert_eq!(colors(&shown.fonts), [(Some("#0000ff".into()), 5), (None, 2)]);
    operator.commit(revised(6, stamp(), ModelChange::FilterByCell { at: shown.fills[1].at, by: CellFilter::Fill })).unwrap();
    assert_eq!(menu().color, Some(ChosenColor { by: CellFilter::Fill, color: Some("#ffffff".into()) }));
    operator.commit(revised(7, stamp(), ModelChange::FilterByCell { at: shown.fonts[1].at, by: CellFilter::Font })).unwrap();
    assert_eq!(menu().color, Some(ChosenColor { by: CellFilter::Font, color: None }));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__a_sheet_lists_its_comments_with_replies_and_no_notes() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let comment = |author: &str, text: &str, reply| ReviewChange::Comment {
        author: author.into(), text: text.into(), timestamp: "2026-12-23T10:00:00.000Z".into(), reply,
    };
    let steps = [
        (at(7, 1), comment("Pat", "Second", false)),
        (at(2, 4), comment("Pat", "First", false)),
        (at(2, 4), comment("Sam", "Answer", true)),
        (at(1, 1), ReviewChange::NewNote { author: "Lee".into(), text: "A note".into(), shown: false }),
    ];
    for (id, (at, change)) in (1..).zip(steps) {
        operator.commit(revised(id, stamp(), ModelChange::ReviewCell { at, change })).unwrap();
    }
    let said: Vec<_> = ask(&operator, query::CommentsOf { sheet }).comments.into_iter()
        .map(|comment| (comment.at, comment.review.transcript())).collect();
    assert_eq!(said, [(at(2, 4), "Pat: First\nSam: Answer".to_owned()), (at(7, 1), "Pat: Second".to_owned())]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_coi23__a_page_may_follow_a_form_of_forty_fields_but_not_without_end() {
    let (host, _) = workbook();
    let operator = port(&host);
    let opened = (0..200).map_while(|_| operator.watch(WorkbookQuery::CalcState, BUDGET).ok()).count();
    assert_eq!(opened, 128);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1u7pt__a_page_makes_a_data_table() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let mut data = batch(1, vec![enter(at(20, 1), "3"), enter(at(21, 4), "=A20*10"), enter(at(22, 3), "1"), enter(at(23, 3), "2")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    let make = |id, column_input| revised(id, stamp(), ModelChange::DataTable { area: Area(at(21, 3), at(23, 4)), row_input: None, column_input });
    assert!(matches!(operator.commit(make(2, None)), Err(Refusal::Excel { .. })));
    operator.commit(make(3, Some(at(20, 1)))).unwrap();
    let formula = |row| ask(&operator, query::Formula { at: at(row, 4) }).input;
    assert_eq!((formula(22), formula(23)), ("=TABLE(,A20)".to_owned(), "=TABLE(,A20)".to_owned()));
    let mut part = batch(4, vec![enter(at(22, 4), "9")]);
    part.workbook = Some(stamp().workbook);
    part.base = Some(stamp().model);
    let refused = operator.commit(part);
    assert!(matches!(&refused, Err(Refusal::Excel { reason }) if reason.contains("Can't change part of a data table.")), "{refused:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__watched_cells_tell_what_they_hold() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let title = ask(&operator, query::Summary).sheets[0].name.clone();
    let mut data = batch(1, vec![enter(at(20, 1), "3"), enter(at(21, 1), "=A20*2")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    operator.commit(revised(2, stamp(), ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: "Double".into(), formula: format!("='{title}'!$A$21"), comment: None },
    })).unwrap();
    let watch = |id, add: Vec<Area>, remove: Vec<Key>| operator.commit(revised(id, stamp(), ModelChange::Watch { add, remove }));
    watch(3, vec![Area(at(20, 1), at(21, 1))], vec![]).unwrap();
    let held = || -> Vec<_> {
        ask(&operator, query::WatchedCellsOf {}).cells.into_iter().map(|cell| (cell.at, cell.name, cell.value, cell.formula)).collect()
    };
    let double = (at(21, 1), Some("Double".to_owned()), "6".to_owned(), Some("=A20*2".to_owned()));
    assert_eq!(held(), [(at(20, 1), None, "3".to_owned(), None), double.clone()]);
    assert!(watch(4, vec![Area(at(20, 1), at(20, 1))], vec![]).is_err(), "each cell once");
    watch(5, vec![], vec![at(20, 1)]).unwrap();
    assert_eq!(held(), [double]);
    assert!(watch(6, vec![Area(at(1, 1), at(1001, 1))], vec![]).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__apply_names_writes_the_chosen_names_in_the_formulas() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let title = ask(&operator, query::Summary).sheets[0].name.clone();
    let mut data = batch(1, vec![enter(at(20, 1), "3"), enter(at(21, 1), "4"), enter(at(20, 3), "=A20*2"), enter(at(21, 3), "=SUM($A$20:$A$21)+$A$20")]);
    data.workbook = Some(stamp().workbook);
    data.base = Some(stamp().model);
    operator.commit(data).unwrap();
    for (id, name, cells) in [(2, "Rate", "$A$20"), (3, "Parts", "$A$20:$A$21")] {
        operator.commit(revised(id, stamp(), ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: name.into(), formula: format!("='{title}'!{cells}"), comment: None },
        })).unwrap();
    }
    let formula = |row| ask(&operator, query::Formula { at: at(row, 3) }).input;
    let apply = |id, names: &[&str], absolute_only| operator.commit(revised(id, stamp(), ModelChange::ApplyNames {
        areas: vec![Area(at(1, 1), at(30, 9))], names: names.iter().map(|name| (*name).to_owned()).collect(), absolute_only,
    }));
    apply(4, &["Rate"], true).unwrap();
    assert_eq!((formula(20), formula(21)), ("=A20*2".to_owned(), "=SUM($A$20:$A$21)+Rate".to_owned()));
    apply(5, &["Rate", "Parts"], false).unwrap();
    assert_eq!((formula(20), formula(21)), ("=Rate*2".to_owned(), "=SUM(Parts)+Rate".to_owned()));
    assert!(matches!(apply(6, &["Rate", "Parts"], false), Err(Refusal::Excel { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__charts_shapes_pictures_and_sparklines_go_on_a_sheet_just_added() {
    use calc_skin::NewDrawing;
    let (mut host, first) = workbook();
    let mut number = 0;
    let mut run = |host: &SkinHost, sheet: Sheet, change: ModelChange| {
        number += 1;
        let operator = port(host);
        let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = operator.commit(revised(number, stamp, change));
        while host.advance() {}
        done
    };
    let last = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| Sheet::of(session.host().sheets().last().unwrap().id()));
    run(&host, first, ModelChange::InsertWorksheetAfter { after: first }).unwrap();
    let mut sheet = last(&host);
    assert_ne!(sheet, first);
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);

    let operator = port(&host);
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let mut data = batch(100, (1..=3).flat_map(|row| (1..=3).map(move |column| (row, column)))
        .map(|(row, column)| enter(at(sheet, row, column), &(row * 10 + column).to_string())).collect());
    (data.workbook, data.base) = (Some(stamp.workbook), Some(stamp.model));
    operator.commit(data).unwrap();
    while host.advance() {}

    let range = Area(at(sheet, 1, 1), at(sheet, 3, 3));
    let chart = ModelChange::InsertChart { selected: range, chart: ChartChoice::Column, shown: Area(at(sheet, 6, 1), at(sheet, 30, 12)), by_rows: None };
    run(&host, sheet, chart).unwrap();
    let frame = |x: f64| ObjectFrame::Absolute { x, y: 40.0, width: 96.0, height: 48.0 };
    let dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    for (x, drawing) in [
        (10.0, NewDrawing::Shape { geometry: "ellipse".into(), caption: "Oval".into() }),
        (120.0, NewDrawing::TextBox),
        (230.0, NewDrawing::Picture { data_url: dot.into(), description: Some("dot.png".into()) }),
    ] {
        run(&host, sheet, ModelChange::InsertDrawing { sheet, drawing, frame: frame(x) }).unwrap();
    }
    run(&host, sheet, ModelChange::InsertSparklines { data: range, cells: Area(at(sheet, 1, 5), at(sheet, 3, 5)), kind: SparklineKind::Line }).unwrap();

    let facts = |host: &SkinHost, sheet: Sheet| {
        let objects = read_objects(&port(host), sheet);
        let mut drawings: Vec<_> = objects.drawings.iter().map(|drawing| (drawing.kind, drawing.name.clone(), drawing.frame.clone())).collect();
        drawings.sort_by(|a, b| a.1.cmp(&b.1));
        let sparklines = host.with_session(SelectionCause::Open, |session| {
            session.host().model().definitions().sparklines(sheet.id()).iter()
                .flat_map(|group| group.sparklines.iter().map(|one| format!("{} {}", one.cell, one.data))).collect::<Vec<_>>()
        });
        let design = objects.charts[0].design.clone().unwrap();
        (objects.charts.len(), design.kind, design.title, design.source.map(|area| (area.0.2, area.0.3, area.1.2, area.1.3)), drawings, sparklines)
    };
    let before = facts(&host, sheet);
    assert_eq!((before.0, before.4.len(), before.5.len()), (1, 3, 3));
    assert!(before.5[0].ends_with("!A1:C1"), "{:?}", before.5);

    let mut saved = Vec::new();
    host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    host = SkinHost::new(again);
    while host.advance() {}
    sheet = last(&host);
    assert_eq!(facts(&host, sheet), before);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_nje6x__a_new_chart_and_a_new_shape_go_into_rows_just_inserted_and_move_with_their_cells() {
    use calc_skin::NewDrawing;
    let (mut host, mut sheet) = workbook();
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let mut number = 0;
    let mut run = |host: &SkinHost, sheet: Sheet, changes: Vec<Change>| {
        number += 1;
        let operator = port(host);
        let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let mut edit = batch(number, changes);
        (edit.workbook, edit.base) = (Some(stamp.workbook), Some(stamp.model));
        operator.commit(edit).unwrap();
        while host.advance() {}
    };
    let model = |change| vec![Change::Model(change)];
    let rows = |sheet, first, last| Area(at(sheet, first, 1), at(sheet, last, 1));
    let above = |first, last| ModelChange::InsertCells { selected: rows(sheet, first, last), shift: InsertShift::EntireRow };
    run(&host, sheet, (1..=3).flat_map(|row| (1..=2).map(move |column| (row, column)))
        .map(|(row, column)| enter(at(sheet, row, column), &(row * 10 + column).to_string())).collect());
    // Two rows above the data, then a row inside it, filled.
    run(&host, sheet, model(above(1, 2)));
    run(&host, sheet, model(above(5, 5)));
    run(&host, sheet, vec![enter(at(sheet, 5, 1), "91"), enter(at(sheet, 5, 2), "92")]);
    let selected = Area(at(sheet, 3, 1), at(sheet, 6, 2));
    run(&host, sheet, model(ModelChange::InsertChart { selected, chart: ChartChoice::Column, shown: Area(at(sheet, 1, 1), at(sheet, 30, 12)), by_rows: None }));
    let name = |host: &SkinHost, sheet: Sheet| match read_objects(&port(host), sheet).charts.remove(0).source {
        SourceRef::Object { name, .. } => name,
        other => panic!("a chart is an object: {other:?}"),
    };
    let corner = |row, column| calc_skin::ObjectCorner { cell: at(sheet, row, column), dx: 0.0, dy: 0.0 };
    let frame = |top, bottom| ObjectFrame::Cells { from: corner(top, 4), to: corner(bottom, 8) };
    run(&host, sheet, model(ModelChange::PlaceObjects { sheet, places: vec![(name(&host, sheet), frame(1, 5))] }));
    let shape = NewDrawing::Shape { geometry: "rect".into(), caption: "Rectangle".into() };
    run(&host, sheet, model(ModelChange::InsertDrawing { sheet, drawing: shape, frame: frame(2, 5) }));

    let rows_of = |frame: &ObjectFrame| match frame {
        ObjectFrame::Cells { from, to } => (from.cell.2, to.cell.2),
        other => panic!("a frame between cells: {other:?}"),
    };
    let facts = |host: &SkinHost, sheet: Sheet| {
        let objects = read_objects(&port(host), sheet);
        let chart = &objects.charts[0];
        let source = chart.design.as_ref().unwrap().source.unwrap();
        let values: Vec<_> = chart.data.plots[0].series.iter().map(|series| series.values.iter().map(|bits| bits.map(f64::from_bits)).collect::<Vec<_>>()).collect();
        (rows_of(&chart.frame), rows_of(objects.drawings[0].frame.as_ref().unwrap()), (source.0.2, source.1.2), values)
    };
    let first = facts(&host, sheet);
    assert_eq!((first.0, first.1, first.2), ((1, 5), (2, 5), (3, 6)));
    assert_eq!(first.3[1], [12.0, 22.0, 92.0, 32.0].map(Some));

    // A row above all, one inside the data and the objects, and a deleted one move both.
    run(&host, sheet, model(above(1, 1)));
    run(&host, sheet, model(above(5, 5)));
    let second = facts(&host, sheet);
    assert_eq!((second.0, second.1, second.2), ((2, 7), (3, 7), (4, 8)));
    port(&host).run(Operation::Undo).unwrap();
    port(&host).run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(facts(&host, sheet), first);
    run(&host, sheet, model(ModelChange::DeleteCells { selected: rows(sheet, 1, 1), shift: DeleteShift::EntireRow }));
    // Another name for the sheet is the chart's too.
    run(&host, sheet, model(ModelChange::RenameSheet { sheet, name: "New name".into() }));
    let last = facts(&host, sheet);
    assert_eq!((last.0, last.1, last.2), ((1, 4), (1, 4), (2, 5)));

    let mut saved = Vec::new();
    host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    sheet = Sheet::of(again.host().sheets()[0].id());
    host = SkinHost::new(again);
    while host.advance() {}
    assert_eq!(facts(&host, sheet), last);
    // The chart the file holds now, after a row more.
    run(&host, sheet, model(ModelChange::InsertCells { selected: rows(sheet, 1, 1), shift: InsertShift::EntireRow }));
    let held = facts(&host, sheet);
    assert_eq!((held.0, held.1, held.2), ((2, 5), (2, 5), (3, 6)));
    assert_eq!(held.3, last.3);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_971p_57__open_notes_keep_their_box_and_print_where_they_stand() {
    use calc_host::{Axis, AxisChange, AxisEdit, SkinIntent};
    let (host, sheet) = workbook();
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let change = |host: &SkinHost, id, change| {
        let operator = port(host);
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, change)).unwrap();
    };
    let note = |text: &str| ReviewChange::NewNote { author: "Lee".into(), text: text.into(), shown: false };
    change(&host, 1, ModelChange::ReviewCell { at: at(1, 1), change: note("At the top") });
    change(&host, 2, ModelChange::ReviewCell { at: at(60, 2), change: note("Far below") });
    change(&host, 3, ModelChange::ReviewCell { at: at(60, 2), change: ReviewChange::ShowNote { shown: true } });
    let look = |host: &SkinHost, sheet: Sheet, row, column| {
        let at = Key(sheet.0, sheet.1, row, column);
        *ask(&port(host), query::Cells { interest: Interest::Area(Area(at, at)) }).cells[0].review.clone().unwrap().look.unwrap()
    };
    let corners = |look: &calc_skin::NoteLook| [look.from, look.to].map(|corner| (corner.cell.2, corner.dy, corner.cell.3, corner.dx));
    // The places Excel gives new notes, in rows of 20 and columns of 64 pixels.
    let metrics = calc_skin::worksheet_metrics(&ask(&port(&host), query::Geometry { sheet }));
    let size = |look: &calc_skin::NoteLook| { let rect = look.frame().rect(&metrics, 1.); (rect.width, rect.height) };
    let (top, below) = (look(&host, sheet, 1, 1), look(&host, sheet, 60, 2));
    assert_eq!((corners(&top)[0], corners(&below)[0]), ((1, 2, 2, 15), (59, 10, 3, 15)));
    assert_eq!((size(&top), size(&below)), ((144., 79.), (144., 79.)));

    let print = |host: &SkinHost, sheet| ask(&port(host), query::PrintPreviewOf { sheet });
    let pages = print(&host, sheet).plan.pages.len();
    assert!(print(&host, sheet).open_notes.is_empty());
    let settings = PageSettings { comments: Some(calc_skin::PrintComments::AsDisplayed), ..Default::default() };
    change(&host, 4, ModelChange::PageSetup { sheet, settings: Box::new(settings) });
    let shown = print(&host, sheet);
    assert!(shown.plan.pages.len() > pages, "the note's box lies on a page of its own");
    let [open] = &shown.open_notes[..] else { panic!("only the note that stays open prints") };
    assert_eq!((open.at, open.text.as_str(), &open.look), (at(60, 2), "Far below", &below));

    // Show All Notes prints them all; switched off, it closes also the one that stayed open by itself.
    change(&host, 5, ModelChange::ShowAllNotes { shown: true });
    assert_eq!(print(&host, sheet).open_notes.iter().map(|note| note.at).collect::<Vec<_>>(), [at(1, 1), at(60, 2)]);
    change(&host, 6, ModelChange::ShowAllNotes { shown: false });
    assert!(print(&host, sheet).open_notes.is_empty());
    change(&host, 7, ModelChange::ShowAllNotes { shown: false });
    change(&host, 8, ModelChange::ReviewCell { at: at(60, 2), change: ReviewChange::ShowNote { shown: true } });

    // Rows inserted inside the box make it longer, and the file says the same.
    host.with_session(SelectionCause::History, |session| {
        let edit = AxisEdit::new(sheet.id(), Axis::Rows, AxisChange::Insert, 61, 2).unwrap();
        assert!(session.dispatch(SkinIntent::EditAxis(edit)).accepted());
    });
    let longer = look(&host, sheet, 60, 2);
    assert_eq!(corners(&longer)[0], corners(&below)[0]);
    assert_eq!(longer.to.cell.2, below.to.cell.2 + 2);
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (reopened, sheet) = object_fixture(&bytes);
    assert_eq!(corners(&look(&reopened, sheet, 60, 2)), corners(&longer));
    assert_eq!(corners(&look(&reopened, sheet, 1, 1)), corners(&top));
    assert_eq!(print(&reopened, sheet).open_notes.len(), 1);

    // The sheet's objects name the notes that stand open, also far from the cells that are shown.
    let open = |host: &SkinHost, sheet| ask(&port(host), query::Objects { sheet }).open_notes;
    assert_eq!(open(&reopened, sheet).iter().map(|note| (note.at.2, note.text.as_str())).collect::<Vec<_>>(), [(60, "Far below")]);

    // The box of a note of the file goes to another place and gets another size; the file keeps the rest of the note.
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let corner = |row, dy, column, dx| calc_skin::NoteCorner { cell: at(row, column), dx, dy };
    let place = |from, to| ModelChange::ReviewCell { at: at(60, 2), change: ReviewChange::PlaceNote { from, to } };
    change(&reopened, 20, place(corner(50, 3, 5, 7), corner(58, 11, 8, 1)));
    let moved = look(&reopened, sheet, 60, 2);
    assert_eq!(corners(&moved), [(50, 3, 5, 7), (58, 11, 8, 1)]);
    assert_eq!((moved.fill.clone(), moved.runs.clone()), (longer.fill.clone(), longer.runs.clone()));
    let operator = port(&reopened);
    let refused = |change| {
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(revised(21, stamp, change)).unwrap_err()
    };
    refused(place(corner(58, 0, 5, 0), corner(50, 0, 8, 0)));
    refused(ModelChange::ReviewCell {
        at: at(9, 9), change: ReviewChange::PlaceNote { from: corner(1, 0, 1, 0), to: corner(2, 0, 2, 0) },
    });
    // A note made under Show All Notes stays open too.
    change(&reopened, 22, ModelChange::ReviewCell {
        at: at(70, 2), change: ReviewChange::NewNote { author: "Lee".into(), text: "Later".into(), shown: true },
    });
    let mut bytes = Vec::new();
    reopened.with_session(SelectionCause::History, |session| {
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    });
    let (again, sheet) = object_fixture(&bytes);
    assert_eq!(corners(&look(&again, sheet, 60, 2)), corners(&moved));
    assert_eq!(corners(&look(&again, sheet, 1, 1)), corners(&top));
    assert_eq!(open(&again, sheet).iter().map(|note| note.at.2).collect::<Vec<_>>(), [60, 70]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__charts_shapes_and_pictures_are_copied_pasted_duplicated_and_moved_to_other_sheets() {
    use calc_skin::{ChartDestination, NewDrawing};
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let workbook = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp.workbook;
    let copy = |copy, names: &[String]| operator.run(Operation::CopyObjects { workbook, copy, sheet, names: names.to_vec() }).map(|_| ());
    // The name, the first corner's cell and the chart's cells of every object, in front of one another as they lie.
    let corner = |frame: &ObjectFrame| match frame {
        ObjectFrame::Cells { from, .. } | ObjectFrame::Sized { from, .. } => (from.cell.2, from.cell.3, from.dx.round() as i64),
        other => panic!("a frame at a cell: {other:?}"),
    };
    let facts = |host: &SkinHost, sheet: Sheet| {
        let objects = read_objects(&port(host), sheet);
        let charts: Vec<_> = objects.charts.iter().map(|chart| {
            let SourceRef::Object { name, .. } = &chart.source else { panic!("a chart is an object") };
            (name.clone(), corner(&chart.frame), chart.design.as_ref().unwrap().source.map(|area| (Sheet(area.0.0, area.0.1), area.0.2, area.1.2)))
        }).collect();
        let drawings: Vec<_> = objects.drawings.iter()
            .map(|drawing| (drawing.name.clone(), corner(drawing.frame.as_ref().unwrap()), drawing.kind, drawing.picture.as_ref().and_then(|picture| picture.stored_bytes)))
            .collect();
        (charts, drawings)
    };

    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let mut data = batch(900, (1..=3).flat_map(|row| (1..=2).map(move |column| (row, column)))
        .map(|(row, column)| enter(at(sheet, row, column), &(row * 10 + column).to_string())).collect());
    (data.workbook, data.base) = (Some(stamp.workbook), Some(stamp.model));
    operator.commit(data).unwrap();
    while host.advance() {}
    let mut number = 900;
    let mut run = |change| { number += 1; run_at(&host, &operator, sheet, number, change) };
    run(ModelChange::InsertWorksheetAfter { after: sheet }).unwrap();
    let other = host.with_session(SelectionCause::Open, |session| Sheet::of(session.host().sheets().last().unwrap().id()));
    let spot = |row, column| calc_skin::ObjectCorner { cell: at(sheet, row, column), dx: 0.0, dy: 0.0 };
    let frame = |top, left| ObjectFrame::Cells { from: spot(top, left), to: spot(top + 4, left + 2) };
    run(ModelChange::InsertChart { selected: Area(at(sheet, 1, 1), at(sheet, 3, 2)), chart: ChartChoice::Column, shown: Area(at(sheet, 1, 1), at(sheet, 30, 12)), by_rows: None }).unwrap();
    let chart = facts(&host, sheet).0[0].0.clone();
    run(ModelChange::PlaceObjects { sheet, places: vec![(chart.clone(), frame(5, 4))] }).unwrap();
    let dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    run(ModelChange::InsertDrawing { sheet, drawing: NewDrawing::Shape { geometry: "rect".into(), caption: "Rectangle".into() }, frame: frame(6, 7) }).unwrap();
    run(ModelChange::InsertDrawing { sheet, drawing: NewDrawing::Picture { data_url: dot.into(), description: None }, frame: frame(8, 7) }).unwrap();
    let source = facts(&host, sheet);
    let names: Vec<String> = [chart.clone()].into_iter().chain(source.1.iter().map(|drawing| drawing.0.clone())).collect();
    let cells = source.0[0].2;

    copy(1, &names).unwrap();
    // The number is this page's: another page has not copied anything.
    let paste = |copy, sheet: Sheet, to| ModelChange::PasteObjects { copy, sheet, at: to };
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    assert!(port(&host).commit(revised(1, stamp, paste(1, sheet, None))).is_err());
    run(paste(1, sheet, Some(at(sheet, 25, 3)))).unwrap();
    let pasted = facts(&host, sheet);
    assert_eq!((pasted.0.len(), pasted.1.len()), (2, 4));
    assert_eq!((pasted.0[1].1, pasted.1[2].1, pasted.1[3].1), ((25, 3, 0), (26, 6, 0), (28, 6, 0)));
    assert_eq!((pasted.0[1].2, pasted.1[2].2, pasted.1[3].2, pasted.1[3].3), (cells, source.1[0].2, source.1[1].2, source.1[1].3));
    let mut different: Vec<_> = pasted.0.iter().map(|chart| &chart.0).chain(pasted.1.iter().map(|drawing| &drawing.0)).collect();
    different.sort();
    different.dedup();
    assert_eq!(different.len(), 6);
    // One Undo takes the whole paste back.
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(facts(&host, sheet), source);

    // Without a cell each paste goes a little further, and the copy outlives its source.
    run(paste(1, sheet, None)).unwrap();
    run(paste(1, sheet, None)).unwrap();
    let steps: Vec<_> = facts(&host, sheet).0.iter().map(|chart| chart.1).collect();
    assert!(steps[0] < steps[1] && steps[1] < steps[2], "{steps:?}");
    run(ModelChange::DeleteObjects { sheet, names: names.clone() }).unwrap();
    run(paste(1, other, Some(at(other, 2, 2)))).unwrap();
    let elsewhere = facts(&host, other);
    assert_eq!((elsewhere.0.len(), elsewhere.1.len()), (1, 2));
    assert_eq!((elsewhere.0[0].1, elsewhere.0[0].2), ((2, 2, 0), cells));
    let one = facts(&host, sheet).1[0].0.clone();
    run(ModelChange::DuplicateObjects { sheet, names: vec![one] }).unwrap();
    assert_eq!(facts(&host, sheet).1.len(), 5);

    // Move Chart: to a sheet of its own, back with Undo, and to the other worksheet.
    let sheets = |host: &SkinHost| ask(&port(host), query::Summary).sheets.iter().map(|entry| (entry.name.clone(), entry.chart)).collect::<Vec<_>>();
    let before = (sheets(&host), facts(&host, sheet));
    let moved = before.1.0[0].0.clone();
    run(ModelChange::MoveChart { sheet, name: moved.clone(), to: ChartDestination::NewSheet("Chart1".into()) }).unwrap();
    assert_eq!(sheets(&host)[0], ("Chart1".to_owned(), true));
    assert_eq!((sheets(&host).len(), facts(&host, sheet).0.len()), (3, 1));
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!((sheets(&host), facts(&host, sheet)), before);
    assert!(run(ModelChange::MoveChart { sheet, name: moved.clone(), to: ChartDestination::NewSheet(before.0[1].0.clone()) }).is_err());
    run(ModelChange::MoveChart { sheet, name: moved.clone(), to: ChartDestination::Object(other) }).unwrap();
    assert_eq!((facts(&host, sheet).0.len(), facts(&host, other).0.len()), (1, 2));
    assert_eq!(facts(&host, other).0[1].2, cells);
    let left = facts(&host, sheet).0[0].0.clone();
    run(ModelChange::MoveChart { sheet, name: left, to: ChartDestination::NewSheet("Chart1".into()) }).unwrap();

    // F11 draws the current region of a cell on a chart sheet of its own.
    let held = (sheets(&host).len(), facts(&host, sheet));
    run(ModelChange::InsertChartSheet { selected: Area(at(sheet, 2, 1), at(sheet, 2, 1)), chart: ChartChoice::Column }).unwrap();
    let tabs = sheets(&host);
    assert_eq!((tabs.len(), tabs[1].clone()), (held.0 + 1, ("Chart2".to_owned(), true)));
    assert_eq!(facts(&host, sheet), held.1);

    // Move Chart on that chart sheet: a new name, and to the worksheet, which takes the chart sheet away; back with Undo.
    let own = ask(&port(&host), query::Summary).chart_sheet.expect("the chart sheet is active");
    let SourceRef::Object { name, .. } = read_objects(&port(&host), own).charts[0].source.clone() else { panic!("a chart is an object") };
    run(ModelChange::MoveChart { sheet: own, name: name.clone(), to: ChartDestination::NewSheet("Sales".into()) }).unwrap();
    assert_eq!(sheets(&host)[1], ("Sales".to_owned(), true));
    let on_sheet = held.1.0.len();
    run(ModelChange::MoveChart { sheet: own, name, to: ChartDestination::Object(sheet) }).unwrap();
    assert_eq!((sheets(&host).len(), facts(&host, sheet).0.len()), (held.0, on_sheet + 1));
    assert_eq!(ask(&port(&host), query::Summary).chart_sheet, None, "the worksheet with the chart is active");
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!((sheets(&host).len(), sheets(&host)[1].0.clone(), facts(&host, sheet)), (held.0 + 1, "Sales".to_owned(), held.1));

    let expected = (sheets(&host), facts(&host, sheet), facts(&host, other));
    let mut saved = Vec::new();
    host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let ids: Vec<_> = again.host().sheets().iter().map(|entry| Sheet::of(entry.id())).collect();
    let again = SkinHost::new(again);
    while again.advance() {}
    let numbered = |facts: (Vec<_>, Vec<_>)| {
        let (charts, drawings): (Vec<(String, (u32, u32, i64), Option<(Sheet, u32, u32)>)>, Vec<_>) = facts;
        (charts.into_iter().map(|(name, corner, cells)| (name, corner, cells.map(|(_, first, last)| (first, last)))).collect::<Vec<_>>(), drawings)
    };
    assert_eq!((sheets(&again), numbered(facts(&again, ids[2])), numbered(facts(&again, ids[3]))), (expected.0, numbered(expected.1), numbered(expected.2)));

    // The chart of a chart sheet in the file goes to the worksheet too, and the next save keeps it there.
    let SourceRef::Object { name, .. } = read_objects(&port(&again), ids[0]).charts[0].source.clone() else { panic!("a chart is an object") };
    let on_sheet = facts(&again, ids[2]).0.len();
    run_at(&again, &port(&again), ids[2], 990, ModelChange::MoveChart { sheet: ids[0], name, to: ChartDestination::Object(ids[2]) }).unwrap();
    let after = (sheets(&again), numbered(facts(&again, ids[2])));
    assert_eq!((after.0.len(), after.1.0.len()), (3, on_sheet + 1));
    let mut saved = Vec::new();
    again.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let last = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let ids: Vec<_> = last.host().sheets().iter().map(|entry| Sheet::of(entry.id())).collect();
    let last = SkinHost::new(last);
    while last.advance() {}
    assert_eq!((sheets(&last), numbered(facts(&last, ids[1]))), after);
}

fn run_at(host: &SkinHost, operator: &impl WorkbookPort, sheet: Sheet, number: u64, change: ModelChange) -> Result<(), Refusal> {
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let done = operator.commit(revised(number, stamp, change));
    while host.advance() {}
    done.map(|_| ())
}

/// Insert > Checkbox: the cell keeps an ordinary TRUE or FALSE, its format shows it as a checkbox, and the file has both.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__checkboxes_are_inserted_ticked_deleted_and_saved() {
    use calc_skin::CheckboxChange::{Insert, Tick, Untick};
    let (host, sheet) = workbook();
    let number = std::cell::Cell::new(0);
    let commit = |host: &SkinHost, change| {
        number.set(number.get() + 1);
        let operator = port(host);
        let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = operator.commit(revised(number.get(), stamp, change));
        while host.advance() {}
        done
    };
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let cells = |host: &SkinHost| {
        let shown = ask(&port(host), query::Cells { interest: Interest::Area(Area(at(11, 5), at(14, 5))) }).cells;
        shown.into_iter().map(|cell| (cell.at.2, cell.input, cell.mark.and_then(|mark| mark.checkbox))).collect::<Vec<_>>()
    };
    let boxes = Area(at(11, 5), at(14, 5));
    for (row, text) in [(12, "TRUE"), (13, "7")] {
        let Change::Model(typed) = enter(at(row, 5), text) else { unreachable!() };
        commit(&host, typed).unwrap();
    }
    commit(&host, ModelChange::Checkboxes { areas: vec![boxes], change: Insert }).unwrap();
    let row = |row, input: &str, checkbox| (row, input.to_owned(), checkbox);
    // A value that is neither TRUE nor FALSE stays and shows as it is.
    let inserted = [row(11, "FALSE", Some(false)), row(12, "TRUE", Some(true)), row(13, "7", None), row(14, "FALSE", Some(false))];
    assert_eq!(cells(&host), inserted);
    commit(&host, ModelChange::Checkboxes { areas: vec![boxes], change: Tick }).unwrap();
    assert_eq!(cells(&host), [row(11, "TRUE", Some(true)), row(12, "TRUE", Some(true)), row(13, "7", None), row(14, "TRUE", Some(true))]);
    port(&host).run(Operation::Undo).unwrap();
    assert_eq!(cells(&host), inserted);
    // Another format keeps the checkbox.
    commit(&host, ModelChange::FormatCells { areas: vec![boxes], format: Box::new(CellFormatting { bold: Some(true), ..Default::default() }) }).unwrap();
    assert_eq!(cells(&host), inserted);

    let reopen = |host: &SkinHost| {
        let mut bytes = Vec::new();
        host.save_as("Boxes.xlsx", calc_host::SpreadsheetFormat::Xlsx, |saved| { bytes = saved.to_vec(); Ok(()) }).unwrap();
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap())
    };
    let host = reopen(&host);
    assert_eq!(cells(&host), inserted);
    // The file's own bags serve another checkbox too, and a second save keeps one set of them.
    commit(&host, ModelChange::Checkboxes { areas: vec![Area(at(14, 6), at(14, 6))], change: Insert }).unwrap();
    let host = reopen(&host);
    let beside = ask(&port(&host), query::Cells { interest: Interest::Area(Area(at(14, 6), at(14, 6))) }).cells;
    assert_eq!(beside[0].mark.as_ref().unwrap().checkbox, Some(false));

    // Delete clears what is ticked; the next one takes the checkboxes away.
    let two = Area(at(11, 5), at(12, 5));
    commit(&host, ModelChange::ClearContents { areas: vec![two] }).unwrap();
    assert_eq!(cells(&host)[..2], [row(11, "FALSE", Some(false)), row(12, "FALSE", Some(false))]);
    commit(&host, ModelChange::ClearContents { areas: vec![two] }).unwrap();
    let left = |host: &SkinHost| cells(host).into_iter().filter(|(_, input, checkbox)| !input.is_empty() || checkbox.is_some()).collect::<Vec<_>>();
    assert_eq!(left(&host), inserted[2..]);
    let host = reopen(&host);
    assert_eq!(left(&host), inserted[2..]);
    // Where no cell has a checkbox there is nothing to tick.
    commit(&host, ModelChange::Checkboxes { areas: vec![two], change: Untick }).unwrap();
    assert_eq!(left(&host), inserted[2..]);
}

/// Review > Notes > Convert to Comments, for notes the file holds and one from this session.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_sei2d__notes_become_comments_and_stay_so_in_the_file() {
    let (host, sheet) = workbook();
    let change = |host: &SkinHost, id, change| {
        let operator = port(host);
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(revised(id, stamp, change))
    };
    let note = |column, author: &str, text: &str| ModelChange::ReviewCell {
        at: Key(sheet.0, sheet.1, 2, column),
        change: ReviewChange::NewNote { author: author.into(), text: text.into(), shown: false },
    };
    let reopen = |host: &SkinHost| {
        let mut bytes = Vec::new();
        host.save_as("Notes.xlsx", calc_host::SpreadsheetFormat::Xlsx, |saved| { bytes = saved.to_vec(); Ok(()) }).unwrap();
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap())
    };
    let shown = |host: &SkinHost| (2..5).map(|column| {
        let at = Key(sheet.0, sheet.1, 2, column);
        let review = ask(&port(host), query::Cells { interest: Interest::Area(Area(at, at)) }).cells.into_iter().next()?.review?;
        Some((review.threaded, review.messages.iter().map(|message| (message.author.clone(), message.text.clone())).collect::<Vec<_>>()))
    }).collect::<Vec<_>>();
    assert!(matches!(change(&host, 1, ModelChange::ConvertNotes { sheet }), Err(Refusal::Excel { .. })));
    change(&host, 2, note(2, "Lee", "First")).unwrap();
    change(&host, 3, note(3, "Ann", "Second")).unwrap();
    let host = reopen(&host);
    change(&host, 1, note(4, "Lee", "Third")).unwrap();
    let as_notes = shown(&host);
    let said = |threaded, author: &str, text: &str| Some((threaded, vec![(author.to_owned(), text.to_owned())]));
    assert_eq!(as_notes, [said(false, "Lee", "First"), said(false, "Ann", "Second"), said(false, "Lee", "Third")]);
    change(&host, 2, ModelChange::ConvertNotes { sheet }).unwrap();
    let as_comments = [said(true, "Lee", "First"), said(true, "Ann", "Second"), said(true, "Lee", "Third")];
    assert_eq!(shown(&host), as_comments);
    port(&host).run(Operation::Undo).unwrap();
    assert_eq!(shown(&host), as_notes);
    port(&host).run(Operation::Redo).unwrap();
    let host = reopen(&host);
    assert_eq!(shown(&host), as_comments);
    // A comment takes a reply, which a note does not.
    let reply = ReviewChange::Comment { author: "Ann".into(), text: "Yes".into(), timestamp: "2026-12-23T10:00:00.00".into(), reply: true };
    change(&host, 1, ModelChange::ReviewCell { at: Key(sheet.0, sheet.1, 2, 2), change: reply }).unwrap();
    assert_eq!(shown(&host)[0].as_ref().unwrap().1.len(), 2);
}

/// RATE and HOUR are also functions: a formula that comes in the same batch as a name of that spelling reads
/// the name, in any order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_62ywo_a_formula_reads_a_name_that_its_own_batch_defines() {
    let mut wrong = Vec::new();
    for turned in [false, true] {
        let (host, sheet) = workbook();
        let connection = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
        });
        let commit = |id, changes| {
            let mut change = batch(id, changes);
            change.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
            connection.commit(change).unwrap();
            while host.advance() {}
        };
        let mut check = |when: &str, wanted: &[(u32, u32, &str)]| {
            for (row, column, want) in wanted {
                let value = shown_text(&connection, at(*row, *column));
                if value != *want {
                    wrong.push(format!("turned {turned}, {when}, row {row} column {column}: {value}, not {want}"));
                }
            }
        };
        let mut changes = vec![
            enter(at(1, 1), "40"), define("Rate", "=0.25"), define("Hour", "={1;2}"),
            enter(at(1, 3), "=Rate*A1"), enter(at(2, 3), "=SUM(Rate,1)"), enter(at(1, 4), "=Hour*A1"), enter(at(3, 3), "=Rate"),
        ];
        if turned {
            changes.reverse();
        }
        commit(1, changes);
        check("entered", &[(1, 3, "10"), (2, 3, "1.25"), (1, 4, "40"), (2, 4, "80"), (3, 3, "0.25")]);
        commit(2, vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::SetFormula { name: "Rate".into(), formula: "=0.5".into(), comment: None },
        })]);
        check("changed", &[(1, 3, "20"), (2, 3, "1.5"), (3, 3, "0.5")]);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// With Excel's choice off a table takes in nothing by itself, however it is entered; the choice is the application's.
#[test]
/// Native-only: opens a workbook file.
fn dc_p1ef1_14__a_table_stays_as_it_is_when_the_person_wants_it() {
    let host = SkinHost::new(
        HostSession::open(Arc::new(MemorySource::new(include_bytes!("fixtures/jobs-list.xlsx").to_vec())), &OpenPolicy::default(), HostOptions::default()).unwrap(),
    );
    let port = port(&host);
    let sheet = ask(&port, query::Summary).sheets[0].sheet;
    let commit = |id: u64, column, row, text: &str| {
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(ModelChange::Enter { at: Key(sheet.0, sheet.1, row, column), text: text.into(), over: false })]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
        host.with_session(SelectionCause::Open, |session| {
            let area = session.host().model().definitions().tables()[0].area;
            (area.last().row(), area.last().column())
        })
    };
    let typing = |grow, fill| calc_skin::TableTyping { grow, fill };
    assert_eq!(ask(&port, query::Summary).table_typing, Some(typing(true, true)));
    let before = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    assert_eq!(port.run(Operation::SetTableTyping(typing(false, true))).unwrap(), before);
    assert_eq!(ask(&port, query::Summary).table_typing, Some(typing(false, true)));
    assert_eq!(commit(1, 1, 13, "Harbour wall"), (12, 8));
    port.run(Operation::SetTableTyping(typing(true, true))).unwrap();
    assert_eq!(commit(2, 2, 13, "Marine Works"), (12, 8), "a cell beside a filled one");
    assert_eq!(commit(3, 9, 5, "new"), (12, 9));
}

/// The jobs list, a table in A4:H12 with a calculated column F, a list rule on C5:C12 and conditional formats on C5:C40,
/// and what each change makes of it as in Excel 16.0.20625 (24 December 2026).
#[test]
/// Native-only: opens a workbook file.
fn dc_38964__a_table_takes_in_the_row_typed_under_it_and_rows_inserted_with_its_rules() {
    let open = |bytes: Vec<u8>| {
        let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap())
    };
    let jobs = || open(include_bytes!("fixtures/jobs-list.xlsx").to_vec());
    let commit = |host: &SkinHost, id: u64, change: ModelChange| {
        let port = port(host);
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(change)]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
    };
    let sheet = ask(&port(&jobs()), query::Summary).sheets[0].sheet;
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let enter = |row, column, text: &str| ModelChange::Enter { at: at(row, column), text: text.into(), over: false };
    let shift = |top, bottom, shift| ModelChange::ShiftTable { selected: Area(at(top, 1), at(bottom, 1)), shift };
    let text = |host: &SkinHost, row, column| {
        let cells = ask(&port(host), query::Cells { interest: Interest::Area(Area(at(row, column), at(row, column))) }).cells;
        cells.first().map(|cell| cell.text.clone()).unwrap_or_default()
    };
    // The table's last row and the areas of its list rule and of each conditional format.
    type Areas = Vec<(u32, u32, u32, u32)>;
    let held = |host: &SkinHost| -> (u32, Areas, Areas) {
        host.with_session(SelectionCause::Open, |session| {
            let definitions = session.host().model().definitions();
            let conditional: std::collections::BTreeSet<Vec<_>> = definitions.all_conditional_rules().flat_map(|(_, rules)| rules).map(|rule| {
                rule.areas.iter().map(|area| (area.first().row(), area.first().column(), area.last().row(), area.last().column())).collect()
            }).collect();
            assert_eq!(conditional.len(), 1);
            let lists = definitions.all_validations().flat_map(|(_, rules)| rules).flat_map(|rule| rule.areas.clone()).collect();
            (definitions.tables()[0].area.last().row(), lists, conditional.into_iter().next().unwrap())
        })
    };
    let saved = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let reads = |last, list, conditional| (last, vec![(5, 3, list, 3)], vec![(5, 3, conditional, 3)]);

    // Typing: the row joins, with the formula and the list rule. The conditional formats already cover it.
    let host = jobs();
    commit(&host, 1, enter(13, 1, "Harbour wall"));
    assert_eq!(held(&host), reads(13, 13, 40));
    assert_eq!([text(&host, 13, 1), text(&host, 13, 6)], ["Harbour wall", "0"]);
    commit(&host, 2, enter(14, 2, "Marine Works"));
    assert_eq!(held(&host), reads(14, 14, 40));
    assert_eq!(held(&open(saved(&host))), reads(14, 14, 40));
    // The first undo takes the table's new row back and keeps what was typed.
    port(&host).run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!((held(&host), text(&host, 14, 2)), (reads(13, 13, 40), "Marine Works".into()));
    // A cell that held something, and a cell apart from the table, leave it as it is.
    commit(&host, 3, enter(14, 2, "Van Wyk"));
    commit(&host, 4, enter(16, 1, "Total"));
    assert_eq!(held(&host).0, 13);

    // A new row and what it holds are one change and one step back. Nothing else may come with the table's change.
    let resize = ModelChange::ChangeTable { at: at(4, 1), change: calc_skin::TableEdit::Resize(Area(at(4, 1), at(13, 8))) };
    for (first, conditional) in [(resize, 40), (shift(12, 12, TableShift::RowBelow), 41)] {
        let host = jobs();
        let send = |id: u64, changes: Vec<ModelChange>| {
            let port = port(&host);
            let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            let mut request = batch(id, changes.into_iter().map(Change::Model).collect());
            (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
            let done = port.commit(request);
            while host.advance() {}
            done
        };
        send(1, vec![first.clone(), enter(13, 1, "Harbour wall"), enter(13, 2, "Van Wyk")]).unwrap();
        assert_eq!(held(&host), reads(13, 13, conditional));
        assert_eq!([1, 2, 6].map(|column| text(&host, 13, column)), ["Harbour wall", "Van Wyk", "0"]);
        assert_eq!(held(&open(saved(&host))), reads(13, 13, conditional));
        port(&host).run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!((held(&host).0, text(&host, 13, 1)), (12, String::new()));
        assert!(send(2, vec![enter(13, 1, "Harbour wall"), first.clone()]).is_err());
        assert!(send(3, vec![first.clone(), first]).is_err());
    }

    // Rows inserted and deleted take the rules along.
    for (top, bottom, how, expected, cell, shown) in [
        (12, 12, TableShift::RowBelow, reads(13, 13, 41), (13, 6), "0"),
        (6, 7, TableShift::RowsAbove, reads(14, 14, 42), (8, 1), "Mill roof"),
        (5, 5, TableShift::RowsAbove, reads(13, 13, 41), (6, 1), "Harbour gate"),
        (6, 7, TableShift::DeleteRows, reads(10, 10, 38), (6, 1), "School fence"),
    ] {
        let host = jobs();
        commit(&host, 1, shift(top, bottom, how));
        assert_eq!((held(&host), text(&host, cell.0, cell.1)), (expected.clone(), shown.to_owned()), "{how:?}");
        assert_eq!(held(&open(saved(&host))), expected, "{how:?}");
    }
    // A new last row has the number formats of the one above it.
    let host = jobs();
    commit(&host, 1, shift(12, 12, TableShift::RowBelow));
    commit(&host, 2, enter(13, 4, "20000"));
    assert_eq!(text(&host, 13, 4), "20,000");

    // A rule that is wider than the table: its cells beside the table stay, and a formula beside it follows its cell.
    let host = jobs();
    let custom = |areas: Vec<(u32, u32, u32, u32)>, formula: &str| calc_doc_model::Validation {
        authored_copy: true, source: None, areas, kind: "custom".into(), operator: "between".into(), allow_blank: true, show_input: true,
        show_error: true, in_cell_dropdown: true, error_style: "stop".into(), error_title: None, error: None, prompt_title: None, prompt: None, ime_mode: None,
        formula1: Some(formula.into()), formula2: None,
    };
    host.with_session(SelectionCause::Open, |session| {
        let id = session.host().sheets()[0].id();
        let rules = vec![custom(vec![(5, 1, 40, 10)], "$D5>0"), custom(vec![(9, 12, 9, 12)], "D9>0"), custom(vec![(20, 5, 21, 12)], "$A20=1")];
        let receipt = session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Validations { sheet: id, rules }] });
        assert!(receipt.accepted(), "{receipt:?}");
    });
    commit(&host, 1, shift(8, 8, TableShift::RowsAbove));
    let rules: Vec<_> = host.with_session(SelectionCause::Open, |session| {
        let definitions = session.host().model().definitions();
        definitions.all_validations().flat_map(|(_, rules)| rules).map(|rule| (rule.areas.clone(), rule.formula1.clone().unwrap())).collect()
    });
    assert_eq!(rules, [
        (vec![(5, 1, 7, 10), (8, 1, 41, 8)], "$D5>0".to_owned()),
        (vec![(8, 9, 40, 10)], "$D9>0".to_owned()),
        (vec![(9, 12, 9, 12)], "D10>0".to_owned()),
        (vec![(21, 5, 22, 8)], "$A21=1".to_owned()),
        (vec![(20, 9, 21, 12)], "$A21=1".to_owned()),
    ]);

    // Whole merged areas and a second table under the table give way. A table that reaches past it does not.
    for (columns, given) in [(8, true), (10, false)] {
        let host = jobs();
        host.with_session(SelectionCause::Open, |session| {
            let id = session.host().sheets()[0].id();
            let area = |top, left, bottom, right| calc_host::value::GridArea::new(
                calc_host::value::CellKey::new(id, top, left).unwrap(), calc_host::value::CellKey::new(id, bottom, right).unwrap()).unwrap();
            let receipt = session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::Merges { sheet: id, areas: vec![area(13, 1, 13, 3), area(1, 1, 1, 2)] }] });
            assert!(receipt.accepted(), "{receipt:?}");
            let revision = session.host().revision().get();
            let change = calc_host::TableChange::Create { area: area(16, 1, 18, columns), name: "Below".into() };
            let receipt = session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Table { revision, change }));
            assert!(receipt.accepted(), "{receipt:?}");
        });
        let connection = port(&host);
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(1, vec![Change::Model(shift(12, 12, TableShift::RowBelow))]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        let answer = connection.commit(request);
        while host.advance() {}
        let tops = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
            let merged: Vec<_> = session.host().merged_areas(session.host().sheets()[0].id()).iter().map(|area| area.first().row()).collect();
            let mut tables: Vec<_> = session.host().model().definitions().tables().iter().map(|table| (table.area.first().row(), table.area.last().row())).collect();
            tables.sort();
            (merged, tables)
        });
        if given {
            answer.unwrap();
            let moved = (vec![14, 1], vec![(4, 13), (17, 19)]);
            assert_eq!((tops(&host), tops(&open(saved(&host)))), (moved.clone(), moved));
        } else {
            assert!(format!("{answer:?}").contains("it would move cells in a table on your worksheet"), "{answer:?}");
            assert_eq!(tops(&host), (vec![13, 1], vec![(4, 12), (16, 18)]));
        }
    }
}

/// What is typed in the header and total rows of the jobs list changes the table.
#[test]
/// Native-only: opens a workbook file.
fn dc_p1ef1__a_table_follows_what_is_typed_in_its_header_and_total_rows() {
    let open = |bytes: Vec<u8>| {
        let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap())
    };
    let host = open(include_bytes!("fixtures/jobs-list.xlsx").to_vec());
    let send = |host: &SkinHost, id: u64, change: ModelChange| {
        let port = port(host);
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(change)]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        let answer = port.commit(request);
        while host.advance() {}
        answer
    };
    let sheet = ask(&port(&host), query::Summary).sheets[0].sheet;
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let enter = |row, column, text: &str| ModelChange::Enter { at: key(row, column), text: text.into(), over: false };
    let clear = |row, column| ModelChange::ClearContents { areas: vec![Area(key(row, column), key(row, column))] };
    let text = |host: &SkinHost, row, column| {
        let cells = ask(&port(host), query::Cells { interest: Interest::Area(Area(key(row, column), key(row, column))) }).cells;
        cells.first().map(|cell| cell.text.clone()).unwrap_or_default()
    };
    let table = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| session.host().model().definitions().tables()[0].clone());
    let formula = |host: &SkinHost, row, column| host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
        match session.host().model().cell(at) {
            Some(calc_host::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
            other => panic!("{other:?}"),
        }
    });
    let saved = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });

    // A header renames its column, and the formulas that name it follow. A name another column has gets a number.
    send(&host, 1, enter(4, 4, "Amount")).unwrap();
    assert_eq!((table(&host).columns[3].as_str(), text(&host, 4, 4).as_str()), ("Amount", "Amount"));
    assert!(formula(&host, 5, 6).contains("[Amount]"), "{}", formula(&host, 5, 6));
    send(&host, 2, enter(4, 3, "Job")).unwrap();
    assert_eq!((table(&host).columns[2].as_str(), text(&host, 4, 3).as_str()), ("Job2", "Job2"));
    send(&host, 3, clear(4, 3)).unwrap();
    assert_eq!((table(&host).columns[2].as_str(), text(&host, 4, 3).as_str()), ("Column1", "Column1"));
    // The same name again changes nothing, and is no step to undo.
    send(&host, 4, enter(4, 3, "Column1")).unwrap();
    assert_eq!(table(&host).columns[2], "Column1");
    host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    assert_eq!((table(&host).columns[2].as_str(), text(&host, 4, 3).as_str()), ("Job2", "Job2"));

    // The total row takes a text, one of its functions however it is written, and nothing.
    send(&host, 5, ModelChange::ChangeTable { at: key(5, 1), change: calc_skin::TableEdit::Set { option: calc_skin::TableOption::TotalRow, on: true } }).unwrap();
    let total = |host: &SkinHost, index: usize| { let table = table(host); (table.totals_functions[index].clone(), table.totals_labels[index].clone()) };
    send(&host, 6, enter(13, 2, "All customers")).unwrap();
    assert_eq!((total(&host, 1), text(&host, 13, 2)), ((None, Some("All customers".into())), "All customers".into()));
    for (id, typed, function) in [(7, "=SUBTOTAL(109,[Amount])", "sum"), (8, "=subtotal(104, Jobs[Amount])", "max")] {
        send(&host, id, enter(13, 4, typed)).unwrap();
        assert_eq!(total(&host, 3), (Some(function.into()), None), "{typed}");
        assert!(formula(&host, 13, 4).contains("Jobs[Amount]"));
    }
    let shown = text(&host, 13, 4);
    let again = open(saved(&host));
    assert_eq!((text(&again, 13, 4), text(&again, 13, 2), text(&again, 4, 4)), (shown, "All customers".into(), "Amount".into()));
    send(&host, 9, clear(13, 4)).unwrap();
    assert_eq!((total(&host, 3), text(&host, 13, 4)), ((None, None), String::new()));
    // A formula of its own and a number, as Excel 16.0.20625 keeps them (24 December 2026).
    let part = |host: &SkinHost| {
        let package = calc_doc::open(Arc::new(calc_doc::MemorySource::new(saved(host))), &calc_doc::OpenPolicy::default()).unwrap();
        String::from_utf8(package.package().read_part(&table(host).part).unwrap()).unwrap()
    };
    send(&host, 10, enter(13, 4, "5")).unwrap();
    assert_eq!((total(&host, 3), text(&host, 13, 4).as_str()), ((None, Some("5".into())), "5"));
    assert!(part(&host).contains("totalsRowLabel=\"5\""));
    send(&host, 10, enter(13, 4, "=SUM(D5:D12)")).unwrap();
    let sum = text(&host, 13, 4);
    assert!(part(&host).contains(">SUM(D5:D12)</totalsRowFormula>"), "{}", part(&host));
    send(&host, 10, enter(13, 4, "=MAX([Amount])/2")).unwrap();
    assert_eq!((total(&host, 3), formula(&host, 13, 4).as_str()), ((Some("custom".into()), None), "MAX(Jobs[Amount])/2"));
    let half = text(&host, 13, 4);
    let again = open(saved(&host));
    for host in [&host, &again] {
        // It lives through a new name of its column, a row more, and the total row off and on again.
        send(host, 10, enter(4, 4, "Worth")).unwrap();
        send(host, 10, ModelChange::ShiftTable { selected: Area(key(7, 1), key(7, 1)), shift: TableShift::RowsAbove }).unwrap();
        let row = |on| ModelChange::ChangeTable { at: key(5, 1), change: calc_skin::TableEdit::Set { option: calc_skin::TableOption::TotalRow, on } };
        send(host, 10, row(false)).unwrap();
        assert_eq!(text(host, 14, 4), "");
        assert!(part(host).contains(">MAX(Jobs[Worth])/2</totalsRowFormula>"), "{}", part(host));
        send(host, 10, row(true)).unwrap();
        assert_eq!((formula(host, 14, 4).as_str(), text(host, 14, 4)), ("MAX(Jobs[Worth])/2", half.clone()));
        // References to cells follow the row too, in the cell and in the file.
        send(host, 10, enter(14, 4, "=SUM(D5:D13)")).unwrap();
        assert_eq!(text(host, 14, 4), sum);
        send(host, 10, ModelChange::ShiftTable { selected: Area(key(7, 1), key(7, 1)), shift: TableShift::RowsAbove }).unwrap();
        assert_eq!(formula(host, 15, 4), "SUM(D5:D14)");
        assert!(part(host).contains(">SUM(D5:D14)</totalsRowFormula>"), "{}", part(host));
        for _ in 0..6 {
            host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
        }
        assert_eq!((formula(host, 13, 4).as_str(), text(host, 4, 4).as_str()), ("MAX(Jobs[Amount])/2", "Amount"));
    }
    send(&host, 10, clear(13, 4)).unwrap();
    assert!(!part(&host).contains("totalsRowFormula"));
    // A header that is no text gets what the cell would have shown, and a formula's is 0, as Excel makes it.
    for (typed, name) in [("5%", "5%"), ("1,000", "1,000"), ("24 Dec 2026", "24-Dec-26"), ("=1+1", "0"), ("=A5", "0"), ("true", "TRUE")] {
        let fresh = open(include_bytes!("fixtures/jobs-list.xlsx").to_vec());
        send(&fresh, 1, enter(4, 3, typed)).unwrap();
        assert_eq!((table(&fresh).columns[2].as_str(), text(&fresh, 4, 3).as_str()), (name, name), "{typed}");
    }

    // A formula fills an empty column, from whichever row it is typed in, and one undo takes back the fill alone.
    let undo = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    let column = |host: &SkinHost, column| (5..=12).map(|row| text(host, row, column)).collect::<Vec<_>>();
    send(&host, 11, ModelChange::ClearContents { areas: vec![Area(key(5, 8), key(12, 8))] }).unwrap();
    send(&host, 12, enter(7, 8, "=ROW()*2+D7*0")).unwrap();
    let filled: Vec<_> = (5..=12).map(|row| (row * 2).to_string()).collect();
    assert_eq!((column(&host, 8), formula(&host, 12, 8)), (filled.clone(), "ROW()*2+D12*0".into()));
    assert!(table(&host).column_formulas[7].is_some());
    undo(&host);
    assert_eq!((text(&host, 7, 8), text(&host, 8, 8), table(&host).column_formulas[7].clone()), ("14".into(), String::new(), None));
    undo(&host);
    assert_eq!(column(&host, 8), vec![String::new(); 8]);
    // Over the column's formula it changes them all, and a new row has it.
    send(&host, 13, enter(5, 8, "=ROW()*2")).unwrap();
    send(&host, 14, enter(9, 8, "=ROW()*3")).unwrap();
    assert_eq!(column(&host, 8), (5..=12).map(|row| (row * 3).to_string()).collect::<Vec<_>>());
    assert_eq!(column(&open(saved(&host)), 8), column(&host, 8));
    // One cell that differs keeps the next formula to itself.
    send(&host, 15, enter(6, 8, "x")).unwrap();
    send(&host, 16, enter(9, 8, "=ROW()*4")).unwrap();
    assert_eq!((text(&host, 9, 8), text(&host, 10, 8), text(&host, 6, 8)), ("36".into(), "30".into(), "x".into()));
}

/// Several headers or total cells changed at once, by Delete or a paste. Excel 16.0.20625 (24 December 2026): `x, y`
/// copied to two headers renames both columns; copied downwards it renames one, and the cell under it holds `y`.
#[test]
/// Native-only: opens a workbook file.
fn dc_p1ef1__a_table_follows_a_paste_or_delete_over_several_of_its_edge_cells() {
    let open = |bytes: Vec<u8>| {
        let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap())
    };
    let jobs = || open(include_bytes!("fixtures/jobs-list.xlsx").to_vec());
    let send = |host: &SkinHost, id: u64, changes: Vec<ModelChange>| {
        let port = port(host);
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, changes.into_iter().map(Change::Model).collect());
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
    };
    let sheet = ask(&port(&jobs()), query::Summary).sheets[0].sheet;
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |top, left, bottom, right| Area(key(top, left), key(bottom, right));
    let text = |host: &SkinHost, row, column| {
        let cells = ask(&port(host), query::Cells { interest: Interest::Area(area(row, column, row, column)) }).cells;
        cells.first().map(|cell| cell.text.clone()).unwrap_or_default()
    };
    let table = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| session.host().model().definitions().tables()[0].clone());
    let columns = |host: &SkinHost| table(host).columns.clone();
    let headers = |host: &SkinHost| (1..=8).map(|column| text(host, 4, column)).collect::<Vec<_>>();
    let formula = |host: &SkinHost, row, column| host.with_session(SelectionCause::Open, |session| {
        let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
        match session.host().model().cell(at) {
            Some(calc_host::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
            other => panic!("{other:?}"),
        }
    });
    let undo = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    let reopened = |host: &SkinHost| open(host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    }));
    let pasted = |row, column, text: &str| ModelChange::PasteText { at: key(row, column), text: text.into() };
    let copied = |host: &SkinHost, id, from: Area, to: Area, part| {
        let port = port(host);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: id, from }).unwrap();
        let contents = PasteContents::Special { part, transpose: false, skip_blanks: false, arithmetic: None };
        send(host, id, vec![ModelChange::PasteCopied { copy: id, to, contents }]);
    };
    let original = columns(&jobs());

    // From another program, one text a cell; from the sheet itself; and downwards.
    for inside in [false, true] {
        let host = jobs();
        if inside {
            send(&host, 1, vec![pasted(20, 11, "x"), pasted(20, 12, "y"), pasted(21, 11, "x"), pasted(22, 11, "y")]);
            copied(&host, 2, area(20, 11, 20, 12), area(4, 3, 4, 3), PastePart::All);
        } else {
            send(&host, 2, vec![pasted(4, 3, "x"), pasted(4, 4, "y")]);
        }
        assert_eq!((columns(&host)[2..4].to_vec(), headers(&host)), (vec!["x".to_owned(), "y".to_owned()], columns(&host)));
        assert_eq!(formula(&host, 5, 6), "Jobs[[#This Row],[y]]*Jobs[[#This Row],[Chance]]");
        assert_eq!(table(&host).column_formulas[5].as_deref(), Some("Jobs[[#This Row],[y]]*Jobs[[#This Row],[Chance]]"));
        assert_eq!(columns(&reopened(&host)), columns(&host));
        undo(&host);
        assert_eq!((columns(&host), headers(&host)), (original.clone(), original.clone()));
        if inside {
            copied(&host, 3, area(21, 11, 22, 11), area(4, 3, 4, 3), PastePart::Values);
        } else {
            send(&host, 3, vec![pasted(4, 3, "x"), pasted(5, 3, "y")]);
        }
        assert_eq!((columns(&host)[2].as_str(), text(&host, 5, 3).as_str(), columns(&host)[3].as_str()), ("x", "y", "Value"));
    }

    // Two names that change places take their formulas with them, and what repeats gets a number.
    let host = jobs();
    send(&host, 1, vec![pasted(4, 4, "Chance"), pasted(4, 5, "Value"), pasted(6, 5, "0.5")]);
    assert_eq!(columns(&host)[3..5], ["Chance".to_owned(), "Value".to_owned()]);
    assert_eq!(formula(&host, 6, 6), "Jobs[[#This Row],[Chance]]*Jobs[[#This Row],[Value]]");
    send(&host, 2, vec![pasted(4, 1, "Job"), pasted(4, 2, "job"), pasted(4, 3, "5%")]);
    assert_eq!(columns(&host)[..3], ["Job".to_owned(), "job2".to_owned(), "5%".to_owned()]);

    // Delete over headers and cells: the columns get names of their own, and the formulas that remain follow.
    let host = jobs();
    send(&host, 1, vec![ModelChange::ClearContents { areas: vec![area(3, 3, 5, 4)] }]);
    assert_eq!(columns(&host)[2..4], ["Column1".to_owned(), "Column2".to_owned()]);
    assert_eq!((headers(&host), text(&host, 5, 3)), (columns(&host), String::new()));
    assert_eq!(formula(&host, 6, 6), "Jobs[[#This Row],[Column2]]*Jobs[[#This Row],[Chance]]");
    undo(&host);
    assert_eq!(headers(&host), original);

    // The total row: texts, numbers and calculations pasted together, and all emptied together.
    send(&host, 2, vec![ModelChange::ChangeTable { at: key(5, 1), change: calc_skin::TableEdit::Set { option: calc_skin::TableOption::TotalRow, on: true } }]);
    send(&host, 3, vec![pasted(13, 2, "All"), pasted(13, 3, "5"), pasted(13, 4, "=SUBTOTAL(109,[Value])"), pasted(13, 5, "=MAX([Chance])/2")]);
    let totals = |host: &SkinHost| { let table = table(host); (table.totals_functions[1..5].to_vec(), table.totals_labels[1..5].to_vec()) };
    let some = |text: &str| Some(text.to_owned());
    let expected = (vec![None, None, some("sum"), some("custom")], vec![some("All"), some("5"), None, None]);
    assert_eq!((totals(&host), totals(&reopened(&host))), (expected.clone(), expected));
    assert_eq!(formula(&host, 13, 5), "MAX(Jobs[Chance])/2");
    // What the arrow of a total cell offers, and the function that the cell has.
    let choices = |row, column| ask(&port(&host), query::ColumnEntries { at: key(row, column), use_validation: true });
    let functions = choices(13, 4).totals.unwrap();
    let names: Vec<_> = functions.functions.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["None", "Average", "Count", "Count Numbers", "Max", "Min", "Sum", "StdDev", "Var"]);
    assert_eq!((functions.chosen, functions.functions[0].1.as_str(), functions.functions[6].1.as_str()), (Some(6), "", "=SUBTOTAL(109,Jobs[Value])"));
    assert_eq!((choices(13, 2).totals.unwrap().chosen, choices(13, 1).totals.unwrap().chosen), (None, None));
    assert!(choices(12, 4).totals.is_none());
    let geometry = ask(&port(&host), query::Geometry { sheet });
    assert!(geometry.entry_lists.contains(&area(13, 1, 13, 8)), "{:?}", geometry.entry_lists);
    // A header and the total that names it, in one paste.
    send(&host, 4, vec![pasted(4, 4, "Worth"), pasted(13, 2, "Everyone")]);
    assert_eq!((formula(&host, 13, 4).as_str(), totals(&host).1[0].clone()), ("SUBTOTAL(109,Jobs[Worth])", some("Everyone")));
    send(&host, 5, vec![ModelChange::ClearContents { areas: vec![area(13, 1, 13, 8)] }]);
    assert_eq!(totals(&host), (vec![None; 4], vec![None; 4]));
    assert_eq!(text(&host, 13, 4), "");
}

/// What is pasted into empty cells right under or beside a table joins it, when it reaches past no other side.
#[test]
/// Native-only: opens a workbook file.
fn dc_p1ef1_5__a_table_takes_in_the_rows_and_columns_pasted_beside_it() {
    let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
    let source = || Arc::new(MemorySource::new(include_bytes!("fixtures/jobs-list.xlsx").to_vec()));
    let jobs = || SkinHost::new(HostSession::open(source(), &OpenPolicy::default(), options.clone()).unwrap());
    let send = |host: &SkinHost, id: u64, changes: Vec<ModelChange>| {
        let port = port(host);
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, changes.into_iter().map(Change::Model).collect());
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
    };
    let sheet = ask(&port(&jobs()), query::Summary).sheets[0].sheet;
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |top, left, bottom, right| Area(key(top, left), key(bottom, right));
    let text = |host: &SkinHost, row, column| {
        let cells = ask(&port(host), query::Cells { interest: Interest::Area(area(row, column, row, column)) }).cells;
        cells.first().map(|cell| cell.text.clone()).unwrap_or_default()
    };
    let end = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let last = session.host().model().definitions().tables()[0].area.last();
        (last.row(), last.column())
    });
    let undo = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    let pasted = |row, column, text: &str| ModelChange::PasteText { at: key(row, column), text: text.into() };
    let copied = |host: &SkinHost, id, from: Area, to: Area, part, transpose| {
        let port = port(host);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: id, from }).unwrap();
        let contents = PasteContents::Special { part, transpose, skip_blanks: false, arithmetic: None };
        send(host, id, vec![ModelChange::PasteCopied { copy: id, to, contents }]);
    };
    assert_eq!(end(&jobs()), (12, 8));

    // Texts of another program, three rows of two cells. The calculated column has its formula in each new row.
    let host = jobs();
    send(&host, 1, (13..16).flat_map(|row| [pasted(row, 1, "New"), pasted(row, 2, "Van Wyk")]).collect());
    assert_eq!((end(&host), text(&host, 15, 1), text(&host, 15, 6)), ((15, 8), "New".into(), "0".into()));
    undo(&host);
    assert_eq!((end(&host), text(&host, 15, 1), text(&host, 15, 6)), ((12, 8), "New".into(), String::new()));
    undo(&host);
    assert_eq!(text(&host, 15, 1), "");

    // Cells of the sheet, also turned, past the table's last column, and with formats alone.
    for (part, transpose, from, to, expected) in [
        (PastePart::All, false, area(5, 1, 6, 8), area(13, 1, 13, 1), (14, 8)),
        (PastePart::Values, false, area(5, 1, 6, 5), area(13, 4, 13, 4), (14, 8)),
        (PastePart::Values, false, area(5, 1, 6, 6), area(13, 4, 13, 4), (12, 8)),
        (PastePart::All, true, area(20, 11, 20, 13), area(13, 1, 13, 1), (15, 8)),
        (PastePart::Formats, false, area(5, 1, 6, 8), area(13, 1, 13, 1), (12, 8)),
        (PastePart::Values, false, area(5, 1, 6, 2), area(14, 1, 14, 1), (12, 8)),
        (PastePart::Values, false, area(5, 1, 6, 2), area(5, 9, 5, 9), (12, 10)),
    ] {
        let host = jobs();
        send(&host, 1, (11..14).map(|column| pasted(20, column, "x")).collect());
        copied(&host, 2, from, to, part, transpose);
        assert_eq!(end(&host), expected, "{part:?} {from:?} {to:?}");
    }

    // Columns: the pasted headers name them, and a column without one gets a name.
    let host = jobs();
    send(&host, 1, vec![pasted(4, 9, "Phone"), pasted(5, 9, "1"), pasted(4, 10, ""), pasted(5, 10, "2"), pasted(5, 11, "3")]);
    assert_eq!((end(&host), text(&host, 4, 9)), ((12, 11), "Phone".to_owned()));
    let names = [text(&host, 4, 10), text(&host, 4, 11)];
    assert_eq!(names, ["Column1", "Column2"]);

    // Another cell in the new rows keeps the table as it is, and so does a paste over cells that held something.
    let host = jobs();
    send(&host, 1, vec![pasted(20, 3, "mine"), pasted(14, 5, "mine")]);
    send(&host, 2, vec![pasted(13, 1, "a"), pasted(14, 1, "b")]);
    assert_eq!(end(&host), (12, 8));
}

/// A paste that starts in a table and passes its last row never writes over the cells below it: they go down, or the
/// paste is refused with nothing changed. A paste of formats alone moves and takes in nothing, and the total row gives
/// way to one over it also when tables don't grow by themselves.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_paste_past_the_end_of_a_table_loses_no_cell() {
    use calc_skin::{TableEdit, TableOption};
    // What is special, where the three copied cells go, and the table's end and column A from row 2 after it.
    for (special, to, expected) in [
        ("", 3, Some((5, "x 100 200 300 mine"))),
        ("edge", 3, None),
        // The filter hides row 2, so Copy leaves E2 out, though it isn't in the list (Excel 16.0.20729, engine cases
        // ms-pastegrid-*).
        ("filtered", 3, Some((4, "x 100 300 mine "))),
        ("empty", 2, Some((4, "100 200 300 mine "))),
        ("formats", 3, Some((3, "x y mine  "))),
        ("formats", 4, Some((3, "x y mine  "))),
        // Excel lets the total row cover the last value.
        ("total", 4, Some((7, "x y 100 200 300"))),
    ] {
        let (host, sheet) = workbook();
        let operator = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let area = |top, left, bottom, right| Area(at(top, left), at(bottom, right));
        let sequence = std::cell::Cell::new(0);
        let send = |changes: Vec<Change>| {
            sequence.set(sequence.get() + 1);
            let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            let mut request = batch(sequence.get(), changes);
            (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
            let done = operator.commit(request);
            while host.advance() {}
            done
        };
        let put = |row, column, text: &str| enter(at(row, column), text);
        let below = if special == "empty" { 3 } else { 4 };
        send(vec![put(1, 1, "Item"), put(1, 2, "Amount"), put(2, 1, "x"), put(2, 2, "5"), put(3, 1, "y"), put(3, 2, "9"),
            put(1, 5, "100"), put(2, 5, "200"), put(3, 5, "300")]).unwrap();
        send(vec![Change::Model(ModelChange::CreateTable { selected: area(1, 1, 3, 2), headers: true, style: None, name: None })]).unwrap();
        let mut part = PastePart::All;
        match special {
            "edge" => { send(vec![put(1_048_576, 2, "limit")]).unwrap(); }
            "empty" => { send(vec![Change::Model(ModelChange::ShiftTable { selected: area(2, 1, 3, 1), shift: calc_skin::TableShift::DeleteRows })]).unwrap(); }
            "formats" => {
                part = PastePart::Formats;
                let format = Box::new(CellFormatting { bold: Some(true), ..Default::default() });
                send(vec![Change::Model(ModelChange::FormatCells { areas: vec![area(1, 5, 3, 5)], format })]).unwrap();
            }
            "total" => {
                send(vec![Change::Model(ModelChange::ChangeTable { at: at(2, 1), change: TableEdit::Set { option: TableOption::TotalRow, on: true } })]).unwrap();
            }
            _ => {}
        }
        operator.run(Operation::SetTableTyping(calc_skin::TableTyping { grow: false, fill: true })).unwrap();
        if special != "total" {
            // Typed under the table without joining it.
            send(vec![put(below, 1, "mine")]).unwrap();
            operator.run(Operation::SetTableTyping(calc_skin::TableTyping { grow: true, fill: true })).unwrap();
        }
        if special == "filtered" {
            send(vec![Change::Model(ModelChange::FilterColumn {
                at: at(1, 1),
                filter: ColumnFilter::Custom { and: true, conditions: vec![FilterCondition { test: FilterTest::Equal, value: "y".into() }] },
            })]).unwrap();
        }
        let state = || host.with_session(SelectionCause::Open, |session| {
            let model = session.host().model();
            let id = session.host().sheets()[0].id();
            let texts: Vec<String> = (2..=6).map(|row| {
                calc_host::search::entry_text(model.cell(calc_host::value::CellKey::new(id, row, 1).unwrap()))
            }).collect();
            (model.definitions().tables()[0].area.last().row(), texts.join(" "))
        });
        let before = state();
        let workbook = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        operator.run(Operation::CopyCells { workbook, copy: 1, from: area(1, 5, 3, 5) }).unwrap();
        let contents = PasteContents::Special { part, transpose: false, skip_blanks: false, arithmetic: None };
        let pasted = send(vec![Change::Model(ModelChange::PasteCopied { copy: 1, to: area(to, 1, to + 2, 1), contents })]);
        match expected {
            Some((end, texts)) => {
                pasted.unwrap_or_else(|refusal| panic!("{special}: {refusal:?}"));
                assert_eq!(state(), (end, texts.to_owned()), "{special} at {to}");
                operator.run(Operation::Undo).unwrap();
            }
            None => assert!(matches!(&pasted, Err(Refusal::Excel { reason }) if reason.contains("can't make room")), "{special}: {pasted:?}"),
        }
        assert_eq!(state(), before, "{special} at {to}, as it was");
    }
}

/// The 69 pastes and fills that Excel 16.0.20625 answered on 25 December 2026 (tests/fixtures/table-paste.tsv): the
/// table and the cells before each, after it, and after one and two undo steps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1_5__pastes_and_fills_beside_a_table_do_what_excel_does() {
    use calc_skin::{TableEdit, TableOption};
    // The name, what is copied (a range of the source cells, texts, or `own`), where it goes, and what is special.
    const CASES: &str = "below-same|A1:C2|A5| below-narrow|A1:B2|A5| below-second-column|A1:B2|B5| below-sticks-out|A1:C2|B5| \
        below-wide|A1:E2|A5| below-last-column|A1:A1|C5| below-from-left|A1:C2|E1| overlaps-last-row|A1:C3|A4| \
        overlaps-narrow|A1:A3|B4| all-of-it|A1:C6|A2| gap|A1:C2|A6| right-with-header|A20:A23|D1| \
        right-two-with-headers|A20:B23|D1| right-data|A1:A3|D2| right-tall|A20:A25|D1| right-one|A1:A1|D3| \
        right-past-end|A1:A3|D3| overlaps-last-column|A20:B23|C1| corner|A1:C3|C4| corner-outside|A1:A1|D5| \
        below-beside-filled|A1:B2|A5|C5 below-over-filled|A1:C2|A5|A5 below-under-filled|A1:C1|A5|A6 \
        right-beside-filled|A1:A2|D2|D4 total|A1:C2|A6|total total-overlap|A1:C2|A5|total noheader|A1:C2|A5|noheader \
        filtered|A1:C2|A5|filtered below-values|A1:C2|A5|Values below-formulas|A1:C2|A5|Formulas \
        below-formats|A1:C2|A5|Formats below-transposed|A1:B3|A5|transposed below-cut|A1:C2|A5|cut \
        below-own-rows|own|A5| below-text|=7,8,9;10,11,12|A5| below-text-one|=7|A5| right-text|=New;1;2;3|D1| \
        fill-down|fill|A4:C6|down fill-right|fill|C1:D4|right below-many-target|A1:C1|A5:A7| calculated|A1:B2|A5|calculated \
        over-filled|A1:C2|A5|a5 over-filled-second-row|A1:C2|A5|a6 beside-filled|A1:B2|A5|c5 \
        right-beside-filled-alone|A1:A2|D2|d4 right-over-filled|A1:A3|D2|d3 overlap-over-filled|A1:C3|A4|b5 overlap-beside-filled|A1:A3|B4|c5 \
        overlap-total-one-row|A1:C1|A5|total overlap-data-and-total|A1:C3|A4|total \
        overlap-total-filled-below|A1:C2|A5|total,a6 overlap-total-narrow|A1:A3|B4|total \
        fill-down-total|fill|A4:C6|down,total right-noheader|A1:A3|D2|noheader right-total|A20:A24|D1|total \
        right-total-rows|A20:A23|D1|total from-header-past-end|A1:C6|A1| cut-overlap|A1:C3|A4|cut \
        cut-corner|A1:C3|C4|cut calculated-over|A1:C2|A5|calculated filtered-overlap|A1:C3|A4|filtered \
        shape-2x3-on-4x1|A1:C2|F6:F9| shape-2x3-on-3x1|A1:C2|F6:F8| shape-2x3-on-1x6|A1:C2|D6:I6| \
        shape-2x3-on-1x2|A1:C2|D6:E6| shape-2x3-on-3x3|A1:C2|D6:F8| shape-1x3-on-2x2|A1:C1|D6:E7| \
        shape-cut-1x3-on-3x1|A1:C1|F6:F8|cut shape-cut-2x3-on-1x3|A1:C2|D6:F6|cut";
    let answers = include_str!("fixtures/table-paste.tsv");
    let mut faults = Vec::new();
    let mut compared = 0;
    for case in CASES.split_whitespace() {
        let [name, from, to, special] = case.split('|').collect::<Vec<_>>()[..] else { panic!("{case}") };
        let (host, sheet) = workbook();
        let operator = port(&host);
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let place = |name: &str| at(name[1..].parse().unwrap(), u32::from(name.as_bytes()[0] - b'A') + 1);
        let range = |name: &str| {
            let (first, last) = name.split_once(':').unwrap_or((name, name));
            Area(place(first), place(last))
        };
        // The source stands far below the cells that are compared.
        let source = |name: &str| {
            let Area(first, last) = range(name);
            Area(at(first.2 + 100, first.3 + 20), at(last.2 + 100, last.3 + 20))
        };
        let sequence = std::cell::Cell::new(0);
        let commit = |changes: Vec<ModelChange>| {
            sequence.set(sequence.get() + 1);
            let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
            let mut request = batch(sequence.get(), changes.into_iter().map(Change::Model).collect());
            (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
            operator.commit(request).unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"));
            while host.advance() {}
        };
        let put = |row, column, text: String| match enter(at(row, column), &text) {
            Change::Model(change) => change,
            _ => unreachable!(),
        };
        let state = || {
            let tables = ask(&operator, query::Geometry { sheet }).tables;
            let letter = |column: u32| char::from(b'A' + column as u8 - 1);
            let tables: Vec<String> = tables.iter().map(|table| {
                let Area(first, last) = table.area;
                let total = if table.options.contains(&TableOption::TotalRow) { "+total" } else { "" };
                format!("{}{}:{}{}{total}", letter(first.3), first.2, letter(last.3), last.2)
            }).collect();
            let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(1, 1), at(14, 9))) }).cells;
            let cells: Vec<String> = cells.iter().map(|cell| cell.at)
                .map(|at| (at, ask(&operator, query::Formula { at }).input)).filter(|(_, input)| !input.is_empty())
                .map(|(at, input)| format!("{}{}={input}", letter(at.3), at.2)).collect();
            format!("{}\t{}", tables.join(" "), cells.join(";"))
        };

        let mut entries: Vec<_> = (1..=8).flat_map(|row| (1..=5).map(move |column| (row + 100, column + 20, (100 * row + column).to_string()))).collect();
        entries.extend((1..=2).map(|column| (120, column + 20, format!("New{column}"))));
        entries.extend((21..=25).flat_map(|row| (1..=2).map(move |column| (row + 100, column + 20, (100 * row + column).to_string()))));
        entries.extend((1..).zip(["A", "B", "C"]).map(|(column, text)| (1, column, text.to_owned())));
        entries.extend((2..=4).flat_map(|row| (1..=3).map(move |column| (row, column, (10 * row + column).to_string()))));
        commit(entries.into_iter().map(|(row, column, text)| put(row, column, text)).collect());
        // A cell filled after the table is made joins it; one named in small letters is filled before.
        for filled in special.split(',').filter(|filled| filled.len() == 2 && filled.starts_with(|first: char| first.is_ascii_lowercase())) {
            let Area(at, _) = range(&filled.to_ascii_uppercase());
            commit(vec![put(at.2, at.3, "mine".into())]);
        }
        commit(vec![ModelChange::CreateTable { selected: range("A1:C4"), headers: true, style: None, name: None }]);
        let design = |option, on| commit(vec![ModelChange::ChangeTable { at: at(2, 1), change: TableEdit::Set { option, on } }]);
        let mut part = PastePart::All;
        for special in special.split(',') {
            match special {
                "total" => design(TableOption::TotalRow, true),
                "noheader" => design(TableOption::HeaderRow, false),
                "filtered" => commit(vec![ModelChange::FilterColumn {
                    at: at(1, 1),
                    filter: ColumnFilter::Custom { and: true, conditions: vec![FilterCondition { test: FilterTest::GreaterThan, value: "21".into() }] },
                }]),
                "calculated" => commit(vec![put(2, 3, "".into()), put(3, 3, "".into()), put(4, 3, "".into())]),
                "Values" => part = PastePart::Values,
                "Formulas" => part = PastePart::Formulas,
                "Formats" => {
                    // Excel counts a paste that changes nothing as a step to undo, we don't: the source gets a format.
                    part = PastePart::Formats;
                    let format = Box::new(CellFormatting { bold: Some(true), ..Default::default() });
                    commit(vec![ModelChange::FormatCells { areas: vec![source(from)], format }]);
                }
                _ if special.starts_with(|first: char| first.is_ascii_uppercase()) => {
                    let Area(at, _) = range(special);
                    commit(vec![put(at.2, at.3, "mine".into())]);
                }
                _ => {}
            }
        }
        if special == "calculated" {
            commit(vec![put(2, 3, "=[@A]+[@B]".into())]);
        }

        let mut seen = vec![("before", state())];
        let target = range(to);
        commit(if let Some(text) = from.strip_prefix('=') {
            text.split(';').enumerate().flat_map(|(row, line)| {
                line.split(',').enumerate().map(move |(column, text)| (row as u32, column as u32, text.to_owned()))
            }).map(|(row, column, text)| ModelChange::PasteText { at: at(target.0.2 + row, target.0.3 + column), text }).collect()
        } else if from == "fill" {
            let direction = if special.starts_with("down") { calc_skin::FillDirection::Down } else { calc_skin::FillDirection::Right };
            vec![ModelChange::FillRange { selected: target, direction }]
        } else {
            let from = if from == "own" { range("A2:C3") } else { source(from) };
            if special == "cut" {
                let to = Area(target.0, at(target.0.2 + from.1.2 - from.0.2, target.0.3 + from.1.3 - from.0.3));
                vec![ModelChange::MoveRange { from, to, alert_before_overwriting: false }]
            } else {
                let workbook = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
                operator.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
                let contents = PasteContents::Special { part, transpose: special == "transposed", skip_blanks: false, arithmetic: None };
                vec![ModelChange::PasteCopied { copy: 1, to: target, contents }]
            }
        });
        seen.push(("after", state()));
        for step in ["undo 1", "undo 2"] {
            if answers.lines().any(|line| line.starts_with(&format!("{name}\t{step}\t"))) {
                operator.run(Operation::Undo).unwrap();
                while host.advance() {}
                seen.push((step, state()));
            }
        }
        for (step, ours) in seen {
            let line = format!("{name}\t{step}\t");
            let Some(excel) = answers.lines().find_map(|answer| answer.strip_prefix(&line)) else { panic!("no answer for {line}") };
            let excel = excel.split("\tselected ").next().unwrap();
            compared += 1;
            if ours != excel {
                faults.push(format!("{name} {step}\n  Excel {excel}\n  ours  {ours}"));
            }
        }
    }
    assert!(faults.is_empty(), "{} of {compared} differ:\n{}", faults.len(), faults.join("\n"));
}

/// Autofit column widths on update: the texts that decide the widths are told after each change that lays a PivotTable
/// out, and the widths join its step (Excel 16.0.20625, 25 December 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__a_pivot_tables_columns_take_the_width_of_their_texts() {
    use calc_skin::{PivotArrangement, PivotEdit, PivotPlace::Field, PivotSettings, PivotSummary, PivotValue};
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let texts = [["Region", "Product", "Amount"], ["West", "Tea", "2"], ["A region with a long name", "Tea", "5"], ["West", "Milk", "7"]];
    let entries = texts.iter().zip(1..).flat_map(|(texts, row)| texts.iter().zip(1..).map(move |(text, column)| (row, column, *text)));
    let mut entries: Vec<_> = entries.map(|(row, column, text)| enter(at(row, column), text)).collect();
    // A long text under the table doesn't count.
    entries.push(enter(at(40, 6), "A much longer text than any label of the table has"));
    connection.commit(batch(1, entries)).unwrap();
    host.with_session(SelectionCause::Open, |session| {
        let revision = session.host().revision().get();
        let source = Area(at(1, 1), at(4, 3)).area().unwrap();
        assert!(session.dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::PivotCreate {
            revision, source, destination: "F5".into(), row: 0, value: 2, subtotal: "sum".into(),
        })).accepted());
    });
    while host.advance() {}
    let told = || ask(&connection, query::PivotColumnsToFit);
    let samples = |band| {
        let columns = told();
        let [columns] = &columns[..] else { panic!("{columns:?}") };
        assert_eq!(columns.sheet, sheet);
        columns.contents.samples.iter().filter(|sample| sample.band == band).map(|sample| (sample.text.clone(), sample.arrow)).collect::<Vec<_>>()
    };
    let sequence = std::cell::Cell::new(1);
    let commit = |change| {
        sequence.set(sequence.get() + 1);
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        connection.commit(revised(sequence.get(), stamp, change)).unwrap();
        while host.advance() {}
    };
    let width = |column| ask(&connection, query::Geometry { sheet }).columns.iter().find(|band| (band.0..=band.1).contains(&column)).and_then(|band| band.2).map(f64::floor);
    assert!(samples(6).contains(&("A region with a long name".into(), None)), "{:?}", samples(6));
    assert!(samples(6).contains(&("Row Labels".into(), Some(16))), "{:?}", samples(6));
    assert!(samples(6).iter().all(|(text, _)| !text.contains("much longer")));

    // The widths belong to the step that made the table, and are asked for once.
    commit(ModelChange::FitPivotColumns { sheet, sizes: vec![(6, 23.0), (7, 14.0)] });
    assert_eq!((width(6), width(7)), (Some(23.0), Some(14.0)));
    assert_eq!(told(), []);
    let facts = || ask(&connection, query::PivotAt { at: at(5, 6) });
    let sum = PivotValue { held: Some(0), field: 2, summary: PivotSummary::Sum, caption: "Sum of Amount".into() };
    let crossed = PivotArrangement { rows: vec![Field(0)], columns: vec![Field(1)], filters: Vec::new(), values: vec![sum] };
    commit(ModelChange::ArrangePivot { at: at(5, 6), arrangement: crossed.clone() });
    assert!(samples(7).contains(&("Column Labels".into(), Some(16))), "{:?}", samples(7));
    commit(ModelChange::FitPivotColumns { sheet, sizes: vec![(7, 16.0), (8, 5.0), (9, 11.0)] });
    assert_eq!((width(6), width(7), width(8)), (Some(23.0), Some(16.0), Some(5.0)));
    connection.run(Operation::Undo).unwrap();
    assert_eq!((width(7), width(8), facts().unwrap().arrangement.columns), (Some(14.0), None, vec![]));
    assert_eq!(told(), []);
    connection.run(Operation::Redo).unwrap();
    assert_eq!((width(7), width(8), facts().unwrap().arrangement.columns), (Some(16.0), Some(5.0), vec![Field(1)]));

    // A change of the style alone asks again. A change elsewhere, and a table that shall keep its widths, don't.
    commit(ModelChange::ChangePivot { at: at(5, 6), change: PivotEdit::Style(Some("PivotStyleMedium9".into())) });
    assert_eq!(told().len(), 1);
    connection.commit(batch(sequence.get() + 1, vec![enter(at(50, 1), "x")])).unwrap();
    sequence.set(sequence.get() + 1);
    assert_eq!(told(), []);
    let facts = facts().unwrap();
    assert!(facts.settings.autofit);
    let settings = PivotSettings { autofit: false, ..facts.settings };
    commit(ModelChange::ChangePivot { at: at(5, 6), change: PivotEdit::Settings { name: facts.name, settings } });
    assert_eq!(told(), []);
}

/// What a new row of the jobs list has of its columns' formats, as in Excel 16.0.20625 (24 December 2026): the format
/// given to a whole column, and none that the file only shows in the cells.
#[test]
/// Native-only: opens a workbook file.
fn dc_7agsh__a_new_table_row_has_the_checkbox_and_formats_of_its_columns() {
    let open = |bytes: Vec<u8>| {
        let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap())
    };
    let jobs = || open(include_bytes!("fixtures/jobs-list.xlsx").to_vec());
    let saved = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let send = |host: &SkinHost, id: u64, change: ModelChange| {
        let port = port(host);
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(change)]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
    };
    let sheet = ask(&port(&jobs()), query::Summary).sheets[0].sheet;
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |top, left, bottom, right| Area(key(top, left), key(bottom, right));
    // (fill, bold, number format, checkbox, value) of a cell.
    let look = |host: &SkinHost, row, column| host.with_session(SelectionCause::Open, |session| {
        let held = session.host();
        let at = calc_host::value::CellKey::new(held.sheets()[0].id(), row, column).unwrap();
        let styles = held.styles();
        let id = held.cell_style(at);
        let format = &styles.cell_formats[id as usize];
        let fill = format.fill_id.and_then(|id| styles.fills[id as usize].fg_color.clone()).and_then(|color| color.rgb);
        let bold = format.font_id.is_some_and(|id| styles.fonts[id as usize].bold);
        let ticked = matches!(held.model().cell(at), Some(calc_host::CellInput::Logical(false)));
        (fill, bold, styles.number_format_code(id).unwrap_or("General").to_owned(), format.checkbox, ticked)
    });
    let plain = || (None, false, "General".to_owned(), false, false);
    let format = |host: &SkinHost, id, cells: Area, patch: calc_host::FormatPatch| {
        host.with_session(SelectionCause::Open, |session| {
            let grid = |key: Key| calc_host::value::CellKey::new(session.host().sheets()[0].id(), key.2, key.3).unwrap();
            let area = calc_host::value::GridArea::new(grid(cells.0), grid(cells.1)).unwrap();
            let edits = calc_host::prepare_format_cells(session.host(), &[area], &patch, &Default::default()).unwrap();
            let receipt = session.dispatch(calc_host::SkinIntent::Edit { edits });
            assert!(receipt.accepted(), "{id}: {receipt:?}");
        });
    };
    let number = |code: &str| calc_host::FormatPatch { number_format: Some(code.into()), ..Default::default() };

    // The file says nothing of its columns, so a new row has no number format, although all cells above have one.
    let host = jobs();
    assert_ne!(look(&host, 12, 4).2, "General");
    send(&host, 1, ModelChange::Enter { at: key(13, 1), text: "Mast".into(), over: false });
    assert_eq!(look(&host, 13, 4), plain());

    // Checkboxes in H and a fill in B on the whole column, a format on one cell of A and on most of G.
    let host = jobs();
    send(&host, 1, ModelChange::Checkboxes { areas: vec![area(5, 8, 12, 8)], change: calc_skin::CheckboxChange::Insert });
    format(&host, 2, area(5, 2, 12, 2), calc_host::FormatPatch { fill: Some("FFFF00".into()), bold: Some(true), ..Default::default() });
    format(&host, 3, area(12, 1, 12, 1), calc_host::FormatPatch { fill: Some("FF0000".into()), ..Default::default() });
    format(&host, 4, area(5, 5, 12, 5), number("0.00%"));
    format(&host, 5, area(5, 7, 11, 7), number("0.000"));
    let expected = |host: &SkinHost, row| {
        assert_eq!(look(host, row, 2), (Some("FFFFFF00".into()), true, "General".into(), false, false));
        assert_eq!(look(host, row, 5), (None, false, "0.00%".into(), false, false));
        assert_eq!((look(host, row, 1), look(host, row, 7)), (plain(), plain()));
        assert_eq!(look(host, row, 8), (None, false, "General".into(), true, true));
    };
    // The formats stay with the table when it is saved and opened again.
    let again = open(saved(&host));
    for host in [&host, &again] {
        // What a cell has already stays, except its number format.
        format(host, 6, area(13, 4, 13, 4), calc_host::FormatPatch { fill: Some("FF0000".into()), ..Default::default() });
        send(host, 7, ModelChange::Enter { at: key(13, 1), text: "Mast".into(), over: false });
        expected(host, 13);
        assert_eq!(look(host, 13, 4).0.as_deref(), Some("FFFF0000"));
        send(host, 8, ModelChange::Enter { at: key(14, 5), text: "5%".into(), over: false });
        expected(&open(saved(host)), 14);
    }
    // Taking the growth back takes its formats along, and not the entry.
    send(&host, 9, ModelChange::Enter { at: key(15, 1), text: "Rig".into(), over: false });
    host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    assert_eq!((look(&host, 15, 2), look(&host, 15, 8)), (plain(), plain()));

    // A table made over formatted cells keeps what each column has all the way down, also when it brings its headers.
    for headers in [true, false] {
        // Cells don't shift yet on a sheet with conditional formats, as the jobs list has.
        let host = if headers { jobs() } else { workbook().0 };
        let top = if headers { 21 } else { 20 };
        format(&host, 1, area(top, 2, 22, 2), calc_host::FormatPatch { fill: Some("FFFF00".into()), ..number("0.0") });
        format(&host, 2, area(22, 3, 22, 3), number("0.0"));
        for (row, column, text) in [(20, 2, "Size"), (20, 3, "Price"), (21, 2, "1"), (22, 2, "2"), (22, 3, "3")] {
            send(&host, 10 + u64::from(row * 10 + column), ModelChange::Enter { at: key(row, column), text: text.into(), over: false });
        }
        send(&host, 500, ModelChange::CreateTable { selected: area(20, 2, 22, 3), headers, style: None, name: None });
        let below = if headers { 23 } else { 24 };
        send(&host, 501, ModelChange::Enter { at: key(below, 3), text: "4".into(), over: false });
        assert_eq!(look(&host, below, 2), (Some("FFFFFF00".into()), false, "0.0".into(), false, false), "{headers}");
        assert_eq!(look(&host, below, 3), plain(), "{headers}");
    }

    // An inserted row takes the format of the row above it, and FALSE in its checkbox.
    let host = jobs();
    send(&host, 1, ModelChange::Checkboxes { areas: vec![area(5, 8, 12, 8)], change: calc_skin::CheckboxChange::Insert });
    format(&host, 2, area(12, 1, 12, 1), calc_host::FormatPatch { fill: Some("FF0000".into()), ..Default::default() });
    let selected = area(12, 1, 12, 1);
    send(&host, 3, ModelChange::ShiftTable { selected, shift: TableShift::RowBelow });
    assert_eq!((look(&host, 13, 1).0.as_deref(), look(&host, 13, 4).2), (Some("FFFF0000"), look(&host, 12, 4).2));
    assert_eq!((look(&host, 13, 8).3, look(&host, 13, 8).4), (true, true));
}

/// Native-only: reads a part of the saved file through calc-doc. Excel refused files with checkboxes that DNA Calc saved on
/// 24 December 2026, as this one, and opened them once both lists of complements had their `extRef`. Any save adds it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_sdceu__a_saved_file_has_the_references_without_which_excel_refuses_its_checkboxes() {
    let bags = |bytes: Vec<u8>| {
        let package = calc_doc::open(Arc::new(calc_doc::MemorySource::new(bytes)), &calc_doc::OpenPolicy::default()).unwrap();
        String::from_utf8(package.package().read_part("xl/featurePropertyBag/featurePropertyBag.xml").unwrap()).unwrap()
    };
    let refused = include_bytes!("fixtures/checkboxes-that-excel-refused.xlsx");
    assert!(!bags(refused.to_vec()).contains("extRef"));
    for (bytes, insert) in [(&refused[..], false), (&include_bytes!("fixtures/jobs-list.xlsx")[..], true)] {
        let host = SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default()).unwrap());
        let port = port(&host);
        let summary = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let sheet = ask(&port, query::Summary).sheets[0].sheet;
        let area = Area(Key(sheet.0, sheet.1, 5, 8), Key(sheet.0, sheet.1, 12, 8));
        let change = if insert {
            Change::Model(ModelChange::Checkboxes { areas: vec![area], change: calc_skin::CheckboxChange::Insert })
        } else {
            enter(Key(sheet.0, sheet.1, 30, 1), "1")
        };
        let mut request = batch(1, vec![change]);
        (request.base, request.workbook) = (Some(summary.model), Some(summary.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
        let saved = host.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            bytes
        });
        let written = bags(saved);
        for list in ["XFComplements", "DXFComplements"] {
            assert!(written.contains(&format!("extRef=\"{list}MapperExtRef\"")), "{insert} {list}: {written}");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1eqyi_a_name_without_a_cell_gives_its_value_and_follows_a_change() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
    });
    let rate = Key(sheet.0, sheet.1, 1, 1);
    let mut first = batch(1, vec![
        enter(rate, "850"),
        define("Years", "=SEQUENCE(4)"),
        define("Hour", "=Sheet1!$A$1*1.18"),
        define("Owed", "=Years*Hour"),
        // Defined before the name it uses. HOUR and MONTH are also functions.
        define("Earlier", "=Years*Month"),
        define("Month", "=Sheet1!$A$1"),
        define("Label", "=\"per hour\""),
        define("Grid", "=SEQUENCE(2,3)"),
        define("Twice", "=LAMBDA(x,x*2)"),
        define("Cells", "=Sheet1!$A$1:$A$2"),
    ]);
    first.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    connection.commit(first).unwrap();
    while host.advance() {}
    let ask = |name: &str| connection.ask(query::NameValue { scope: NameScope::Workbook, name: name.into(), at: None }.request(), BUDGET);
    let value = |name: &str| query::NameValue::decode(ask(name).unwrap()).unwrap().body;
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };

    // One value, with no cell that holds it.
    let hour = value("Hour");
    assert_eq!((hour.rows, hour.columns, hour.values, hour.complete, hour.source), (1, 1, vec![number(850. * 1.18)], true, None));
    assert_eq!(value("Label").values, [RawValue::Text("per hour".encode_utf16().collect())]);
    // An array made of other names, by rows.
    let years = value("Years");
    assert_eq!((years.rows, years.columns, years.complete), (4, 1, true));
    assert_eq!(years.values, (1..=4).map(|year| number(f64::from(year))).collect::<Vec<_>>());
    let grid = value("Grid");
    assert_eq!((grid.rows, grid.columns), (2, 3));
    assert_eq!(grid.values, (1..=6).map(|at| number(f64::from(at))).collect::<Vec<_>>());
    // A name made of other names has their shape and their values, also where one of them reads a cell (dc-62ywo).
    let owed = value("Owed");
    assert_eq!((owed.rows, owed.columns, owed.complete), (4, 1, true));
    assert_eq!(owed.values, (1..=4).map(|year| number(f64::from(year) * (850. * 1.18))).collect::<Vec<_>>());
    assert_eq!(value("Earlier").values, (1..=4).map(|year| number(f64::from(year) * 850.)).collect::<Vec<_>>());
    // The answer carries the workbook's stamp, as a cell's does.
    let stamp = connection.ask(query::Formula { at: rate }.request(), BUDGET).unwrap().stamp;
    assert_eq!(ask("Hour").unwrap().stamp, stamp);

    // A name for cells gives their values, and says where they are. An empty cell is 0, as in the cells a
    // formula `=Cells` spills into.
    let cells = value("Cells");
    assert_eq!((cells.rows, cells.columns, cells.values), (2, 1, vec![number(850.), number(0.)]));
    assert_eq!(cells.source, Some(SourceRef::Cells { sheet, areas: vec![Area(rate, Key(sheet.0, sheet.1, 2, 1))] }));
    // A function has no value of its own, and an unknown name is refused.
    assert!(ask("Twice").is_err());
    assert!(ask("Nothing").is_err());

    // The structure lists the names to choose from: those for cells with their area, a spill marked as one,
    // and those with no cell by name alone, without a function among them.
    let spill = Key(sheet.0, sheet.1, 7, 3);
    let mut more = batch(2, vec![enter(spill, "=SEQUENCE(3)"), define("List", "=Sheet1!$C$7#")]);
    more.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    connection.commit(more).unwrap();
    while host.advance() {}
    let whole = SourceRef::Cells { sheet, areas: vec![Area(rate, Key(sheet.0, sheet.1, 20, 5))] };
    let Evidence::Derived { body: structure, .. } = query::StructureOf::decode(connection.ask(query::StructureOf { scope: whole }.request(), BUDGET).unwrap()).unwrap().body else {
        panic!("the structure is derived");
    };
    let ports: Vec<_> = structure.ports.iter().map(|port| (port.name.as_str(), port.area, port.spill)).collect();
    assert_eq!(ports, [("Month", Area(rate, rate), false), ("Cells", Area(rate, Key(sheet.0, sheet.1, 2, 1)), false), ("List", Area(spill, spill), true)]);
    let named: Vec<_> = structure.values.iter().map(|name| name.name.as_str()).collect();
    assert_eq!((named, structure.value_count), (vec!["Years", "Hour", "Owed", "Earlier", "Label", "Grid"], 6));
    let list = value("List");
    assert_eq!((list.rows, list.columns, list.source), (3, 1, Some(SourceRef::Spill { anchor: spill })));

    // A change to the cell the names read is in the next answer.
    connection.commit(batch(3, vec![enter(rate, "100")])).unwrap();
    while host.advance() {}
    assert_eq!(value("Hour").values, [number(100. * 1.18)]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1eqyi_a_page_binds_to_a_name_without_a_cell_and_changes_its_constant() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
    });
    let bound = |id: u128, name: &str| Bound { anchor: AnchorId(NonZeroU128::new(id).unwrap()), address: name.into() };
    let bind = |id: u128, name: &str| Change::Presentation(PresentationChange::Bind {
        anchor: bound(id, name).anchor,
        source: SourceRef::Name { scope: NameScope::Workbook, name: name.into() },
    });
    let revision = || connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model;
    let cell = Key(sheet.0, sheet.1, 1, 1);
    let mut first = batch(1, vec![
        enter(cell, "40"),
        define("Rate", "=0.15"),
        define("Owner", "=\"Finance \"\"A\"\"\""),
        define("Hours", "=Sheet1!$A$1"),
        define("Tax", "=Rate*100"),
        enter(Key(sheet.0, sheet.1, 2, 1), "=Rate*A1"),
    ]);
    first.base = Some(revision());
    connection.commit(first).unwrap();
    connection.commit(batch(3, vec![bind(1, "Rate"), bind(2, "Owner"), bind(3, "Tax"), bind(4, "Hours")])).unwrap();
    while host.advance() {}
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };
    let read = |id: u128, name: &str| {
        let reads = vec![BindingRead { bound: bound(id, name), kind: BindingKind::Value }];
        query::ConsistentBindings::decode(connection.ask(query::ConsistentBindings { reads }.request(), BUDGET).unwrap())
            .unwrap().body.items.remove(0).value
    };
    let named = |id: u128, name: &str| match read(id, name) {
        Ok(BindingValue::Name(value)) => value.values,
        other => panic!("expected the value of a name, got {other:?}"),
    };
    let input = |id: u128, name: &str| {
        query::BoundInput::decode(connection.ask(query::BoundInput { bound: bound(id, name) }.request(), BUDGET).unwrap())
            .unwrap().body
    };
    let facts = |text: &str, writable: bool| query::BoundInputFacts { input: text.into(), writable };

    // A value binding gives what the name calculates to; no cell stands behind it.
    assert_eq!(named(1, "Rate"), [number(0.15)]);
    assert_eq!(named(3, "Tax"), [number(15.)]);
    // A constant is an input a page may change. A formula is shown and never written.
    assert_eq!(input(1, "Rate"), facts("0.15", true));
    assert_eq!(input(2, "Owner"), facts("Finance \"A\"", true));
    assert_eq!(input(3, "Tax"), facts("=Rate*100", false));
    // A name for one cell is that cell, for reading and for writing.
    assert!(matches!(read(4, "Hours"), Ok(BindingValue::Cell(cell)) if cell.shown.value == number(40.)));
    assert_eq!(input(4, "Hours"), facts("40", true));

    let enter_bound = |id: u128, name: &str, text: &str| Change::Model(ModelChange::EnterBound {
        bound: bound(id, name), text: text.into(),
    });
    // The entry becomes the name's definition, and the cells that read the name follow.
    let entries = || vec![enter_bound(1, "Rate", "0.2"), enter_bound(2, "Owner", "Sales \"B\"")];
    // Without the revision it was read at, a name is not changed.
    assert!(matches!(connection.commit(batch(4, entries())), Err(Refusal::Invalid { .. })));
    let mut change = batch(5, entries());
    change.base = Some(revision());
    connection.commit(change).unwrap();
    while host.advance() {}
    assert_eq!(named(1, "Rate"), [number(0.2)]);
    assert_eq!(named(3, "Tax"), [number(20.)]);
    assert_eq!(input(2, "Owner"), facts("Sales \"B\"", true));
    assert_eq!(named(2, "Owner"), [RawValue::Text("Sales \"B\"".encode_utf16().collect())]);
    let reads = query::Rows {
        source: SourceRef::Cells { sheet, areas: vec![Area(Key(sheet.0, sheet.1, 2, 1), Key(sheet.0, sheet.1, 2, 1))] },
        filter: Vec::new(), sort: Vec::new(), window: RowWindow { offset: 0, limit: 1 },
    };
    let product = query::Rows::decode(connection.ask(reads.request(), BUDGET).unwrap()).unwrap().body;
    assert_eq!(product.rows[0].cells[0].shown.value, number(0.2 * 40.));
    let definition = |name: &str| {
        query::DefinedName::decode(connection.ask(query::DefinedName { scope: NameScope::Workbook, name: name.into() }.request(), BUDGET).unwrap())
            .unwrap().body.definition.formula
    };
    assert_eq!(definition("Rate").trim_start_matches('='), "0.2");

    // A formula typed into a page input is refused, and a name defined by a formula is not overwritten.
    let refused = |id: u128, name: &str, text: &str| {
        let mut change = batch(6 + id as u64, vec![enter_bound(id, name, text)]);
        change.base = Some(revision());
        connection.commit(change).unwrap_err()
    };
    assert!(matches!(refused(1, "Rate", "=A1"), Refusal::Invalid { .. }));
    assert!(matches!(refused(3, "Tax", "7"), Refusal::Protected(SourceRef::Name { .. })));
    assert_eq!(definition("Tax").trim_start_matches('='), "Rate*100");
    // Through the name for a cell, the cell is written.
    connection.commit(batch(10, vec![enter_bound(4, "Hours", "10")])).unwrap();
    while host.advance() {}
    assert_eq!(input(4, "Hours"), facts("10", true));
    assert_eq!(named(3, "Tax"), [number(20.)]);

    // A name for cells is a list too, and both show what a conditional format does to the cell.
    let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    connection.commit(revised(20, stamp, ModelChange::AddConditionalRule {
        sheet,
        rule: Box::new(NewConditionalRule {
            areas: vec![Area(cell, cell)], test: ConditionalTest::Formula("=A1>5".into()), fill_rgb: Some("FFC7CE".into()),
            look: Default::default(), stop_if_true: false,
        }),
    })).unwrap();
    assert!(matches!(read(4, "Hours"), Ok(BindingValue::Cell(cell)) if cell.conditional_fill.is_some()));
    let listed = vec![BindingRead { bound: bound(4, "Hours"), kind: BindingKind::Rows { limit: Some(5) } }];
    let listed = query::ConsistentBindings::decode(connection.ask(query::ConsistentBindings { reads: listed }.request(), BUDGET).unwrap())
        .unwrap().body.items.remove(0).value;
    let Ok(BindingValue::Rows(listed)) = listed else { panic!("expected rows, got {listed:?}") };
    assert_eq!(listed.rows.len(), 1);
    assert!(listed.rows[0].cells[0].shown.value == number(10.) && listed.rows[0].cells[0].conditional_fill.is_some());
}

/// Excel 16.0.20625: 12 points for a header at the left, 24 for a centred one, none for one at the right or without
/// the table's arrows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_l3q7i__autofit_leaves_room_for_a_filter_arrow() {
    use calc_skin::{HorizontalAlignment, TableEdit, TableOption};
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let rooms = |rows| {
        let fit = query::AutoFitContentsFor { area: Area(at(1, 1), at(2, 3)), rows, bands: vec![] };
        ask(&operator, fit).samples.iter().map(|sample| sample.arrow).collect::<Vec<_>>()
    };
    let texts = (1..=2).flat_map(|row| ["Item", "Cost", "Note"].iter().zip(1..).map(move |(text, column)| (row, column, *text)));
    operator.commit(batch(1, texts.map(|(row, column, text)| enter(at(row, column), text)).collect())).unwrap();
    for (id, column, horizontal) in [(2, 2, HorizontalAlignment::Center), (3, 3, HorizontalAlignment::Right)] {
        let formatting = CellFormatting { horizontal: Some(horizontal), ..Default::default() };
        operator.commit(format_cells(id, stamp(), vec![Area(at(1, column), at(2, column))], formatting)).unwrap();
    }
    assert_eq!(rooms(false), [None; 6]);
    let table = ModelChange::CreateTable { selected: Area(at(1, 1), at(2, 3)), headers: true, style: None, name: None };
    operator.commit(revised(4, stamp(), table)).unwrap();
    assert_eq!(rooms(false), [Some(16), Some(32), None, None, None, None]);
    assert_eq!(rooms(true), [None; 6]);
    let off = TableEdit::Set { option: TableOption::FilterButton, on: false };
    operator.commit(revised(5, stamp(), ModelChange::ChangeTable { at: at(2, 1), change: off })).unwrap();
    assert_eq!(rooms(false), [None; 6]);
}

/// The slicers of a table: what they show, the filter they set, and what the saved file keeps of them.
#[test]
/// Native-only: opens a workbook file.
fn dc_p1ef1_11__slicers_filter_their_table_and_are_saved() {
    let open = |bytes: Vec<u8>| SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap());
    let host = open(include_bytes!("fixtures/jobs-list.xlsx").to_vec());
    let send = |host: &SkinHost, id: u64, change: ModelChange| {
        let port = port(host);
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(change)]);
        (request.base, request.workbook) = (Some(stamp.model), Some(stamp.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
    };
    let sheet = |host: &SkinHost| ask(&port(host), query::Summary).sheets[0].sheet;
    let key = |host: &SkinHost, row, column| Key(sheet(host).0, sheet(host).1, row, column);
    let slicers = |host: &SkinHost| -> Vec<calc_skin::DrawingObject> {
        read_objects(&port(host), sheet(host)).drawings.into_iter().filter(|drawing| drawing.kind == calc_skin::DrawingKind::Slicer).collect()
    };
    // The labels of a slicer, a chosen one with `*` and one without rows with `-`.
    let shown = |host: &SkinHost, index: usize| -> Vec<String> {
        let slicer = slicers(host)[index].slicer.clone().unwrap();
        assert_eq!(slicer.reason, None);
        slicer.items.iter().map(|item| format!("{}{}{}", item.label, if item.chosen { "*" } else { "" }, if item.has_data { "" } else { "-" })).collect()
    };
    let undo = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    let saved = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        bytes
    });
    let names = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        session.host().model().definitions().names().iter().map(|name| format!("{}={}", name.name, name.formula)).filter(|name| name.contains("Slicer_")).collect::<Vec<_>>()
    });
    let parts = |bytes: &[u8]| -> Vec<String> {
        let text = String::from_utf8_lossy(bytes);
        ["xl/slicers/slicer1.xml", "xl/slicerCaches/slicerCache1.xml", "xl/slicerCaches/slicerCache2.xml"].into_iter()
            .filter(|part| text.contains(part)).map(str::to_owned).collect()
    };

    send(&host, 1, ModelChange::InsertSlicers { at: key(&host, 6, 1), columns: vec![1, 2], corner: key(&host, 4, 10) });
    let made = slicers(&host);
    assert_eq!(made.len(), 2);
    let whole = (shown(&host, 0), shown(&host, 1));
    assert!(whole.0.iter().all(|item| item.ends_with('*')), "{whole:?}");
    assert_eq!(names(&host).len(), 2);

    // A click: one value of the first, and what is left without rows in the second.
    let first = made[0].slicer.clone().unwrap();
    let header = first.header.unwrap();
    assert_eq!((header.2, header.3), (4, 2));
    let one = |host: &SkinHost, id| send(host, id, ModelChange::SetColumnFilter { at: Key(sheet(host).0, sheet(host).1, header.2, header.3), values: vec![first.items[0].value.clone().unwrap()], blank: false, clear: false });
    one(&host, 2);
    assert_eq!(shown(&host, 0).iter().filter(|item| item.contains('*')).count(), 1);
    let filtered = (shown(&host, 0), shown(&host, 1));
    assert!(filtered.1.iter().any(|item| item.ends_with('-')), "{filtered:?}");

    // The file keeps both, with their filter; they are opened, moved and deleted there.
    let bytes = saved(&host);
    assert_eq!(parts(&bytes).len(), 3);
    let again = open(bytes);
    assert_eq!((shown(&again, 0), shown(&again, 1)), filtered);
    assert_eq!(names(&again), names(&host));
    let frame = slicers(&again)[1].frame.clone().unwrap();
    let place = |host: &SkinHost, id, name: &str| send(host, id, ModelChange::PlaceObjects { sheet: sheet(host), places: vec![(name.to_owned(), frame.clone())] });
    place(&again, 1, &made[0].name);
    let moved = open(saved(&again));
    assert_eq!(slicers(&moved)[0].frame, Some(frame.clone()));
    assert_eq!((shown(&moved, 0), shown(&moved, 1)), filtered);

    // A copy filters too and has a name of its own.
    send(&moved, 1, ModelChange::DuplicateObjects { sheet: sheet(&moved), names: vec![made[0].name.clone()] });
    let copied = open(saved(&moved));
    assert_eq!(slicers(&copied).len(), 3);
    assert_ne!(slicers(&copied)[2].name, made[0].name);
    assert_eq!(shown(&copied, 2), filtered.0);
    assert_eq!(names(&copied).len(), 2, "copies share a cache");

    // Deleting one, and then a column with the other.
    send(&again, 2, ModelChange::DeleteObjects { sheet: sheet(&again), names: vec![made[1].name.clone()] });
    assert_eq!((slicers(&again).len(), names(&again).len()), (1, 1));
    let left = open(saved(&again));
    assert_eq!(parts(&saved(&again)).len(), 2);
    assert_eq!((slicers(&left).len(), shown(&left, 0)), (1, filtered.0.clone()));
    let column = Area(key(&left, 5, 2), key(&left, 5, 2));
    send(&left, 1, ModelChange::SetColumnFilter { at: key(&left, 4, 2), values: vec![], blank: false, clear: true });
    send(&left, 2, ModelChange::ShiftTable { selected: column, shift: calc_skin::TableShift::DeleteColumns });
    assert_eq!((slicers(&left).len(), names(&left).len()), (0, 0));
    let none = saved(&left);
    assert_eq!(parts(&none), Vec::<String>::new());
    assert_eq!(slicers(&open(none)).len(), 0);
    undo(&left);
    assert_eq!((slicers(&left).len(), names(&left).len()), (1, 1));
    assert_eq!(shown(&open(saved(&left)), 0), whole.0);
}

/// A PivotTable's slicer through the contract: its buttons and tables, a click, and Report Connections.
#[test]
/// Native-only: opens a workbook file.
fn dc_p1ef1_17__a_slicer_of_pivot_tables_takes_clicks_and_connections() {
    let bytes = include_bytes!("../../calc-host/tests/fixtures/pivot/slicers/shared-second-connected.xlsx");
    let host = SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default()).unwrap());
    let sheet = ask(&port(&host), query::Summary).sheets.iter().find(|sheet| sheet.name == "Out").unwrap().sheet;
    let slicer = |host: &SkinHost| read_objects(&port(host), sheet).drawings.into_iter().find_map(|drawing| Some((drawing.id, *drawing.slicer?))).unwrap();
    let chosen = |host: &SkinHost| slicer(host).1.items.iter().filter(|item| item.chosen).map(|item| item.label.clone()).collect::<Vec<_>>();
    let send = |id: u64, change: ModelChange| {
        let port = port(&host);
        let summary = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let mut request = batch(id, vec![Change::Model(change)]);
        (request.base, request.workbook) = (Some(summary.model), Some(summary.workbook));
        port.commit(request).map(|_| while host.advance() {})
    };
    let (id, shown) = slicer(&host);
    assert_eq!((shown.header, shown.reason, shown.filtered), (None, None, true));
    assert_eq!(shown.pivots.iter().map(|pivot| (pivot.name.as_str(), pivot.connected)).collect::<Vec<_>>(), [("PTest", true), ("PSecond", true)]);
    assert_eq!(chosen(&host), ["East"]);
    let west = shown.items.iter().find(|item| item.label == "West").unwrap().item.unwrap();
    send(1, ModelChange::ChooseSlicerItems { sheet, slicer: id, items: vec![west] }).unwrap();
    assert_eq!(chosen(&host), ["West"]);
    send(2, ModelChange::ConnectSlicer { sheet, slicer: id, pivots: vec![shown.pivots[1].at] }).unwrap();
    assert_eq!(slicer(&host).1.pivots.iter().map(|pivot| pivot.connected).collect::<Vec<_>>(), [false, true]);
    send(3, ModelChange::ChooseSlicerItems { sheet, slicer: id, items: Vec::new() }).unwrap();
    assert_eq!(chosen(&host).len(), 4);
    assert!(!slicer(&host).1.filtered);
    assert!(send(4, ModelChange::ChooseSlicerItems { sheet, slicer: id, items: vec![99] }).is_err());
    assert!(send(5, ModelChange::ChooseSlicerItems { sheet, slicer: 9_999, items: Vec::new() }).is_err());
}

/// Slicers of files that Excel 16.0.20625 made (25 December 2026, table-slicers.tsv): their buttons as it lists them,
/// also after a filter by a condition and after edits, and the colors that it draws the built-in styles in.
#[test]
/// Native-only: opens workbook files.
fn dc_p1ef1_11__slicers_of_excel_s_files_show_what_excel_shows() {
    let open = |bytes: &[u8]| SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default()).unwrap());
    // By name, each slicer's buttons: a chosen one with `*`, one without rows with `-`.
    let shown = |host: &SkinHost| -> std::collections::BTreeMap<String, (calc_skin::SlicerObject, String)> {
        let sheet = ask(&port(host), query::Summary).sheets[0].sheet;
        read_objects(&port(host), sheet).drawings.into_iter().filter_map(|drawing| {
            let slicer = *drawing.slicer?;
            assert_eq!(slicer.reason, None);
            let text = slicer.items.iter().map(|item| {
                let label = if item.value.is_none() { "(blank)" } else { &item.label };
                format!("{label}{}{}", if item.chosen { "*" } else { "" }, if item.has_data { "" } else { "-" })
            }).collect::<Vec<_>>().join(" ");
            Some((drawing.name, (slicer, text)))
        }).collect()
    };
    let text = |host: &SkinHost, name: &str| shown(host)[name].1.clone();
    let change = |host: &SkinHost, id: u64, row: u32, column: u32, change: &dyn Fn(Key) -> ModelChange| {
        let port = port(host);
        let summary = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let sheet = ask(&port, query::Summary).sheets[0].sheet;
        let mut request = batch(id, vec![Change::Model(change(Key(sheet.0, sheet.1, row, column)))]);
        (request.base, request.workbook) = (Some(summary.model), Some(summary.workbook));
        port.commit(request).unwrap();
        while host.advance() {}
    };

    let made = open(include_bytes!("fixtures/slicers/slicers-made.xlsx"));
    assert_eq!(text(&made, "Region"), "East* North* South* west* Zoo* (blank)*");
    assert_eq!(text(&made, "Qty"), "-3.00* 1.50* 2.00* 7.00* 10.00* 100.00* (blank)*");
    assert_eq!(text(&made, "Day"), "2023-03-15* 2023-04-15* 2024-03-15* 2025-12-09* (blank)*");
    assert_eq!(text(&made, "Done"), "FALSE* TRUE* (blank)*");
    assert_eq!(text(&made, "Note"), "9* 10* a* b* c* x* #N/A* (blank)*");

    let east = open(include_bytes!("fixtures/slicers/slicers-east.xlsx"));
    assert_eq!(text(&east, "Region"), "East* North South west Zoo (blank)");
    assert_eq!(text(&east, "Qty"), "-3.00* 2.00* (blank)* 1.50*- 7.00*- 10.00*- 100.00*-");
    assert_eq!(text(&east, "Note"), "10* a* c* 9*- b*- x*- #N/A*- (blank)*-");

    // A filter by a condition chooses no button of its own column.
    change(&made, 1, 1, 2, &|at| ModelChange::FilterColumn {
        at,
        filter: calc_skin::ColumnFilter::Custom {
            and: true,
            conditions: vec![calc_skin::FilterCondition { test: calc_skin::FilterTest::GreaterThan, value: "2".into() }],
        },
    });
    assert_eq!(text(&made, "Qty"), "-3.00 1.50 2.00 7.00 10.00 100.00 (blank)");
    assert_eq!(text(&made, "Region"), "North* South* west* East*- Zoo*- (blank)*-");

    // Downwards, in two columns, with a caption of its own; then a new header and another value.
    let looks = open(include_bytes!("fixtures/slicers/slicers-looks.xlsx"));
    let region = shown(&looks)["Region"].0.clone();
    assert_eq!((region.caption.as_deref(), region.columns, region.row_height), (Some("Where"), 2, 304_800));
    assert_eq!(shown(&looks)["Qty"].0.caption, None);
    assert_eq!(text(&looks, "Region"), "Zoo* west* South* North* East* (blank)*");
    change(&looks, 1, 1, 1, &|at| ModelChange::Enter { at, text: "Area".into(), over: false });
    change(&looks, 2, 2, 1, &|at| ModelChange::Enter { at, text: "New".into(), over: false });
    assert_eq!(text(&looks, "Region"), "Zoo* West* South* North* New* East* (blank)*");
    assert_eq!(shown(&looks)["Region"].0.caption.as_deref(), Some("Where"));

    // Chosen, chosen without rows and not chosen, each as fill, border and text.
    let styles = open(include_bytes!("fixtures/slicers/slicers-styles.xlsx"));
    let sheets = ask(&port(&styles), query::Summary).sheets;
    let look = sheets.iter().find(|sheet| sheet.name == "Styles").unwrap().sheet;
    let drawn: Vec<String> = read_objects(&port(&styles), look).drawings.into_iter().filter_map(|drawing| drawing.slicer).map(|slicer| {
        let look = slicer.look;
        let item = |place: usize| {
            let item = &look.items[place];
            format!("{} {} {}", item.fill, item.border, item.text)
        };
        format!("{} {} | {} | {} | {}", look.border, look.header_line, item(0), item(1), item(2))
    }).collect();
    let (light, dark) = ("FFFFFF CCCCCC 000000", "C0C0C0 C0C0C0 000000");
    let accents = [
        ("156082", "83CCEB", "C0E6F5", "104861"), ("E97132", "F7C7AC", "FBE2D5", "BE5014"), ("196B24", "83E28E", "C1F0C8", "12501A"),
        ("0F9ED5", "94DCF8", "CAEDFB", "0C769E"), ("A02B93", "E49EDD", "F2CEEF", "782170"), ("4EA72E", "B5E6A2", "DAF2D0", "3C7D22"),
    ];
    let mut expected: Vec<String> = accents.iter().map(|(plain, lighter, lightest, _)| {
        format!("{plain} {plain} | {lighter} 999999 000000 | {lightest} CCCCCC 828282 | {light}")
    }).collect();
    expected.extend(accents.iter().map(|(plain, lighter, _, darker)| {
        format!("{plain} {plain} | {plain} {plain} FFFFFF | {lighter} {lighter} {darker} | {dark}")
    }));
    expected.push(format!("808080 A6A6A6 | BFBFBF 999999 000000 | D9D9D9 CCCCCC 000000 | {light}"));
    expected.push("4F81BD 4F81BD | A6BDE0 999999 000000 | D3E1F5 CCCCCC 828282 | E9ECEF CCCCCC 000000".into());
    assert_eq!(drawn, expected);
}

/// Fill Effects: two colors run into each other in cells, in a shape and in every part of a chart that has an inside, all
/// ways it offers, and the saved file has them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__two_colors_run_into_each_other_in_cells_shapes_and_charts() {
    use base64::Engine as _;
    use calc_skin::{BlendStyle as Style, CellFormatting, ChartLook as Look, ChartPart as Part, ColorBlend, DrawingEdit, FormatColor, NewDrawing};
    let runtime = calc_host::automation::HostRuntime::new();
    let open = |bytes: Vec<u8>| {
        let session = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let session = std::rc::Rc::new(std::cell::RefCell::new(session));
        let issued = runtime.adopt(session.clone());
        let host = SkinHost::attach(runtime.clone(), issued, false, calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local())).unwrap();
        let sheet = Sheet::of(session.borrow().host().sheets()[0].id());
        (session, host, sheet)
    };
    let (session, host, sheet) = open(blank_package());
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let number = std::cell::Cell::new(0);
    let run = |change: ModelChange| {
        number.set(number.get() + 1);
        let stamp = connection.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        let done = connection.commit(revised(number.get(), stamp, change));
        while host.advance() {}
        done
    };
    for (row, column, text) in [(1, 1, "North"), (1, 2, "South"), (2, 1, "3"), (2, 2, "4"), (3, 1, "5"), (3, 2, "2")] {
        run(ModelChange::Enter { at: at(row, column), text: text.into(), over: false }).unwrap();
    }
    run(ModelChange::InsertChart { selected: Area(at(1, 1), at(3, 2)), chart: ChartChoice::Column, shown: Area(at(6, 1), at(30, 12)), by_rows: None }).unwrap();
    let frame = ObjectFrame::Absolute { x: 700., y: 40., width: 96., height: 48. };
    run(ModelChange::InsertDrawing { sheet, drawing: NewDrawing::Shape { geometry: "rect".into(), caption: "Box".into() }, frame }).unwrap();
    let shape = read_objects(&connection, sheet).drawings[0].name.clone();
    let SourceRef::Object { name, .. } = read_objects(&connection, sheet).charts[0].source.clone() else { panic!("a chart is an object") };
    let edit = |change| run(ModelChange::ChangeChart { sheet, name: name.clone(), change });
    edit(ChartEdit::Title(Some("Sales".into()))).unwrap();
    edit(ChartEdit::Labels(Some(LabelPlace::OutsideEnd))).unwrap();

    // Each part, the shape and a cell have a blend of their own.
    let (red, blue) = (FormatColor::Rgb([0xC1, 0x02, 0x03]), FormatColor::Rgb([0x01, 0x02, 0xC3]));
    let styles = [Style::Horizontal, Style::Vertical, Style::DiagonalUp, Style::DiagonalDown, Style::FromCorner, Style::FromCenter];
    let blends: Vec<_> = styles.into_iter().flat_map(|style| (1..=4).map(move |variant| ColorBlend { first: red, second: blue, style, variant })).collect();
    let picture = |of: &_, sheet| {
        let chart = read_objects(of, sheet).charts.pop().unwrap();
        let url = chart.image.data_url;
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(url.split_once("base64,").unwrap().1).unwrap()).unwrap()
    };
    let parts = [None, Some(Part::Title), Some(Part::Legend), Some(Part::PlotArea), Some(Part::Series(0)), Some(Part::Point { series: 1, point: 1 }), Some(Part::Labels(0))];
    let plain = picture(&connection, sheet);
    for (index, blend) in blends.iter().enumerate() {
        let part = parts[index % parts.len()];
        edit(ChartEdit::Look { part, look: Look::Blend(*blend) }).unwrap_or_else(|refused| panic!("{part:?} {blend:?}: {refused:?}"));
        let drawn = picture(&connection, sheet);
        assert!(drawn != plain && drawn.contains("Gradient id=\"gradient-") && drawn.contains("#C10203") && drawn.contains("#0102C3"), "{part:?} {blend:?}: {drawn}");
        run(ModelChange::ChangeDrawings { sheet, names: vec![shape.clone()], change: DrawingEdit::Blend(*blend) }).unwrap();
        let cell = at(index as u32 + 1, 9);
        run(ModelChange::FormatCells { areas: vec![Area(cell, cell)], format: Box::new(CellFormatting { blend: Some(*blend), ..Default::default() }) }).unwrap();
    }
    // One from a corner begins there.
    edit(ChartEdit::Look { part: None, look: Look::Blend(ColorBlend { first: red, second: blue, style: Style::FromCorner, variant: 4 }) }).unwrap();
    assert!(picture(&connection, sheet).contains("cx=\"1\" cy=\"1\" r=\"1.4142\""));
    let theme = ColorBlend { first: FormatColor::Theme { index: 0, tint: 0 }, second: FormatColor::Theme { index: 4, tint: -16_384 }, style: Style::Vertical, variant: 1 };
    edit(ChartEdit::Look { part: Some(Part::PlotArea), look: Look::Blend(theme) }).unwrap();
    assert!(edit(ChartEdit::Look { part: Some(Part::Title), look: Look::Blend(ColorBlend { variant: 5, ..theme }) }).is_err());
    assert!(edit(ChartEdit::Look { part: Some(Part::Title), look: Look::Blend(ColorBlend { first: FormatColor::Automatic, ..theme }) }).is_err());
    let axis = read_objects(&connection, sheet).charts[0].design.as_ref().unwrap().axes[0].id;
    assert!(edit(ChartEdit::Look { part: Some(Part::Axis(axis)), look: Look::Blend(theme) }).is_err(), "a line has no inside");

    let read = |of: &_, sheet: Sheet, row: u32| {
        let cell = Key(sheet.0, sheet.1, row, 9);
        ask(of, query::CellFormatFor { areas: vec![Area(cell, cell)], active: cell }).common
    };
    let mut bytes = Vec::new();
    session.borrow_mut().save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
    let (_, second, there) = open(bytes);
    let again = port(&second);
    assert_eq!(picture(&again, there), picture(&connection, sheet), "saved and opened again");
    let look = |of: &_, sheet| read_objects(of, sheet).drawings[0].appearance.clone().unwrap().gradient;
    assert!(look(&connection, sheet).is_some());
    assert_eq!(look(&again, there), look(&connection, sheet));
    for (index, blend) in blends.iter().enumerate() {
        for (of, sheet) in [(&connection, sheet), (&again, there)] {
            // What a file can't tell apart is said the first way: from the second color and back is from the first with the colors changed over.
            let there = blend.variant == 4 && blend.style != Style::FromCorner || blend.variant == 2 && blend.style == Style::FromCenter;
            let expected = if there { ColorBlend { first: blend.second, second: blend.first, variant: blend.variant - 1, ..*blend } } else { *blend };
            assert_eq!(read(of, sheet, index as u32 + 1).blend, Some(expected));
        }
    }
    // A plain color takes its place, and No Color takes it away.
    let fill = |fill_color| run(ModelChange::FormatCells { areas: vec![Area(at(1, 9), at(1, 9))], format: Box::new(CellFormatting { fill_color: Some(fill_color), ..Default::default() }) }).unwrap();
    fill(blue);
    let held = read(&connection, sheet, 1);
    assert_eq!((held.blend, held.fill_color), (None, Some(blue)));
    connection.run(Operation::Undo).unwrap();
    assert_eq!(read(&connection, sheet, 1).blend, Some(blends[0]));
    fill(FormatColor::Automatic);
    assert_eq!(read(&connection, sheet, 1).blend, None);
}

/// The Model map's memory: two registers that take turns, so the value of the tick before stands still while the
/// next is worked out. Two stocks that read each other step together, whatever the order of their cells, and to the
/// last bit; calculating again in the same tick changes nothing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn registers_that_take_turns_keep_the_value_of_the_tick_before() {
    use std::time::Duration;

    for order in [[0, 1, 2, 3, 4, 5, 6, 7], [7, 6, 5, 4, 3, 2, 1, 0], [3, 0, 7, 1, 6, 2, 5, 4]] {
        let (host, sheet) = workbook();
        host.enable_model_clock();
        let port = port(&host);
        let at = |row: u32| Key(sheet.0, sheet.1, row, 2);
        let mut id = 0;
        let mut put = |changes: Vec<Change>| {
            id += 1;
            let mut batch = batch(id, changes);
            batch.base = Some(port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
            port.commit(batch).unwrap();
            while host.advance() {}
        };
        let choice = IterationChoice { enabled: true, max_iterations: 100, max_change_bits: 1e-300f64.to_bits() };
        put(vec![
            Change::Model(ModelChange::Iteration(choice)),
            enter(at(1), "10"), enter(at(2), "FALSE"), enter(at(3), "0"), enter(at(4), "0"), enter(at(6), "FALSE"),
        ]);
        assert_eq!(ask(&port, query::Summary).iteration, Some(choice));
        put(vec![enter(at(5), r#"=RTD("DnaCalc.Clock",,"m","tick",B1,AND(B2,NOT(B6)),B3,B4)"#)]);
        let [x, x_next, x_odd, x_even, y, y_next, y_odd, y_even] = order.map(|place| 10 + place);
        let now = |start: &str, odd: u32, even: u32| format!("=IF(B5=0,{start},IF(ISODD(B5),B{even},B{odd}))");
        let odd = |next: u32, odd: u32| format!("=IF(ISODD(B5),B{next},B{odd})");
        let even = |next: u32, even: u32| format!("=IF(ISODD(B5),B{even},B{next})");
        for (row, formula) in [
            (x, now("10", x_odd, x_even)),
            (y, now("5", y_odd, y_even)),
            (x_next, format!("=B{x}+0.1*(1.1*B{x}-0.4*B{x}*B{y})")),
            (y_next, format!("=B{y}+0.1*(0.1*B{x}*B{y}-0.4*B{y})")),
            (x_odd, odd(x_next, x_odd)),
            (x_even, even(x_next, x_even)),
            (y_odd, odd(y_next, y_odd)),
            (y_even, even(y_next, y_even)),
        ] {
            put(vec![enter(at(row), &formula)]);
        }
        let read = |row: u32| {
            let area = Area(at(row), at(row));
            let answer = ask(&port, query::Cells { interest: Interest::Area(area) });
            match answer.cells[0].shown.value {
                RawValue::Number { bits } => f64::from_bits(bits),
                ref other => panic!("row {row}: {other:?}"),
            }
        };
        put(vec![enter(at(2), "TRUE")]);
        let (mut prey, mut hunters) = (10.0f64, 5.0f64);
        for tick in 1..=40 {
            assert!(host.advance_model_clock(Duration::from_millis(100)));
            while host.advance() {}
            (prey, hunters) = (
                prey + 0.1 * (1.1 * prey - 0.4 * prey * hunters),
                hunters + 0.1 * (0.1 * prey * hunters - 0.4 * hunters),
            );
            if tick % 7 == 0 {
                put(vec![enter(at(8), &tick.to_string())]);
                port.run(Operation::CalculateFull).unwrap();
                while host.advance() {}
            }
            assert_eq!((read(5), read(x), read(y)), (f64::from(tick), prey, hunters), "{order:?}");
        }
        // The clock stops itself in the tick in which its condition holds.
        put(vec![enter(at(6), "=B5>=43")]);
        for _ in 0..6 {
            host.advance_model_clock(Duration::from_millis(100));
            while host.advance() {}
        }
        assert_eq!(read(5), 43.0);
        put(vec![enter(at(2), "FALSE"), enter(at(4), "1")]);
        assert_eq!((read(5), read(x), read(y)), (0.0, 10.0, 5.0));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_hul4_a_formula_says_which_way_it_answers_to_a_cell() {
    use calc_skin::Response::{self, Falls, Rises, Stays, Unknown};
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    // Level, Goal and Loss in A1:A3, a word in A4.
    let mut first = batch(1, vec![enter(at(1, 1), "50"), enter(at(2, 1), "70"), enter(at(3, 1), "-2"), enter(at(4, 1), "word"), enter(at(5, 1), "=A1*2")]);
    first.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    connection.commit(first).unwrap();
    while host.advance() {}
    let formulas: &[(&str, Response)] = &[
        ("=(A2-A1)/4", Falls),
        ("=A1*5%", Rises),
        ("=A1*A3", Falls),
        ("=A2/A1", Falls),
        ("=MAX(0,A2-A1)", Falls),
        ("=MAX(0,A1-A2)", Stays),
        ("=-A1^2", Rises),
        ("=A2*2", Stays),
        ("=IF(A1>3,A1,-A1)", Rises),
        ("=SUM(A1:A3)", Rises),
        ("=INDEX(A1:A3,2)-OFFSET(A2,-1,0)", Falls),
        ("=LET(gap,A2-A1,gap*gap)", Falls),
        ("=VLOOKUP(70,A2:B3,1)+A1+A2-A1", Stays),
        ("=A1&\"\"", Unknown),
        ("=RAND()+A1", Unknown),
        // Only what the cell does to this formula itself, and not what it does to A5.
        ("=A5-A1", Falls),
    ];
    let mut second = batch(2, formulas.iter().zip(1..).map(|((formula, _), row)| enter(at(row, 4), formula)).collect());
    second.base = Some(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    connection.commit(second).unwrap();
    while host.advance() {}
    let before = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    let ask = |of: Vec<(Key, Key)>| connection.ask(query::ResponsesOf { of }.request(), BUDGET).map(|answer| query::ResponsesOf::decode(answer).unwrap().body);
    let answers = ask((1..=formulas.len() as u32).map(|row| (at(row, 4), at(1, 1))).collect()).unwrap();
    for ((formula, expected), answer) in formulas.iter().zip(answers) {
        assert_eq!(answer, *expected, "{formula}");
    }
    // A word has no small rise, and a value answers to nothing.
    assert_eq!(ask(vec![(at(1, 4), at(4, 1)), (at(1, 1), at(2, 1))]).unwrap(), [Unknown, Unknown]);
    assert_eq!(connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp, before, "asking changes nothing");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_if_puts_the_end_of_the_longest_calculation_first() {
    let (host, sheet) = localized_workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let cells = [
        // Three totals of one step each.
        (1, 1, "7"), (2, 1, "=A1+1"), (3, 1, "=A1+2"), (4, 1, "=A1+3"),
        (1, 2, "5"), (2, 2, "=B1*2"), (3, 2, "=SUM(B1:B2)"), (4, 2, "=B3-1"),
        // One formula for three years: its last cell stands for the row.
        (6, 1, "=$B$2*3"), (6, 2, "=$B$2*3"), (6, 3, "=$B$2*3"),
        // The formula of a circle ends there.
        (1, 3, "=C2+B1"), (2, 3, "=C1"), (3, 3, "=C2"),
    ];
    connection.commit(batch(1, cells.map(|(row, column, text)| enter(at(row, column), text)).into())).unwrap();
    let drivers = ask(&connection, query::DriversOf { scope: SourceRef::Workbook });
    let cells = |list: &[Driver]| list.iter().map(|driver| driver.at).collect::<Vec<_>>();
    assert_eq!(cells(&drivers.inputs), [at(1, 1), at(1, 2)]);
    let results = cells(&drivers.results);
    let circle = |at: &&Key| at.3 == 3 && at.2 < 4;
    assert_eq!(
        results.iter().filter(|at| !circle(at)).copied().collect::<Vec<_>>(),
        [at(4, 2), at(6, 3), at(4, 1), at(3, 1), at(2, 1), at(6, 2), at(6, 1)],
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_if_finds_inputs_and_results_tries_values_and_keeps_cases() {
    let (host, sheet) = localized_workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let text = |text: &str| RawValue::Text(text.encode_utf16().collect());
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };
    let cells = [
        (1, 1, "Loan"), (1, 2, "1000"), (2, 1, "Rate:"), (2, 2, "5%"), (3, 1, "Product"), (3, 2, "House"),
        (4, 2, "2026"), (4, 3, "2027"),
        (5, 1, "Interest"), (5, 2, "=B1*B2"), (5, 3, "=B5*2"), (6, 1, "Check"), (6, 2, "=IF(C5>0,\"ok\",\"low\")"),
        (7, 1, "Unused"), (7, 2, "9"),
    ];
    connection.commit(batch(1, cells.map(|(row, column, text)| enter(at(row, column), text)).into())).unwrap();
    let drivers = ask(&connection, query::DriversOf { scope: SourceRef::Workbook });
    let told = |list: &[Driver]| list.iter().map(|driver| (driver.at, driver.label.clone().unwrap_or_default())).collect::<Vec<_>>();
    assert_eq!(told(&drivers.inputs), [(at(1, 2), "Loan".into()), (at(2, 2), "Rate".into())]);
    // The check reads the interest of 2027 and gives a text, so that interest is still a last result.
    assert_eq!(told(&drivers.results), [(at(5, 3), "Interest, 2027".into())]);

    let answers = ask(&connection, query::TrialsOf {
        states: vec![vec![], vec![(at(2, 2), number(0.075))], vec![(at(1, 2), text("much"))], vec![(at(2, 2), RawValue::Blank)]],
        results: vec![at(2, 2), at(5, 3), at(6, 2)],
        calls: false,
        anyway: false,
    });
    let shows = |value, text: &str| TrialAnswer::Shows { value, text: text.into() };
    assert_eq!(answers[0], [shows(number(0.05), "5%"), shows(number(100.), "100"), shows(text("ok"), "ok")]);
    assert_eq!(answers[1], [shows(number(0.075), "8%"), shows(number(150.), "150"), shows(text("ok"), "ok")]);
    assert_eq!(answers[2][1], shows(RawValue::Error("#VALUE!".into()), "#VALUE!"));
    assert_eq!(answers[3][2], shows(text("low"), "low"));
    let too_many = WorkbookQuery::Trials { states: vec![vec![]; MOST_TRIALS], results: vec![at(5, 3), at(6, 2)], calls: false, anyway: false };
    assert!(matches!(connection.ask(too_many, BUDGET), Err(Refusal::OverBudget { .. })));

    let commit = |seq, change| {
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        connection.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(seq, vec![Change::Model(change)]) })
    };
    let scenario = ScenarioRef { sheet, name: "Dear".into() };
    let values = vec![(at(2, 2), number(0.075)), (at(3, 2), text("Flat"))];
    commit(2, ModelChange::SaveScenarioValues { scenario: scenario.clone(), values: values.clone() }).unwrap();
    let cases = || ask(&connection, query::ScenarioCasesOf { sheet });
    assert_eq!((cases()[0].scenario.name.as_str(), &cases()[0].values), ("Dear", &values));
    assert_eq!(ask(&connection, query::DriversOf { scope: SourceRef::Workbook }), drivers, "the cells keep their values");
    let other = vec![(at(2, 2), number(0.1))];
    commit(3, ModelChange::EditScenario { scenario: scenario.clone(), change: ScenarioChange::Values { values: other.clone() } }).unwrap();
    assert_eq!(cases()[0].values, other);
    connection.run(Operation::Undo).unwrap();
    assert_eq!(cases()[0].values, values);
    commit(4, ModelChange::ShowScenario { scenario: scenario.clone() }).unwrap();
    let shown = ask(&connection, query::TrialsOf { states: vec![vec![]], results: vec![at(5, 3), at(3, 2)], calls: false, anyway: false });
    assert_eq!(shown[0], [shows(number(150.), "150"), shows(text("Flat"), "Flat")]);
    assert!(commit(5, ModelChange::SaveScenarioValues { scenario, values }).is_err(), "the name is taken");
    let formula = ScenarioRef { sheet, name: "Formula".into() };
    assert!(commit(6, ModelChange::SaveScenarioValues { scenario: formula, values: vec![(at(5, 2), number(1.))] }).is_err());
}

/// A scenario keeps what it recorded also when a later validation rule would refuse it. Only a changed value is judged, and
/// What-if hears that a cell takes whole numbers.
#[test]
fn a_scenario_keeps_a_value_that_a_later_rule_refuses() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };
    let seq = std::cell::Cell::new(0);
    let commit = |change| {
        seq.set(seq.get() + 1);
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        connection.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(seq.get(), vec![Change::Model(change)]) })
    };
    for (row, column, text) in [(1, 1, "Beds"), (1, 2, "7"), (2, 1, "Price"), (2, 2, "30"), (3, 1, "Income"), (3, 2, "=B1*B2")] {
        commit(ModelChange::Enter { at: at(row, column), text: text.into(), over: false }).unwrap();
    }
    let scenario = ScenarioRef { sheet, name: "Wet".into() };
    commit(ModelChange::SaveScenarioValues { scenario: scenario.clone(), values: vec![(at(1, 2), number(7.5)), (at(2, 2), number(30.))] }).unwrap();
    commit(ModelChange::SetValidationRule {
        selected: Area(at(1, 2), at(1, 2)),
        rule: Box::new(calc_skin::ValidationRule {
            allow: calc_skin::ValidationAllow::WholeNumber, first: "1".into(), second: "9".into(), ..Default::default()
        }),
    }).unwrap();
    let whole: Vec<_> = ask(&connection, query::DriversOf { scope: SourceRef::Workbook }).inputs.iter().map(|input| (input.at, input.whole)).collect();
    assert_eq!(whole, [(at(1, 2), true), (at(2, 2), false)]);
    let cases = || ask(&connection, query::ScenarioCasesOf { sheet })[0].values.clone();
    let values = |beds, price| vec![(at(1, 2), number(beds)), (at(2, 2), number(price))];
    assert_eq!(cases(), values(7.5, 30.));
    let edit = |values| commit(ModelChange::EditScenario { scenario: scenario.clone(), change: ScenarioChange::Values { values } });
    edit(values(7.5, 35.)).unwrap();
    assert_eq!(cases(), values(7.5, 35.));
    assert!(edit(values(6.5, 35.)).is_err());
    assert_eq!(cases(), values(7.5, 35.));
}

/// What-if shows the scenarios of one name as one case, whatever their capitals. The case is changed and deleted under one
/// spelling on every worksheet.
#[test]
fn a_scenario_is_found_whatever_its_capitals() {
    let (host, sheet) = workbook();
    let connection = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };
    let seq = std::cell::Cell::new(0);
    let commit = |change| {
        seq.set(seq.get() + 1);
        let stamp = connection.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        connection.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(seq.get(), vec![Change::Model(change)]) })
    };
    let named = |name: &str| ScenarioRef { sheet, name: name.into() };
    let edit = |name: &str, change| commit(ModelChange::EditScenario { scenario: named(name), change });
    let cases = || ask(&connection, query::ScenarioCasesOf { sheet }).into_iter().map(|case| (case.scenario.name, case.values)).collect::<Vec<_>>();
    let values = |value| vec![(at(2, 2), number(value))];
    for (held, asked) in [("best", "Best"), ("Été", "ÉTÉ")] {
        commit(ModelChange::SaveScenarioValues { scenario: named(held), values: values(1.) }).unwrap();
        edit(asked, ScenarioChange::Values { values: values(2.) }).unwrap();
        assert_eq!(cases(), [(held.to_owned(), values(2.))], "it keeps its own spelling");
        commit(ModelChange::ShowScenario { scenario: named(asked) }).unwrap();
        // A new spelling is a new name, also when it is the one that was asked for.
        edit(asked, ScenarioChange::Rename { to: asked.into() }).unwrap();
        assert_eq!(cases(), [(asked.to_owned(), values(2.))]);
        edit(held, ScenarioChange::Remove).unwrap();
        assert_eq!(cases(), []);
    }
    assert!(edit("Best", ScenarioChange::Remove).is_err());
}

/// Native-only: a page's field shows the same cell whatever happens to the rows, columns and names around it.
#[test]
fn the_address_that_a_document_keeps_beside_an_anchor_goes_where_the_anchor_goes() {
    use calc_skin::{DeleteShift, InsertShift, TableEdit};
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let area = |first: (u32, u32), last: (u32, u32)| Area(at(first.0, first.1), at(last.0, last.1));
    let sequence = std::cell::Cell::new(0);
    let commit = |changes: Vec<Change>| {
        sequence.set(sequence.get() + 1);
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        operator.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(sequence.get(), changes) }).unwrap();
        while host.advance() {}
    };
    let anchor = |id| calc_skin::AnchorId(NonZeroU128::new(id).unwrap());
    commit(vec![enter(at(1, 4), "Item"), enter(at(2, 4), "Pen")]);
    commit(vec![Change::Model(ModelChange::CreateTable { selected: area((1, 4), (2, 4)), headers: true, style: None, name: Some("Items".into()) })]);
    let kept = |[cell, range, table]: [&str; 3]| serde_json::json!({
        "root": { "children": [
            { "bind": { "value": { "anchor": anchor(1), "address": cell } } },
            { "bind": { "rows": { "anchor": anchor(2), "address": range }, "all": { "anchor": anchor(3), "address": table } } },
        ] },
        // The Notebook keeps an anchor as the item's own ID.
        "items": [{ "id": anchor(1), "kind": "control", "address": cell }],
        // An address of nothing that is anchored, and one that isn't what the anchor stands on, stay as they are.
        "other": [{ "address": cell_of_nothing() }, { "anchor": anchor(1), "address": "Sheet1!Z99" }],
    });
    fn cell_of_nothing() -> &'static str { "Nowhere!B5" }
    let bind = |id, source| Change::Presentation(PresentationChange::Bind { anchor: anchor(id), source });
    let first = ["Sheet1!B5", "Sheet1!B5:C6", "Items[#All]"];
    commit(vec![
        enter(at(5, 2), "Total"),
        bind(1, target(at(5, 2))),
        bind(2, SourceRef::Cells { sheet, areas: vec![area((5, 2), (6, 3))] }),
        bind(3, SourceRef::Table { name: "Items".into(), part: calc_skin::TablePart::All }),
        Change::Presentation(PresentationChange::CreateDoc {
            doc: DocId(NonZeroU128::new(9).unwrap()), expect_view_rev: None, view: ViewId("forms".into()), sheet: None, schema: 1, body: kept(first),
        }),
    ]);
    let follows = |what: &str, now: [&str; 3], other: serde_json::Value| {
        let mut body = kept(now);
        body["other"] = other;
        assert_eq!(ask(&operator, query::ViewPartOf).documents[0].body, body, "{what}");
        for (id, address) in (1..).zip(now) {
            let bound = Bound { anchor: anchor(id), address: address.into() };
            assert!(operator.ask(query::ResolveBound { bound }.request(), BUDGET).is_ok(), "{what}: {address}");
        }
    };
    let same = kept(first)["other"].clone();
    follows("at first", first, same.clone());
    let insert = |shift| ModelChange::InsertCells { selected: area((2, 1), (3, 1)), shift };
    let delete = |shift| ModelChange::DeleteCells { selected: area((2, 1), (3, 1)), shift };
    let of_the_new_name = serde_json::json!([{ "address": "Nowhere!B5" }, { "anchor": anchor(1), "address": "'Year 2'!Z99" }]);
    for (what, change, now, other) in [
        ("rows inserted", insert(InsertShift::EntireRow), ["Sheet1!B7", "Sheet1!B7:C8", first[2]], &same),
        ("a column inserted", insert(InsertShift::EntireColumn), ["Sheet1!C5", "Sheet1!C5:D6", first[2]], &same),
        ("a column deleted", delete(DeleteShift::EntireColumn), ["Sheet1!A5", "Sheet1!A5:B6", first[2]], &same),
        ("a row inserted within", ModelChange::InsertCells { selected: area((6, 1), (6, 1)), shift: InsertShift::EntireRow }, ["Sheet1!B5", "Sheet1!B5:C7", first[2]], &same),
        ("rows deleted", ModelChange::DeleteCells { selected: area((3, 1), (4, 1)), shift: DeleteShift::EntireRow }, ["Sheet1!B3", "Sheet1!B3:C4", first[2]], &same),
        ("cells pushed down", ModelChange::InsertCells { selected: area((3, 2), (4, 3)), shift: InsertShift::Down }, ["Sheet1!B7", "Sheet1!B7:C8", first[2]], &same),
        ("cells moved", ModelChange::MoveRange { from: area((5, 2), (6, 3)), to: area((9, 5), (10, 6)), alert_before_overwriting: false }, ["Sheet1!E9", "Sheet1!E9:F10", first[2]], &same),
        ("a worksheet renamed", ModelChange::RenameSheet { sheet, name: "Year 2".into() }, ["'Year 2'!B5", "'Year 2'!B5:C6", first[2]], &of_the_new_name),
        ("a table renamed", ModelChange::ChangeTable { at: at(1, 4), change: TableEdit::Rename("Stock".into()) }, [first[0], first[1], "Stock[#All]"], &same),
    ] {
        commit(vec![Change::Model(change)]);
        follows(what, now, other.clone());
        operator.run(Operation::Undo).unwrap();
        while host.advance() {}
        follows(&format!("{what}, undone"), first, same.clone());
        operator.run(Operation::Redo).unwrap();
        while host.advance() {}
        follows(&format!("{what}, done again"), now, other.clone());
        operator.run(Operation::Undo).unwrap();
        while host.advance() {}
    }
    // The cell itself deleted: nothing takes its place in the field, and Undo brings it back.
    commit(vec![Change::Model(ModelChange::DeleteCells { selected: area((5, 1), (5, 1)), shift: DeleteShift::EntireRow })]);
    let gone = Bound { anchor: anchor(1), address: "Sheet1!B5".into() };
    assert!(operator.ask(query::ResolveBound { bound: gone }.request(), BUDGET).is_err());
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    follows("the cell deleted, undone", first, same);
}

/// The entry form of an App: a row under the table with what it holds is one change. The column's formula fills
/// itself in, its data validation judges the entry, and a view of the whole table takes the row in.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_new_table_row_with_its_entries_is_one_change_that_a_view_of_the_table_follows() {
    use calc_skin::{TableEdit, TableOption, TableShift, ValidationAllow, ValidationRule};
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let sequence = std::cell::Cell::new(0);
    let commit = |changes: Vec<Change>| {
        sequence.set(sequence.get() + 1);
        let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let result = operator.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(sequence.get(), changes) });
        while host.advance() {}
        result
    };
    let texts = |row| ask(&operator, query::Cells { interest: Interest::Area(Area(at(row, 1), at(row, 3))) })
        .cells.iter().map(|cell| cell.text.clone()).collect::<Vec<_>>();
    let anchor = |id| calc_skin::AnchorId(std::num::NonZeroU128::new(id).unwrap());
    let seen = || {
        let source = ask(&operator, query::ResolveBound { bound: Bound { anchor: anchor(7), address: "Table1[#All]".into() } });
        let window = calc_skin::RowWindow { offset: 0, limit: 99 };
        ask(&operator, query::Rows { source, filter: vec![], sort: vec![], window }).matched_rows
    };
    commit(["Area", "Qty", "Double"].iter().zip(1..).map(|(text, column)| enter(at(1, column), text))
        .chain([enter(at(2, 1), "East"), enter(at(2, 2), "4")]).collect()).unwrap();
    commit(vec![Change::Model(ModelChange::CreateTable { selected: Area(at(1, 1), at(2, 3)), headers: true, style: None, name: None })]).unwrap();
    commit(vec![enter(at(2, 3), "=[@Qty]*2")]).unwrap();
    let whole = ValidationRule { allow: ValidationAllow::WholeNumber, first: "1".into(), second: "9".into(), ..Default::default() };
    commit(vec![Change::Model(ModelChange::SetValidationRule { selected: Area(at(2, 2), at(2, 2)), rule: Box::new(whole) })]).unwrap();
    let format = CellFormatting { number_format: Some("@".into()), ..Default::default() };
    commit(vec![Change::Model(ModelChange::FormatCells { areas: vec![Area(at(2, 1), at(2, 1))], format: Box::new(format) })]).unwrap();
    commit(vec![Change::Presentation(PresentationChange::Bind {
        anchor: anchor(7),
        source: SourceRef::Table { name: "Table1".into(), part: calc_skin::TablePart::All },
    })]).unwrap();

    let grow = |to: u32| Change::Model(ModelChange::ChangeTable { at: at(1, 1), change: TableEdit::Resize(Area(at(1, 1), at(to, 3))) });
    let refused = commit(vec![grow(3), enter(at(3, 1), "West"), enter(at(3, 2), "50")]).unwrap_err();
    assert!(matches!(&refused, Refusal::Validation { target: SourceRef::Cells { areas, .. }, .. } if areas[..] == [Area(at(3, 2), at(3, 2))]), "{refused:?}");
    assert_eq!(texts(3), Vec::<String>::new());
    // The first column holds text, so the zeros stay.
    commit(vec![grow(3), enter(at(3, 1), "007"), enter(at(3, 2), "5")]).unwrap();
    assert_eq!(texts(3), ["007", "5", "10"]);
    assert_eq!(seen(), 3);
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!((texts(3), seen()), (Vec::new(), 2));
    operator.run(Operation::Redo).unwrap();
    while host.advance() {}
    assert_eq!(seen(), 3);

    // Over a total row the table makes room.
    commit(vec![Change::Model(ModelChange::ChangeTable { at: at(2, 1), change: TableEdit::Set { option: TableOption::TotalRow, on: true } })]).unwrap();
    assert_eq!(seen(), 4);
    // What an App shows of a cell under the table goes down with the cell, and so does the address its page keeps.
    let document = DocId(std::num::NonZeroU128::new(9).unwrap());
    let page = |address: &str| serde_json::json!({ "root": { "bind": { "value": { "anchor": anchor(8), "address": address } } } });
    commit(vec![
        enter(at(6, 1), "Note"),
        Change::Presentation(PresentationChange::Bind { anchor: anchor(8), source: target(at(6, 1)) }),
        Change::Presentation(PresentationChange::CreateDoc { doc: document, expect_view_rev: None, view: ViewId("forms".into()), sheet: None, schema: 1, body: page("Sheet1!A6") }),
    ]).unwrap();
    let kept = || ask(&operator, query::ViewPartOf).documents[0].body.clone();
    let under = |address: &str| operator.ask(query::ResolveBound { bound: Bound { anchor: anchor(8), address: address.into() } }.request(), BUDGET).is_ok();
    let below = || Change::Model(ModelChange::ShiftTable { selected: Area(at(3, 1), at(3, 1)), shift: TableShift::RowBelow });
    assert!(matches!(commit(vec![below(), enter(at(4, 2), "60")]), Err(Refusal::Validation { .. })));
    commit(vec![below(), enter(at(4, 1), "North"), enter(at(4, 2), "6")]).unwrap();
    assert_eq!(texts(4), ["North", "6", "12"]);
    assert_eq!(seen(), 5);
    assert_eq!(texts(7), ["Note"]);
    assert_eq!((under("Sheet1!A6"), under("Sheet1!A7"), kept()), (false, true, page("Sheet1!A7")));
    operator.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!((texts(6), under("Sheet1!A6"), kept()), (vec!["Note".to_owned()], true, page("Sheet1!A6")));
}

/// Find looks in a formula as the formula bar shows it, with the `@` of an ordinary one, and Replace leaves what stands
/// around the text it changes (find-total and replace-price of the reviewer's findings).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn find_and_replace_work_on_the_formula_that_is_shown() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let (one, all) = (at(3, 6), at(3, 7));
    let scope = FindScope { sheet, areas: vec![Area(at(1, 6), at(20, 8))] };
    let options = |text: &str, whole| FindOptions {
        text: text.into(), order: FindOrder::ByRows, within: FindWithin::Sheet,
        look_in: FindLookIn::Formulas, match_case: true, entire_cell: whole,
    };
    let stamp = || operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    let found = |text: &str, whole| {
        let list = ask(&operator, query::FindIn { offset: 0, scope: scope.clone(), options: options(text, whole) });
        list.cells.into_iter().map(|cell| (cell.at, cell.formula, cell.value)).collect::<Vec<_>>()
    };
    let entries = [(2, "7"), (3, "19"), (4, "29")].map(|(row, text)| enter(at(row, 1), text)).to_vec();
    operator.commit(batch(1, entries)).unwrap();
    let mut id = 1;
    let mut commit = |changes: Vec<ModelChange>| {
        id += 1;
        let mut next = revised(id, stamp(), changes[0].clone());
        next.changes = changes.into_iter().map(Change::Model).collect();
        operator.commit(next).unwrap();
        while host.advance() {}
    };
    let typed = |at, text: &str| ModelChange::Enter { at, text: text.into(), over: false };
    for (own, own_shown, every, every_shown) in [
        ("=SUM(@A2:A4*2)+N(\"Old\")", "38", "=SUM(A2:A4*2)+N(\"Old\")", "110"),
        ("=SUM(@$A$2:$A$4*2)+N(\"Old\")", "38", "=SUM($A$2:$A$4*2)+N(\"Old\")", "110"),
        ("=@A2:A4*2+N(\"Old\")", "38", "=SUM(A2:A4)+N(\"Old\")", "55"),
    ] {
        commit(vec![typed(one, own), typed(all, every)]);
        let list = [(one, own.to_owned(), own_shown.to_owned()), (all, every.to_owned(), every_shown.to_owned())];
        assert_eq!(found("Old", false), list);
        assert_eq!(found(own, true), list[..1], "{own}");
        assert_eq!(found(every, true), list[1..], "{every}");
        // The list, one cell after another, then both at once.
        for only in [Some(one), Some(all), None] {
            commit(vec![typed(one, own), typed(all, every)]);
            commit(vec![ModelChange::Replace { scope: scope.clone(), options: options("Old", false), replacement: "New".into(), only }]);
            let expected = list.clone().map(|(at, formula, value)| {
                let changed = only.is_none_or(|only| only == at);
                (at, if changed { formula.replace("Old", "New") } else { formula }, value)
            });
            assert_eq!(found("N(", false), expected, "{only:?}");
        }
    }
    // A spill is found by its `#` and an `@` by itself.
    commit(vec![typed(one, "=SEQUENCE(3)"), typed(at(9, 6), "=SUM(F3#)"), typed(all, "=SUM(@A2:A4*2)")]);
    assert_eq!(found("=SUM(F3#)", true), [(at(9, 6), "=SUM(F3#)".to_owned(), "6".to_owned())]);
    assert_eq!(found("@", false), [(all, "=SUM(@A2:A4*2)".to_owned(), "38".to_owned())]);
}

/// Under Manual calculation a copied, filled or sorted formula shows the value of the cell it comes from until it is
/// calculated, as with the workbook's own commands (Excel 16.0.20625.20108, engine case manual-range-ops; manual-sort and
/// manual-fill of the reviewer's findings).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_a_person_fills_pastes_or_sorts_keeps_its_shown_value_in_manual() {
    use calc_skin::{FillDirection, FillHandleChoice, PasteContents, PastePart, RowSort};
    type Commit<'a> = &'a dyn Fn(ModelChange);
    type Copy<'a> = &'a dyn Fn(Area);
    type Seen = ((u32, u32), (u32, u32));
    // What the cells `seen` show after `act` in Manual, after Undo and Redo, and once calculated. A1 becomes 10 before it.
    let check = |name: &str, before: &[(u32, u32, &str)], act: &dyn Fn(Sheet, Commit, Copy), seen: Seen, pending: &[&str], calculated: &[&str]| {
        let (host, sheet) = localized_workbook();
        let operator = port(&host);
        let at = |(row, column)| Key(sheet.0, sheet.1, row, column);
        let sequence = std::cell::Cell::new(0);
        let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let commit = |changes: Vec<Change>| {
            sequence.set(sequence.get() + 1);
            let stamp = stamp();
            operator.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(sequence.get(), changes) })
                .unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"));
            while host.advance() {}
        };
        let run = |operation| {
            operator.run(operation).unwrap();
            while host.advance() {}
        };
        let shown = || ask(&operator, query::Cells { interest: Interest::Area(Area(at(seen.0), at(seen.1))) })
            .cells.iter().map(|cell| cell.text.clone()).collect::<Vec<_>>();
        commit(before.iter().map(|&(row, column, text)| enter(at((row, column)), text)).collect());
        run(Operation::SetCalculation(calc_skin::CalculationMode::Manual));
        commit(vec![enter(at((1, 1)), "10")]);
        let first = std::cell::RefCell::new(Vec::new());
        act(sheet, &|change| {
            first.replace(shown());
            commit(vec![Change::Model(change)]);
        }, &|from| run(Operation::CopyCells { workbook: stamp().workbook, copy: 1, from }));
        assert_eq!(shown(), pending, "{name}");
        run(Operation::Undo);
        assert_eq!(shown(), *first.borrow(), "{name}, undone");
        run(Operation::Redo);
        assert_eq!(shown(), pending, "{name}, redone");
        run(Operation::Calculate { scope: SourceRef::Workbook });
        assert_eq!(shown(), calculated, "{name}, calculated");
    };
    let area = |sheet: Sheet, from: (u32, u32), to: (u32, u32)| Area(Key(sheet.0, sheet.1, from.0, from.1), Key(sheet.0, sheet.1, to.0, to.1));

    let amounts = [(1, 1, "1"), (2, 1, "2"), (3, 1, "3"), (1, 2, "=A1*2")];
    let fills: [(&str, &dyn Fn(Sheet) -> ModelChange); 3] = [
        ("Fill Down", &|s| ModelChange::FillRange { selected: area(s, (1, 2), (3, 2)), direction: FillDirection::Down }),
        ("fill handle", &|s| ModelChange::ExtendFill { from: area(s, (1, 2), (1, 2)), to: area(s, (2, 2), (3, 2)), invert_series: false, lists: vec![] }),
        ("Copy Cells", &|s| ModelChange::ExtendFillWithChoice { from: area(s, (1, 2), (1, 2)), to: area(s, (2, 2), (3, 2)), choice: FillHandleChoice::Copy, lists: vec![] }),
    ];
    for (name, change) in fills {
        check(name, &amounts, &|s, commit, _| commit(change(s)), ((1, 2), (3, 2)), &["2", "2", "2"], &["20", "4", "6"]);
    }

    let special = |transpose, arithmetic| PasteContents::Special { part: PastePart::All, transpose, skip_blanks: false, arithmetic };
    for (name, contents) in [("Paste Formulas", PasteContents::Formulas), ("Paste Special", special(false, None))] {
        check(name, &amounts, &|s, commit, copy| {
            copy(area(s, (1, 2), (1, 2)));
            commit(ModelChange::PasteCopied { copy: 1, to: area(s, (2, 2), (3, 2)), contents: contents.clone() });
        }, ((1, 2), (3, 2)), &["2", "2", "2"], &["20", "4", "6"]);
    }
    let totals = [(1, 1, "1"), (1, 2, "=$A$1*2"), (2, 2, "=$A$1*3"), (1, 4, "5")];
    for (name, contents) in [("Transpose", PasteContents::AllTransposed), ("Paste Special, Transpose", special(true, None))] {
        check(name, &totals, &|s, commit, copy| {
            copy(area(s, (1, 2), (2, 2)));
            commit(ModelChange::PasteCopied { copy: 1, to: area(s, (3, 4), (3, 4)), contents: contents.clone() });
        }, ((3, 4), (3, 5)), &["2", "3"], &["20", "30"]);
    }
    // A sum is another formula than the copied one, and marked cells changed since give what they hold now (Excel 16.0.20729).
    check("Paste Special, Add", &totals, &|s, commit, copy| {
        copy(area(s, (1, 2), (1, 2)));
        commit(ModelChange::PasteCopied { copy: 1, to: area(s, (1, 4), (1, 4)), contents: special(false, Some(calc_skin::PasteArithmetic::Add)) });
    }, ((1, 4), (1, 4)), &["25"], &["25"]);
    check("changed source", &totals, &|s, commit, copy| {
        copy(area(s, (1, 2), (1, 2)));
        commit(ModelChange::Enter { at: Key(s.0, s.1, 1, 2), text: "7".into(), over: false });
        commit(ModelChange::PasteCopied { copy: 1, to: area(s, (1, 4), (1, 4)), contents: PasteContents::Formulas });
    }, ((1, 4), (1, 4)), &["7"], &["7"]);

    let rows = [(1, 1, "3"), (2, 1, "1"), (3, 1, "2"), (1, 2, "=A1*2"), (2, 2, "=A2*2"), (3, 2, "=A3*2")];
    check("Sort", &rows, &|s, commit, _| commit(ModelChange::SortRows {
        selected: area(s, (1, 1), (3, 2)), keys: vec![RowSort { column: 0, descending: false }], header: false, case_sensitive: false, orders: vec![],
    }), ((1, 2), (3, 2)), &["2", "4", "6"], &["2", "4", "20"]);
    check("Put on top", &rows, &|s, commit, _| {
        let fill = CellFormatting { fill_color: Some(FormatColor::Rgb([255, 255, 0])), ..Default::default() };
        commit(ModelChange::FormatCells { areas: vec![area(s, (3, 1), (3, 1))], format: Box::new(fill) });
        commit(ModelChange::SortOnTop { selected: area(s, (1, 1), (3, 2)), at: Key(s.0, s.1, 3, 1), by: CellFilter::Fill });
    }, ((1, 2), (3, 2)), &["4", "6", "2"], &["4", "20", "2"]);
    let table = [(1, 1, "1"), (2, 1, "Key"), (2, 2, "Total"), (3, 1, "3"), (4, 1, "1"), (5, 1, "2"), (3, 2, "=A3*$A$1"), (4, 2, "=A4*$A$1"), (5, 2, "=A5*$A$1")];
    check("Reapply", &table, &|s, commit, _| {
        commit(ModelChange::CreateTable { selected: area(s, (2, 1), (5, 2)), headers: true, style: None, name: None });
        commit(ModelChange::SortRows {
            selected: area(s, (3, 1), (5, 2)), keys: vec![RowSort { column: 0, descending: false }], header: false, case_sensitive: false, orders: vec![],
        });
        commit(ModelChange::SetColumnFilter { at: Key(s.0, s.1, 2, 1), values: vec!["2".into(), "3".into(), "9".into()], blank: false, clear: false });
        commit(ModelChange::Enter { at: Key(s.0, s.1, 3, 1), text: "9".into(), over: false });
        commit(ModelChange::ReapplyFilter { at: Key(s.0, s.1, 2, 1) });
    }, ((3, 2), (5, 2)), &["2", "3", "1"], &["20", "30", "90"]);
}

/// The same on every worksheet of a group.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_fill_on_grouped_sheets_keeps_each_sheets_shown_value_in_manual() {
    let (host, first) = localized_workbook();
    let operator = port(&host);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp(), ModelChange::InsertWorksheetAfter { after: first })).unwrap();
    let sheets = [first, ask(&operator, query::Summary).sheets[1].sheet];
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let commit = |id, changes| {
        let stamp = stamp();
        operator.commit(Batch { workbook: Some(stamp.workbook), base: Some(stamp.model), ..batch(id, changes) }).unwrap();
        while host.advance() {}
    };
    let run = |operation| {
        operator.run(operation).unwrap();
        while host.advance() {}
    };
    commit(2, sheets.iter().zip(["1", "2"]).flat_map(|(&sheet, amount)| [enter(at(sheet, 1, 1), amount), enter(at(sheet, 1, 2), "=$A$1*2")]).collect());
    run(Operation::SetCalculation(calc_skin::CalculationMode::Manual));
    commit(3, sheets.iter().map(|&sheet| enter(at(sheet, 1, 1), "10")).collect());
    commit(4, sheets.iter().map(|&sheet| Change::Model(ModelChange::FillRange {
        selected: Area(at(sheet, 1, 2), at(sheet, 2, 2)), direction: calc_skin::FillDirection::Down,
    })).collect());
    let shown = || sheets.map(|sheet| shown_text(&operator, at(sheet, 2, 2)));
    assert_eq!(shown(), ["2", "4"]);
    run(Operation::Calculate { scope: SourceRef::Workbook });
    assert_eq!(shown(), ["20", "20"]);
}

/// The Model map: a workbook that was saved while its model ran opens with the same figures, and its clock goes on
/// from there. Starting at tick 0 would give the model other results just by opening it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_model_goes_on_from_the_tick_it_was_saved_at() {
    use std::time::Duration;

    let (host, sheet) = workbook();
    host.enable_model_clock();
    let operator = port(&host);
    let at = |sheet: Sheet, row: u32| Key(sheet.0, sheet.1, row, 2);
    let choice = IterationChoice { enabled: true, max_iterations: 100, max_change_bits: 1e-300f64.to_bits() };
    let mut put = |number: u64, changes: Vec<Change>| {
        let mut batch = batch(number, changes);
        batch.base = Some(operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
        operator.commit(batch).unwrap();
        while host.advance() {}
    };
    put(1, vec![
        Change::Model(ModelChange::Iteration(choice)),
        enter(at(sheet, 1), "1"), enter(at(sheet, 2), "FALSE"), enter(at(sheet, 3), "0"), enter(at(sheet, 4), "0"),
    ]);
    put(2, vec![enter(at(sheet, 5), r#"=RTD("DnaCalc.Clock",,"m","tick",B1,B2,B3,B4)"#)]);
    put(3, vec![enter(at(sheet, 6), "=100+B5")]);
    for step in 1..=3 {
        put(3 + step, vec![enter(at(sheet, 3), &step.to_string())]);
    }
    fn read(port: &impl WorkbookPort, key: Key) -> RawValue {
        ask(port, query::Cells { interest: Interest::Area(Area(key, key)) }).cells[0].shown.value.clone()
    }
    let number = |value: f64| RawValue::Number { bits: value.to_bits() };
    assert_eq!((read(&operator, at(sheet, 5)), read(&operator, at(sheet, 6))), (number(3.0), number(103.0)));

    let mut saved = Vec::new();
    host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
    let again = HostSession::open(Arc::new(MemorySource::new(saved)), &OpenPolicy::default(), HostOptions::default()).unwrap();
    let sheet = Sheet::of(again.host().sheets()[0].id());
    let host = SkinHost::new(again);
    host.enable_model_clock();
    while host.advance() {}
    let operator = port(&host);
    assert_eq!((read(&operator, at(sheet, 5)), read(&operator, at(sheet, 6))), (number(3.0), number(103.0)));
    let mut step = batch(1, vec![enter(at(sheet, 3), "4")]);
    step.base = Some(operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.model);
    operator.commit(step).unwrap();
    while host.advance() {}
    assert!(!host.advance_model_clock(Duration::from_secs(5)), "the clock is still paused");
    assert_eq!((read(&operator, at(sheet, 5)), read(&operator, at(sheet, 6))), (number(4.0), number(104.0)));
}

/// A chart's labels may be the results of formulas: they are labels, as typed ones are, and no series of their own.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_takes_texts_that_formulas_give_as_its_labels() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    operator.commit(batch(1, vec![
        enter(at(1, 1), "=\"B\"&\"ay\""), enter(at(1, 2), "=\"Ta\"&\"ken\""),
        enter(at(2, 1), "=\"Bay \"&1"), enter(at(2, 2), "4"), enter(at(3, 1), "=\"Bay \"&2"), enter(at(3, 2), "6"),
    ])).unwrap();
    while host.advance() {}
    let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
    operator.commit(revised(2, stamp, ModelChange::InsertChart {
        selected: Area(at(1, 1), at(3, 2)), chart: ChartChoice::Column, shown: Area(at(5, 1), at(25, 10)), by_rows: None,
    })).unwrap();
    while host.advance() {}
    let chart = host.with_session(SelectionCause::Open, |session| {
        session.host().model().definitions().charts(sheet.id()).to_vec()
    }).remove(0);
    let formula = |data: &Option<calc_doc_model::ChartData>| data.as_ref().and_then(|data| data.formula.clone());
    let series: Vec<_> = chart.plots[0].series.iter()
        .map(|one| (formula(&one.name), formula(&one.categories), formula(&one.values))).collect();
    assert_eq!(series, [(Some("Sheet1!$B$1".into()), Some("Sheet1!$A$2:$A$3".into()), Some("Sheet1!$B$2:$B$3".into()))]);
}

/// Under Manual calculation a page hears at once that every result further on is old, and not only those of the formulas
/// that read the changed cell themselves.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_watched_result_further_on_is_told_old_under_manual_calculation() {
    let (host, sheet) = workbook();
    let port = port(&host);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    port.commit(batch(1, vec![enter(at(1), "4"), enter(at(2), "=A1+1"), enter(at(3), "=A2+1"), enter(at(4), "=A3+1")])).unwrap();
    while host.advance() {}
    host.with_session(SelectionCause::Open, |session| {
        assert!(session.dispatch(calc_host::SkinIntent::SetCalcMode(calc_host::CalcMode::Manual)).accepted());
    });
    let watch = port.watch(WorkbookQuery::Cells { interest: Interest::Area(Area(at(4), at(4))) }, BUDGET).unwrap();
    while port.next_frame().unwrap().is_some() {}
    port.commit(batch(2, vec![enter(at(1), "11")])).unwrap();
    let mut told = false;
    while let Some(frame) = port.next_frame().unwrap() {
        told |= frame.updates.iter().any(|update| matches!(update, Update::Ready { watch: of, .. } if *of == watch));
    }
    assert!(told);
    let cell = ask(&port, query::Cells { interest: Interest::Area(Area(at(4), at(4))) }).cells.remove(0);
    assert!(matches!(cell.shown.provenance, Provenance::Stale { .. }), "{:?}", cell.shown.provenance);
}

/// What a person deletes does not go out with the next copy of the workbook: no cell, no deleted worksheet and no
/// leftover of the file it came from keeps the text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_deleted_text_is_not_in_the_saved_file() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |sheet: Sheet, row, column| Key(sheet.0, sheet.1, row, column);
    let saved = |host: &SkinHost| {
        let mut saved = Vec::new();
        host.with_session(SelectionCause::Open, |session| session.save(&calc_host::SavePolicy::default(), &mut saved)).unwrap();
        saved
    };
    let opened = |bytes: Vec<u8>| {
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap())
    };
    let sheets = |host: &SkinHost| host.with_session(SelectionCause::Open, |session| {
        session.host().sheets().iter().map(|sheet| Sheet::of(sheet.id())).collect::<Vec<_>>()
    });
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp, ModelChange::CopySheet { sheet, before: None })).unwrap();
    let all = sheets(&host);
    operator.commit(batch(2, vec![
        enter(at(all[0], 1, 1), "Book"), enter(at(all[0], 1, 2), "Fee waiver"), enter(at(all[0], 2, 1), "Atlas"),
        enter(at(all[1], 1, 1), "Hardship"), enter(at(all[1], 2, 1), "Atlas"),
    ])).unwrap();
    while host.advance() {}

    let host = opened(saved(&host));
    let (operator, all) = (port(&host), sheets(&host));
    operator.commit(batch(1, vec![enter(at(all[0], 1, 2), "")])).unwrap();
    let stamp = operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(revised(2, stamp, ModelChange::DeleteSheet { sheet: all[1], confirmed: true })).unwrap();
    let file = saved(&host);
    let document = calc_doc::open(Arc::new(MemorySource::new(file.clone())), &OpenPolicy::default()).unwrap();
    for part in document.package().parts() {
        let bytes = document.package().read_part(part.name()).unwrap();
        for text in ["Fee waiver", "Hardship"] {
            assert!(!bytes.windows(text.len()).any(|held| held == text.as_bytes()), "{text} is in {}", part.name());
        }
    }
    let host = opened(file);
    let (operator, all) = (port(&host), sheets(&host));
    let cells = ask(&operator, query::Cells { interest: Interest::Area(Area(at(all[0], 1, 1), at(all[0], 2, 1))) }).cells;
    assert_eq!(cells.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>(), ["Book", "Atlas"]);
}

/// Undo of a change on a hidden worksheet, as the Notebook's own, leaves the person on the worksheet they look at.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn undo_of_a_change_on_a_hidden_worksheet_stays_on_the_one_in_view() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let stamp = || operator.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
    operator.commit(revised(1, stamp(), ModelChange::CopySheet { sheet, before: None })).unwrap();
    let hidden = host.with_session(SelectionCause::Open, |session| Sheet::of(session.host().sheets()[1].id()));
    operator.commit(revised(2, stamp(), ModelChange::SetSheetHidden { sheet: hidden, hidden: true })).unwrap();
    let select = |sheet: Sheet, number| {
        let at = Key(sheet.0, sheet.1, 2, 2);
        operator.select(Selection { seq: 100, target: target(at), active: Some(at), grouped: vec![], item: None }, number).unwrap();
    };
    select(hidden, 1);
    operator.commit(batch(3, vec![enter(Key(hidden.0, hidden.1, 1, 1), "40")])).unwrap();
    select(sheet, 2);
    operator.run(Operation::Undo).unwrap();
    let active = host.with_session(SelectionCause::Open, |session| session.selection().active.map(|at| Sheet::of(at.sheet())));
    assert_eq!(active, Some(sheet));
}

/// A Notebook or App that shows a chart loses it when the chart is deleted, and the next chart doesn't
/// come in its place. Undo of the deletion gives it back.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_stands_on_a_deleted_chart_never_takes_the_next_one() {
    let (host, sheet) = workbook();
    let operator = port(&host);
    let at = |row, column| Key(sheet.0, sheet.1, row, column);
    let revise = |number, change| {
        let stamp = operator.ask(query::Geometry { sheet }.request(), BUDGET).unwrap().stamp;
        operator.commit(revised(number, stamp, change)).unwrap();
        while host.advance() {}
    };
    let chart = || ModelChange::InsertChart {
        selected: Area(at(1, 1), at(3, 1)), chart: ChartChoice::Column, shown: Area(at(5, 1), at(25, 10)), by_rows: None,
    };
    operator.commit(batch(1, vec![enter(at(1, 1), "4"), enter(at(2, 1), "6"), enter(at(3, 1), "9")])).unwrap();
    while host.advance() {}
    revise(2, chart());
    let id = calc_doc_model::AnchorId(std::num::NonZeroU128::new(12).unwrap());
    let name = || host.with_session(SelectionCause::Open, |session| {
        session.host().model().definitions().charts(sheet.id())[0].name.clone()
    });
    let stands = || host.with_session(SelectionCause::Open, |session| {
        session.host().model().view_part().anchor(id).unwrap().object_target().map(|(_, name)| name.to_owned())
    });
    let first = name();
    host.with_session(SelectionCause::Open, |session| {
        let anchor = calc_doc_model::ViewAnchor::object(id, session.host().model().sheets()[0].key(), first.clone());
        let part = calc_doc_model::ViewPart::default().with_anchor(anchor);
        assert!(session.dispatch(calc_host::SkinIntent::Edit { edits: vec![calc_host::CellEdit::View(part.into())] }).accepted());
    });
    assert_eq!(stands(), Some(first.clone()));
    revise(3, ModelChange::DeleteObjects { sheet, names: vec![first.clone()] });
    assert_eq!(stands(), None);
    host.with_session(SelectionCause::Open, |session| assert!(session.dispatch(calc_host::SkinIntent::Undo).accepted()));
    assert_eq!(stands(), Some(first.clone()));
    revise(4, ModelChange::DeleteObjects { sheet, names: vec![first.clone()] });
    revise(5, chart());
    assert_eq!(stands(), None);
}
