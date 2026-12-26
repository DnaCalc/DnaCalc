#![allow(non_snake_case)]

use calc_office_js::manifest::{CommandAction, CustomFunctions, Kind, load, load_xml};

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn classic_xml_resolves_excel_override_resources() {
    let manifest = load(include_str!("fixtures/add-in.xml")).unwrap();
    assert_eq!(manifest.kind, Kind::Xml);
    assert!(manifest.runs_in_excel());
    assert!(manifest.shared_runtime);
    assert_eq!(
        manifest.custom_functions,
        [CustomFunctions {
            namespace: Some("Survey".into()),
            script_url: "functions.js".into(),
            metadata_url: "functions.json".into(),
        }]
    );
    let pane = "https://addin.example/pane?view=a&mode=b";
    assert_eq!(manifest.task_pane_url.as_deref(), Some(pane));
    assert_eq!(manifest.function_file_url.as_deref(), Some(pane));
    assert_eq!(manifest.commands.len(), 2);
    assert_eq!(manifest.commands[0].label, "Review & Edit");
    assert_eq!(
        manifest.commands[0].action,
        CommandAction::ShowTaskpane { url: pane.into() }
    );
    assert_eq!(
        manifest.commands[1].action,
        CommandAction::ExecuteFunction {
            name: "refresh".into(),
            url: Some(pane.into()),
        }
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unified_json_binds_ribbon_actions_to_their_own_runtime() {
    let manifest = load(include_str!("fixtures/add-in.json")).unwrap();
    assert_eq!(manifest.kind, Kind::UnifiedJson);
    assert!(manifest.runs_in_excel());
    assert!(!manifest.shared_runtime);
    assert_eq!(
        manifest.custom_functions,
        [CustomFunctions {
            namespace: Some("Survey".into()),
            script_url: "functions.mjs".into(),
            metadata_url: "functions.json".into(),
        }]
    );
    let pane = "https://addin.example/pane";
    assert_eq!(manifest.task_pane_url.as_deref(), Some(pane));
    assert_eq!(
        manifest.function_file_url.as_deref(),
        Some("https://addin.example/commands.js")
    );
    assert_eq!(manifest.commands.len(), 2);
    assert_eq!(
        manifest.commands[0].action,
        CommandAction::ShowTaskpane { url: pane.into() }
    );
    assert_eq!(
        manifest.commands[1].action,
        CommandAction::ExecuteFunction {
            name: "refresh".into(),
            url: Some("https://addin.example/commands.js".into()),
        }
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn malformed_classic_xml_is_rejected() {
    assert!(load_xml("<OfficeApp><Id>x</Id></OfficeApp><Other/>").is_err());
    assert!(load_xml("<OfficeApp><Id>x&unknown;</Id></OfficeApp>").is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_is_a_web_address_or_a_file_beside_the_manifest() {
    let xml = include_str!("fixtures/add-in.xml");
    assert!(xml.contains("https://addin.example/pane?view=a&amp;mode=b"));
    let named = |address: &str| load(&xml.replace("https://addin.example/pane?view=a&amp;mode=b", address));
    for page in ["http://localhost:3000/a.js", "pages/a.js", "a.js?x=1:2"] {
        assert!(named(page).is_ok(), "{page}: {:?}", named(page).err());
    }
    for not in ["javascript:alert(1)", "file:///C:/a.js", "data:text/html,x", "//other.example/a.js"] {
        assert!(named(not).is_err(), "{not}");
    }
}

/// Where a button and a menu's entry stand on the ribbon, with their picture and tip, in both kinds of manifest.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_gm23w__commands_know_their_place_on_the_ribbon() {
    let place = |id: &str, label: &str| calc_office_js::manifest::Place { id: id.into(), label: label.into() };
    let xml = include_str!("fixtures/add-in.xml");
    let (before, after) = xml.split_once("<Control xsi:type=\"Button\" id=\"Review.Refresh\">").unwrap();
    let after = after.split_once("</Control>").unwrap().1;
    let menu = r#"<Control xsi:type="Menu" id="More"><Label resid="More"/><Items><Item id="More.Fill"><Label resid="Fill"/>
        <Supertip><Title resid="Fill"/><Description resid="Told"/></Supertip>
        <Icon><bt:Image size="16" resid="I16"/><bt:Image size="32" resid="I32"/><bt:Image size="80" resid="I80"/></Icon>
        <Action xsi:type="ExecuteFunction"><FunctionName>fill</FunctionName></Action></Item></Items></Control>"#;
    let resources = r#"<Resources><bt:Images><bt:Image id="I16" DefaultValue="16.png"/><bt:Image id="I32" DefaultValue="32.png"/>
        <bt:Image id="I80" DefaultValue="80.png"/></bt:Images><bt:LongStrings><bt:String id="Told" DefaultValue="Fills it"/></bt:LongStrings>
        <bt:ShortStrings><bt:String id="More" DefaultValue="More"/><bt:String id="Fill" DefaultValue="Fill"/></bt:ShortStrings>"#;
    let commands = load(&format!("{before}{menu}{}", after.replace("<Resources>", resources))).unwrap().commands;
    assert_eq!(commands.len(), 2, "{commands:?}");
    let first = commands[0].on_ribbon.as_ref().unwrap();
    assert_eq!((&first.tab, &first.group, &first.menu), (&place("TabHome", ""), &place("ReviewGroup", ""), &None));
    let entry = commands[1].on_ribbon.as_ref().unwrap();
    assert_eq!((commands[1].label.as_str(), &entry.menu, entry.icon.as_deref()), ("Fill", &Some(place("More", "More")), Some("32.png")));
    assert_eq!(entry.tip, ["Fill", "Fills it"]);

    let json = include_str!("fixtures/add-in.json").replace(r#"[{ "groups": [{ "#, r#"[{ "builtInTabId": "TabData", "groups": [{ "id": "g", "label": "Review", "#)
        .replace(r#""actionId": "refresh" }"#, r#""actionId": "none", "items": [{ "id": "i", "label": "Now", "actionId": "refresh",
            "icons": [{ "size": 16, "url": "a.png" }] }] }"#);
    let commands = load(&json).unwrap().commands;
    let entry = commands[1].on_ribbon.as_ref().unwrap();
    assert_eq!((&entry.tab, &entry.group), (&place("TabData", ""), &place("g", "Review")));
    assert_eq!((&entry.menu, entry.icon.as_deref()), (&Some(place("Review.Refresh", "Update workbook")), Some("a.png")));
}
