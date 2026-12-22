//! `cargo xtask app commands classic-preview`: the running page's command table, read through its probe
//! (UI_PLAN U0.07, dc-oqro6). The guide and the validator read the file this writes.

use super::*;

/// What is wrong with a page's exported table and its live states. Empty when the export is the running table.
pub(crate) fn findings(table: &Value, states: &Value) -> Vec<String> {
    let mut found = Vec::new();
    if table["schema"] != "dna.commands/1" {
        found.push(format!("the table's schema is {}, not dna.commands/1", table["schema"]));
    }
    let Some(commands) = table["commands"].as_array() else {
        found.push("the table has no commands".into());
        return found;
    };
    const MEMBERS: [&str; 12] = [
        "id", "label", "args_schema", "defaults", "enabled_when", "state_binding", "idMso", "chords", "scope",
        "temporary", "capability", "unavailable_owner",
    ];
    let mut ids = Vec::new();
    for command in commands {
        let id = command["id"].as_str().unwrap_or_default();
        if id.is_empty() {
            found.push(format!("a command has no ID: {command}"));
        }
        let members: Vec<&str> = command.as_object().map(|object| object.keys().map(String::as_str).collect()).unwrap_or_default();
        if let Some(extra) = members.iter().find(|name| !MEMBERS.contains(name)) {
            found.push(format!("{id} has the member {extra}, which the table does not define"));
        }
        if let Some(missing) = MEMBERS.iter().find(|name| !members.contains(name)) {
            found.push(format!("{id} lacks {missing}"));
        }
        if command["label"].as_str().is_none_or(|label| label.trim().is_empty()) {
            found.push(format!("{id} has no label"));
        }
        if !(command["args_schema"].is_null() || command["args_schema"].is_object()) {
            found.push(format!("{id} declares arguments that are neither null nor a schema"));
        }
        ids.push(id);
    }
    for pair in ids.windows(2) {
        if pair[0] == pair[1] {
            found.push(format!("{} is listed twice", pair[0]));
        } else if pair[0] > pair[1] {
            found.push(format!("{} is listed before {}", pair[0], pair[1]));
        }
    }
    // Every Office ID resolves to the first command that names it; Bold is the one the plan pins.
    let bold = commands.iter().find(|command| command["idMso"].as_array().is_some_and(|ids| ids.iter().any(|id| id == "Bold")));
    if bold.map(|command| &command["id"]) != Some(&json!("grid.bold")) {
        found.push(format!("Bold resolves to {}, not grid.bold", bold.map_or(Value::Null, |command| command["id"].clone())));
    }
    // The running table: one live state for each listed command, and none for anything else.
    let running: Vec<&str> = states.as_array().into_iter().flatten().filter_map(|entry| entry["id"].as_str()).collect();
    if running != ids {
        for id in ids.iter().filter(|id| !running.contains(id)) {
            found.push(format!("{id} is exported and the running table has no state for it"));
        }
        for id in running.iter().filter(|id| !ids.contains(id)) {
            found.push(format!("{id} runs and is not exported"));
        }
        if found.is_empty() {
            found.push("the running table lists the commands in another order".into());
        }
    }
    for entry in states.as_array().into_iter().flatten() {
        if !entry["state"]["enabled"].is_boolean() {
            found.push(format!("{} has no live state", entry["id"]));
        }
    }
    found
}

pub(super) fn run(ws: &Workspace, app: &App, raw: &[String]) -> ExitCode {
    let mut out = ws.root.join("target/app-commands/commands.json");
    let mut bundle_dir = None;
    let mut attach = None;
    let mut url = None;
    let mut options = raw.iter();
    while let Some(flag) = options.next() {
        match (flag.as_str(), options.next()) {
            ("--out", Some(file)) => out = PathBuf::from(file),
            ("--bundle", Some(dir)) => bundle_dir = Some(PathBuf::from(dir)),
            // The DevTools address of a running `dna-calc-desktop --app --debug-port`, with the page it shows.
            ("--attach", Some(address)) => attach = Some(address.clone()),
            ("--url", Some(page)) => url = Some(page.clone()),
            _ => return usage(raw),
        }
    }
    match collect(ws, app, bundle_dir, url, attach.as_deref(), &out) {
        Ok((commands, found)) if found.is_empty() => {
            println!("{} COMMANDS {commands} commands written to {}; the export is the running table", app.label, out.display());
            ExitCode::SUCCESS
        }
        Ok((commands, found)) => {
            for finding in &found {
                println!("{} COMMANDS finding: {finding}", app.label);
            }
            println!("{} COMMANDS RESULT failed: {} findings over {commands} commands", app.label, found.len());
            ExitCode::from(1)
        }
        Err(error) => {
            println!("{} COMMANDS RESULT failed: {error}", app.label);
            ExitCode::from(1)
        }
    }
}

fn collect(
    ws: &Workspace,
    app: &App,
    bundle_dir: Option<PathBuf>,
    url: Option<String>,
    attach: Option<&str>,
    out: &Path,
) -> Result<(usize, Vec<String>), String> {
    let page = match url {
        Some(url) => url,
        None => {
            let dir = match bundle_dir {
                Some(dir) => dir,
                None => {
                    let dir = ws.root.join(app.default_out);
                    bundle(ws, app, &dir)?;
                    dir
                }
            };
            let port = serve(dir, Some(Arc::new(SiteHeaders::load(ws)?)))?;
            format!("http://127.0.0.1:{port}/index.html")
        }
    };
    let folder = out.parent().ok_or("the output file has no folder")?;
    fs::create_dir_all(folder.join("downloads")).map_err(|e| e.to_string())?;
    let (_driver, session) = open_attached(&BROWSERS[0], &folder.join("downloads"), None, attach, None)?;
    start_group(app, &session, &page)?;
    let read = |name: &str| {
        let value = session.script(&format!("return window.{name} ? window.{name}() : null;"))?;
        if value.is_null() { Err(format!("the page has no {name}")) } else { Ok(value) }
    };
    let table = read("__dnaCommands")?;
    let states = read("__dnaCommandStates")?;
    let text = serde_json::to_string_pretty(&table).map_err(|e| e.to_string())?;
    fs::write(out, text + "\n").map_err(|e| format!("{}: {e}", out.display()))?;
    Ok((table["commands"].as_array().map_or(0, Vec::len), findings(&table, &states)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str, office: &[&str]) -> Value {
        json!({
            "id": id, "label": id, "args_schema": null, "defaults": null, "enabled_when": "", "state_binding": null,
            "idMso": office, "chords": [], "scope": "built-in", "temporary": false, "capability": null,
            "unavailable_owner": null,
        })
    }

    fn state(id: &str) -> Value {
        json!({ "id": id, "state": { "enabled": true } })
    }

    #[test]
    fn a_table_that_is_the_running_table_has_no_findings_and_each_fault_is_named() {
        let table = json!({ "schema": "dna.commands/1", "commands": [command("edit.undo", &[]), command("grid.bold", &["Bold"])] });
        let states = json!([state("edit.undo"), state("grid.bold")]);
        assert_eq!(findings(&table, &states), Vec::<String>::new());

        let twice = json!({ "schema": "dna.commands/1", "commands": [command("grid.bold", &["Bold"]), command("grid.bold", &[])] });
        assert_eq!(findings(&twice, &json!([state("grid.bold"), state("grid.bold")])), ["grid.bold is listed twice"]);
        let unordered = json!({ "schema": "dna.commands/1", "commands": [command("grid.bold", &["Bold"]), command("edit.undo", &[])] });
        assert_eq!(findings(&unordered, &json!([state("grid.bold"), state("edit.undo")])), ["grid.bold is listed before edit.undo"]);
        // Another command claims Bold ahead of grid.bold.
        let claimed = json!({ "schema": "dna.commands/1", "commands": [command("acme.bold", &["Bold"]), command("grid.bold", &["Bold"])] });
        assert_eq!(findings(&claimed, &json!([state("acme.bold"), state("grid.bold")])), ["Bold resolves to \"acme.bold\", not grid.bold"]);
        // The export and the running table differ in each direction.
        assert_eq!(
            findings(&table, &json!([state("grid.bold"), state("grid.italic")])),
            ["edit.undo is exported and the running table has no state for it", "grid.italic runs and is not exported"]
        );
        // A handler or a workbook value has no member to travel in.
        let mut leaking = command("grid.bold", &["Bold"]);
        leaking["handler"] = json!("fn");
        let leaking = json!({ "schema": "dna.commands/1", "commands": [leaking] });
        assert_eq!(findings(&leaking, &json!([state("grid.bold")])), ["grid.bold has the member handler, which the table does not define"]);
        let mut bare = command("grid.bold", &["Bold"]);
        bare.as_object_mut().unwrap().remove("chords");
        bare["args_schema"] = json!("anything");
        let bare = json!({ "schema": "dna.commands/2", "commands": [bare] });
        assert_eq!(findings(&bare, &json!([{ "id": "grid.bold", "state": {} }])), [
            "the table's schema is \"dna.commands/2\", not dna.commands/1",
            "grid.bold lacks chords",
            "grid.bold declares arguments that are neither null nor a schema",
            "\"grid.bold\" has no live state",
        ]);
    }
}
