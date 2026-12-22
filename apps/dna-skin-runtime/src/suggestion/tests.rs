use super::*;
use serde_json::json;

fn doc(id: u128, tag: &str, schema: u32, body: Value) -> ViewDocumentFacts {
    ViewDocumentFacts { id: DocId(id.try_into().unwrap()), view: ViewId(tag.into()), sheet: None, schema, body }
}

fn part(preferred: Option<&str>, documents: Vec<ViewDocumentFacts>) -> ViewPartFacts {
    serde_json::from_value(json!({
        "opaque": false, "preferred": preferred, "anchors": [], "documents": documents,
    }))
    .unwrap()
}

fn suggested(views: &[&str], first: &str) -> Value {
    json!({ "schema": "dna.arrangement/1", "id": "ledger", "name": "Ledger", "views": views, "first": first,
            "switch": false, "configure": false })
}

fn sheet(id: &str, name: &str) -> ViewManifest {
    serde_json::from_value(json!({
        "schema": "dna.view/1", "id": id, "name": name, "stage": { "id": "main", "block": "grid" },
        "commands": [{ "id": "skin.back", "label": "Back", "steps": [["view.show", { "id": id }]] }],
    }))
    .unwrap()
}

fn ids(views: &[ViewId]) -> Vec<&str> {
    views.iter().map(|id| id.0.as_str()).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_vvu5q__an_old_preference_opens_one_view_and_keeps_the_others() {
    let now = Arrangement::default_preset();
    let read = |part: &ViewPartFacts, now: &Arrangement| read(part, now).unwrap();
    let app = read(&part(Some("app"), vec![]), &now).unwrap();
    assert_eq!((app.arrangement.first.0.as_str(), &app.arrangement.views), ("app", &now.views));
    assert!(!app.followed(&now, &[]) && app.followed(&app.arrangement, &[]));
    // A window that does not offer it gets it as well, and can go back.
    let one = read(&part(Some("app"), vec![]), &Arrangement::classic_only()).unwrap().arrangement;
    assert_eq!((ids(&one.views), one.switch, one.configure), (vec!["classic", "app"], true, true));
    assert_eq!(read(&part(None, vec![]), &now), None);
    let later = ViewPartFacts { opaque: true, ..part(Some("app"), vec![]) };
    assert_eq!(read(&later, &now), None);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_vvu5q__a_declaration_wins_and_brings_its_own_views() {
    let now = Arrangement::default_preset();
    let ledger = sheet("custom.ledger", "Ledger");
    let held = part(Some("app"), vec![
        doc(1, "arrangement", 1, suggested(&["custom.ledger", "classic", "custom.gone"], "custom.gone")),
        doc(2, "custom.ledger", 1, plain(&ledger)),
    ]);
    let mut found = read(&held, &now).unwrap().unwrap();
    assert_eq!(ids(&found.arrangement.views), ["custom.ledger", "classic"]);
    assert_eq!(found.arrangement.first.0, "custom.ledger", "the first view the workbook has");
    assert!(found.arrangement.configure, "a workbook cannot take the settings away");
    assert!(found.missing[0].starts_with("custom.gone"));
    // A view of the same content is no clash. Another one with this ID is, until the workbook's has a new ID.
    assert_eq!(found.clashes(&[&ledger]), []);
    let mine = sheet("custom.ledger", "Mine");
    let from = ViewId("custom.ledger".into());
    assert_eq!(found.clashes(&[&mine]), [from.clone()]);
    let free = found.free_id(&from, &[&mine, &sheet("custom.ledger-2", "Second")]);
    assert_eq!(free.0, "custom.ledger-3");
    for bad in ["ledger", "custom.Ledger", "custom.ledger", "classic"] {
        assert!(found.rename(&from, &ViewId(bad.into()), &[&mine]).is_err(), "{bad}");
    }
    found.rename(&from, &free, &[&mine]).unwrap();
    assert_eq!(found.clashes(&[&mine]), []);
    assert_eq!((ids(&found.arrangement.views), &found.arrangement.first), (vec!["custom.ledger-3", "classic"], &free));
    assert_eq!(found.views, [sheet("custom.ledger-3", "Ledger")], "its own commands follow the new ID");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_vvu5q__what_cannot_be_read_for_certain_is_refused_with_its_reason() {
    let now = Arrangement::default_preset();
    let good = || doc(1, "arrangement", 1, suggested(&["custom.ledger"], "custom.ledger"));
    let view = |id, body: &str| doc(id, "custom.ledger", 1, plain(&sheet(body, "Ledger")));
    for (documents, says) in [
        (vec![good(), doc(3, "arrangement", 1, suggested(&["app"], "app"))], "more than one"),
        (vec![good(), view(2, "custom.ledger"), view(3, "custom.ledger")], "more than one"),
        (vec![good(), view(2, "custom.other")], "holds the view custom.other"),
        (vec![good()], "does not have it"),
        (vec![doc(1, "arrangement", 2, json!({}))], "later version"),
        (vec![doc(1, "arrangement", 1, json!({ "schema": "dna.arrangement/1" }))], "arrangement"),
        (vec![doc(1, "arrangement", 1, suggested(&["app", "app"], "app"))], "views[1]"),
    ] {
        let refused = read(&part(Some("app"), documents), &now).unwrap_err();
        assert!(refused.contains(says), "{refused}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_vvu5q__writing_a_suggestion_leaves_one_statement() {
    let now = Arrangement::default_preset();
    let page = doc(9, "app", 1, json!({}));
    let suggestion = Suggestion {
        arrangement: Arrangement::chosen(vec![ViewId("custom.ledger".into())], ViewId("custom.ledger".into())),
        views: vec![sheet("custom.ledger", "Ledger")],
        missing: Vec::new(),
    };
    let first = suggestion.changes(&part(Some("app"), vec![page.clone()]), Revision(4)).unwrap();
    let created: Vec<ViewDocumentFacts> = first.iter().filter_map(|change| match change {
        PresentationChange::CreateDoc { doc: id, view, schema, body, .. } => {
            Some(ViewDocumentFacts { id: *id, view: view.clone(), sheet: None, schema: *schema, body: body.clone() })
        }
        _ => None,
    }).collect();
    assert_eq!((created.len(), first.len()), (2, 3), "the old preference goes");
    let mut held = part(None, created);
    held.documents.push(page);
    assert_eq!(read(&held, &now).unwrap(), Some(suggestion.clone()));
    assert_eq!(suggestion.changes(&held, Revision(5)).unwrap(), []);
    // Another suggestion takes its place and leaves no view of the first behind. The App page stays.
    let next = Suggestion { arrangement: Arrangement::chosen(vec![ViewId("app".into())], ViewId("app".into())), ..suggestion };
    let next = Suggestion { views: Vec::new(), ..next };
    let changes = next.changes(&held, Revision(5)).unwrap();
    assert!(matches!(&changes[..], [PresentationChange::PatchDoc { .. }, PresentationChange::RemoveDoc { .. }]), "{changes:?}");
    assert_eq!(withdrawn(&held, Revision(5)).unwrap().len(), 3);
    held.documents[0].schema = 2;
    assert!(next.changes(&held, Revision(5)).is_err(), "a later version's statement is not written over");
}
