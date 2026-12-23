use super::*;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const SMALL: Kind = Kind { name: "dna.small/1", root: "Small", file: "small.json", semantic: &[] };

const SOURCE: &str = r#"
    /// A small document.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Small {
        pub id: String,
        #[serde(default)]
        pub level: Level,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub nodes: Vec<Node>,
        pub width_px: Option<std::num::NonZeroU16>,
        pub steps: Vec<(String, Value)>,
    }
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "kebab-case")]
    pub enum Level { Formula, #[default] WholeBook }
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "kebab-case")]
    pub enum Node {
        #[serde(alias = "Stack")]
        Stack { children: Vec<Node> },
        Part { id: String, #[serde(default)] props: BTreeMap<String, Value> },
    }
"#;

/// Native-only: it reads the repository's sources and generated files.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__the_committed_schemas_and_catalogue_are_what_the_definitions_give() {
    let findings = check(&root()).unwrap();
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

/// Native-only: it reads the repository's sources and generated files.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__every_installed_block_slot_command_and_panel_is_in_the_catalogue() {
    let root = root();
    let installed = read_json(&root, INSTALLATION).unwrap();
    let catalogue = read_json(&root, CATALOGUE).unwrap();
    let readable = fs::read_to_string(root.join(INDEX)).unwrap();
    let ids = |list: &Value| -> Vec<String> { list.as_array().unwrap().iter().map(|entry| entry["id"].as_str().unwrap().to_owned()).collect() };
    assert_eq!(ids(&catalogue["blocks"]), ids(&installed["blocks"]));
    assert_eq!(ids(&catalogue["commands"]), ids(&installed["commands"]));
    assert_eq!(catalogue["panels"], installed["panels"]);
    assert!(!ids(&installed["commands"]).is_empty() && !ids(&installed["blocks"]).is_empty());
    for (theirs, ours) in installed["blocks"].as_array().unwrap().iter().zip(catalogue["blocks"].as_array().unwrap()) {
        assert_eq!(theirs, ours);
        for slot in theirs["slots"].as_array().unwrap() {
            assert!(readable.contains(&format!("{}: ", slot["name"].as_str().unwrap())), "{slot}");
        }
    }
    // The catalogue adds one member to what the installation says of a command: the line from the notes file.
    // Every command has one.
    let notes = read_json(&root, NOTES).unwrap();
    for (theirs, ours) in installed["commands"].as_array().unwrap().iter().zip(catalogue["commands"].as_array().unwrap()) {
        let mut ours = ours.clone();
        let does = ours.as_object_mut().unwrap().remove("does").unwrap_or(Value::Null);
        assert_eq!(*theirs, ours);
        assert!(does.as_str().is_some_and(|line| !line.trim().is_empty()), "{theirs} says nothing of what it does");
        assert_eq!(does, notes[theirs["id"].as_str().unwrap()], "{theirs}");
        assert!(readable.contains(&format!("| `{}` |", theirs["id"].as_str().unwrap())), "{theirs}");
    }
    // The four cases the plan names are among the refusals, each at the member at fault.
    let refusal = |why: &str| {
        catalogue["refusals"].as_array().unwrap().iter().find(|refusal| refusal["why"].as_str().unwrap().starts_with(why)).unwrap_or_else(|| panic!("{why}"))
    };
    assert_eq!(refusal("missing component")["path"], "root.children[0].children[1].component");
    assert_eq!(refusal("bad prop")["path"], "root.children[0].children[1].props.colour");
    assert_eq!(refusal("invalid chord")["path"], "keymap.bindings[0].chord");
    assert_eq!(refusal("binding the workbook does not hold")["path"], "root.children[0].children[0].bind.value");
    // Every region a document can fill has its minimal document.
    for region in catalogue["regions"].as_array().unwrap() {
        assert_eq!(region["minimal"].is_object(), region["placed_by_documents"] == json!(true), "{region}");
    }
}

/// Native-only: xtask-harness is a native tool.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__a_schema_is_written_from_the_definitions_with_defaults_aliases_and_the_tag() {
    let schema = schema(&Sources::of(SOURCE), &SMALL).unwrap();
    assert_eq!(schema["$ref"], "#/$defs/Small");
    assert_eq!(schema["description"], "A small document.");
    let small = &schema["$defs"]["Small"];
    assert_eq!(small["additionalProperties"], false);
    assert_eq!(small["required"], json!(["id", "steps"]));
    assert_eq!(small["properties"]["level"], json!({ "$ref": "#/$defs/Level", "default": "whole-book" }));
    assert_eq!(small["properties"]["nodes"]["default"], json!([]));
    assert_eq!(small["properties"]["width_px"]["anyOf"][0], json!({ "type": "integer", "minimum": 1, "maximum": 65535 }));
    assert_eq!(schema["$defs"]["Level"], json!({ "enum": ["formula", "whole-book"] }));
    let node = &schema["$defs"]["Node"];
    assert_eq!(node["discriminator"], json!({ "propertyName": "kind" }));
    assert_eq!(node["oneOf"][0]["properties"]["kind"], json!({ "enum": ["stack", "Stack"] }));
    assert_eq!(node["oneOf"][1]["properties"]["kind"], json!({ "const": "part" }));
    assert_eq!(node["oneOf"][1]["required"], json!(["kind", "id"]));
    assert!(unknown_keywords(&schema).is_empty());
}

/// Native-only: xtask-harness is a native tool.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__a_new_member_variant_or_alias_changes_the_schema() {
    let before = schema(&Sources::of(SOURCE), &SMALL).unwrap();
    for (from, to) in [
        ("pub id: String,", "pub id: String, pub colour: String,"),
        ("Part { id: String,", "Tabs { tabs: Vec<Node> }, Part { id: String,"),
        ("Part { id: String,", "#[serde(alias = \"Piece\")] Part { id: String,"),
        ("Formula,", "Formula, Sheet,"),
    ] {
        assert!(SOURCE.contains(from));
        let after = schema(&Sources::of(&SOURCE.replacen(from, to, 1)), &SMALL).unwrap();
        assert_ne!(after, before, "{to}");
    }
}

/// Native-only: xtask-harness is a native tool.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__the_generator_stops_at_a_definition_it_cannot_write() {
    let problems = |from: &str, to: &str| {
        assert!(SOURCE.contains(from));
        schema(&Sources::of(&SOURCE.replacen(from, to, 1)), &SMALL).unwrap_err().join("\n")
    };
    assert!(problems("#[derive(Deserialize, Default)]", "#[derive(Default)]").contains("Level has a reader written by hand"));
    assert!(problems("pub id: String,", "#[serde(flatten)] pub id: Other,").contains("Small.id uses serde(flatten)"));
    assert!(problems("pub id: String,", "pub id: Elsewhere,").contains("Elsewhere is named by a declaration"));
    assert!(problems("rename_all = \"kebab-case\")]\n    pub enum Level", "rename_all = \"SCREAMING-KEBAB-CASE\")]\n    pub enum Level").contains("is not one the schema generator writes"));
}

/// Native-only: xtask-harness is a native tool.
#[test]
#[allow(non_snake_case)]
fn dc_ceqxn__a_document_is_read_with_a_schema_and_each_fault_has_its_path() {
    let schema = schema(&Sources::of(SOURCE), &SMALL).unwrap();
    let good = json!({ "id": "a", "steps": [["grid.bold", null]], "nodes": [{ "kind": "Stack", "children": [{ "kind": "part", "id": "p" }] }] });
    assert_eq!(violations(&good, &schema), Vec::new());
    let faults = |pointer: &str, value: Value| {
        let mut document = good.clone();
        set_pointer(&mut document, pointer, value).unwrap();
        violations(&document, &schema)
    };
    let at = |path: &str, reason: &str| vec![(path.to_owned(), reason.to_owned())];
    assert_eq!(faults("/colour", json!("red")), at("colour", "unknown member"));
    assert_eq!(faults("/id", json!(7)), at("id", "expected string, found number"));
    assert_eq!(faults("/width_px", json!(0)).len(), 1);
    assert_eq!(faults("/width_px", json!(320)), Vec::new());
    assert_eq!(faults("/level", json!("sheet")), at("level", "\"sheet\" is not one of [\"formula\",\"whole-book\"]"));
    assert_eq!(faults("/steps/0", json!(["grid.bold"])), at("steps[0]", "a list of 1 does not fit"));
    // The tag picks the form, so the fault is the member that form lacks.
    assert_eq!(faults("/nodes/0/children/0", json!({ "kind": "part" })), at("nodes[0].children[0].id", "missing"));
    assert_eq!(faults("/nodes/0/kind", json!("carousel")), at("nodes[0].kind", "\"carousel\" names none of the 2 forms allowed here"));
    let mut without = good.clone();
    without.as_object_mut().unwrap().remove("steps");
    assert_eq!(violations(&without, &schema), at("steps", "missing"));
}

/// dc-1vsn6.5 item 5.
#[test]
#[allow(non_snake_case)]
fn dc_1vsn6_5__an_anchor_is_checked_by_the_schema_itself() {
    let anchor = stated("AnchorId").unwrap();
    assert!(unknown_keywords(&anchor).is_empty(), "{:?}", unknown_keywords(&anchor));
    let refused = |text: &str| !violations(&json!(text), &anchor).is_empty();
    assert!(!refused("00000000-0000-0000-0000-000000000002"));
    assert!(!refused("0123ABCD-89ef-0000-ffff-0123456789Ab"));
    // Not hexadecimal, groups of the wrong length, and the anchor of all zeros.
    assert!(refused("0000000g-0000-0000-0000-000000000002"));
    assert!(refused("000000000-000-0000-0000-000000000002"));
    assert!(refused("00000000-0000-0000-0000-000000000000"));
    // What the runtime reads and what the schema allows agree on these.
    for text in ["00000000-0000-0000-0000-000000000002", "0123ABCD-89ef-0000-ffff-0123456789Ab", "0000000g-0000-0000-0000-000000000002",
        "000000000-000-0000-0000-000000000002", "00000000-0000-0000-0000-000000000000"] {
        assert_eq!(text.parse::<calc_skin::AnchorId>().is_err(), refused(text), "{text}");
    }
    // A pattern of another form is reported and not passed over.
    assert_eq!(fits_pattern("^a|b$", "a"), None);
    assert!(!unknown_keywords(&json!({ "pattern": "^(a|b)+$" })).is_empty());
}
