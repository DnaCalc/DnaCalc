//! A form and what the person did as JSON, for a program that shows forms without being built with this crate: an
//! add-in that puts one in a task pane.
//!
//! ```json
//! { "title": "Order", "width": 180, "height": 200, "controls": [
//!     { "id": "customer", "kind": "text", "place": [6, 24, 168, 18], "value": "Contoso" },
//!     { "id": "save", "kind": "button", "place": [6, 48, 60, 20], "caption": "Save", "default": true } ] }
//! ```
//!
//! `"font": "Tahoma", "size": 8.25` beside the title gives all texts other letters than DNA Calc's own, and `"picture"` of
//! a label or a button is an SVG file as text, which stands in the place of the caption.
//! `"close": true` there places texts as the dialogs of Windows do: those of boxes and lists start close to their edge, a
//! check box and a choice have one line, and a text wider than its button loses only its end.
//! A letter of a caption is underlined with `"key": "t"`: the first such letter, or the one at `"underlined"`, counted from 0.
//!
//! A control of the kind `web` is a place that a web page fills: [`form`] leaves it out and [`webs`] tells of it.
//!
//! Its answers are `{ "event": "changed", "id": "customer", "value": "Fabrikam" }` and
//! `{ "event": "pressed", "id": "save" }`.

use crate::form::{Choose, Control, Event, Form, Kind, Place, Value};
use serde_json::{Value as Json, json};

type Result<T> = std::result::Result<T, String>;

fn number(json: &Json, name: &str) -> Result<f64> {
    json[name].as_f64().filter(|number| number.is_finite()).ok_or_else(|| format!("{name} is not a number"))
}

fn words(json: &Json, name: &str) -> Result<String> {
    match &json[name] {
        Json::Null => Ok(String::new()),
        Json::String(text) => Ok(text.clone()),
        _ => Err(format!("{name} is not a text")),
    }
}

fn flag(json: &Json, name: &str, otherwise: bool) -> Result<bool> {
    match &json[name] {
        Json::Null => Ok(otherwise),
        Json::Bool(flag) => Ok(*flag),
        _ => Err(format!("{name} is neither true nor false")),
    }
}

fn name(json: &Json) -> Result<String> {
    let id = words(json, "id")?;
    if id.is_empty() || id.contains(['\t', '\r', '\n']) {
        return Err("a control has no id, or one with a tab or a line end".into());
    }
    Ok(id)
}

/// Read a form. What it says that no form has is an error, so that a wrong name does not go unseen.
pub fn form(text: &str) -> Result<Form> {
    let json: Json = serde_json::from_str(text).map_err(|error| error.to_string())?;
    known(&json, &["title", "width", "height", "font", "size", "close", "controls"])?;
    let font = match words(&json, "font")? {
        font if font.is_empty() => None,
        font => Some((font.into(), number(&json, "size")?)),
    };
    let close = flag(&json, "close", false)?;
    let mut controls: Vec<Control> = Vec::new();
    for entry in json["controls"].as_array().ok_or("controls is not a list")? {
        let id = name(entry)?;
        if entry["kind"] == "web" {
            continue;
        }
        let mut made = control(entry, id.clone()).map_err(|why| format!("{id}: {why}"))?;
        made.font = font.clone();
        made.close = close;
        if controls.iter().any(|other| other.id == id) {
            return Err(format!("two controls are called {id}"));
        }
        if let Some(parent) = &made.parent
            && !controls.iter().any(|other| other.id == *parent && other.kind == Kind::Group)
        {
            return Err(format!("{id}: no group {parent} stands before it"));
        }
        controls.push(made);
    }
    Ok(Form { title: words(&json, "title")?, width: number(&json, "width")?, height: number(&json, "height")?, controls })
}

/// The places of a form for web pages, by the ids of their controls, in points from the form's upper left corner.
/// One that isn't shown now is left out.
pub fn webs(text: &str) -> Result<Vec<(String, Place)>> {
    let json: Json = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let controls: Vec<&Json> = json["controls"].as_array().into_iter().flatten().collect();
    let webs = controls.iter().filter(|entry| entry["kind"] == "web" && entry["shown"] != false).map(|entry| {
        let id = name(entry)?;
        let made = known(entry, &["id", "kind", "place", "parent", "shown", "enabled", "tip", "bold"]).and_then(|()| {
            let mut at = place(entry)?;
            let mut parent = words(entry, "parent")?;
            // A group stands before what is in it, so this ends.
            for group in controls.iter().rev().skip_while(|other| !std::ptr::eq(**other, *entry)) {
                if !parent.is_empty() && group["id"] == *parent {
                    let corner = place(group)?;
                    (at.x, at.y) = (at.x + corner.x, at.y + corner.y);
                    parent = words(group, "parent")?;
                }
            }
            if parent.is_empty() { Ok(at) } else { Err(format!("no group {parent} stands before it")) }
        });
        Ok((id.clone(), made.map_err(|why| format!("{id}: {why}"))?))
    });
    webs.collect()
}

fn place(json: &Json) -> Result<Place> {
    let place: Vec<f64> = json["place"].as_array().into_iter().flatten().filter_map(Json::as_f64).collect();
    let [x, y, w, h] = place[..] else { return Err("place is not [left, top, width, height]".into()) };
    Ok(Place { x, y, w, h })
}

fn known(json: &Json, names: &[&str]) -> Result<()> {
    let members = json.as_object().ok_or("not an object")?;
    match members.keys().find(|name| !names.contains(&name.as_str())) {
        Some(name) => Err(format!("there is no {name}")),
        None => Ok(()),
    }
}

/// The attribute of a [`Kind::Reference`] that says what it takes, and its two values.
pub const PICKS: &str = "data-picks";
pub const PICKS_REFERENCE: &str = "reference";
pub const PICKS_FORMULA: &str = "formula";

fn control(json: &Json, id: String) -> Result<Control> {
    const COMMON: [&str; 12] =
        ["id", "kind", "place", "parent", "caption", "key", "underlined", "tip", "enabled", "shown", "bold", "value"];
    let word = words(json, "kind")?;
    let own: &[&str] = match word.as_str() {
        "label" => &["wrap", "picture"],
        "text" => &["lines", "secret", "locked", "most", "picks"],
        "choice" => &["group"],
        "button" => &["default", "picture"],
        "list" => &["columns", "choose", "marks", "items"],
        "drop" | "combo" | "tabs" => &["items"],
        "group" | "check" | "toggle" | "spin" => &[],
        _ => return Err(format!("there is no kind {word:?}")),
    };
    known(json, &[&COMMON, own].concat())?;
    let kind = match word.as_str() {
        "label" => Kind::Label { wrap: flag(json, "wrap", false)? },
        // A box for cells, which its owner lets the person point at.
        "text" if !json["picks"].is_null() => {
            let picks = words(json, "picks")?;
            if !matches!(picks.as_str(), PICKS_REFERENCE | PICKS_FORMULA) {
                return Err(format!("picks is {PICKS_REFERENCE} or {PICKS_FORMULA}, not {picks}"));
            }
            if ["lines", "secret", "locked", "most"].iter().any(|name| !json[*name].is_null()) {
                return Err("a text that picks has no lines, secret, locked or most".into());
            }
            Kind::Reference { folded: false }
        }
        "text" => Kind::Text {
            lines: flag(json, "lines", false)?,
            secret: flag(json, "secret", false)?,
            locked: flag(json, "locked", false)?,
            most: json["most"].as_u64().unwrap_or(0) as u32,
        },
        "choice" => Kind::Choice { group: words(json, "group")? },
        "button" => Kind::Button { default: flag(json, "default", false)? },
        "list" => Kind::List {
            columns: json["columns"].as_array().into_iter().flatten().filter_map(Json::as_f64).collect(),
            choose: match words(json, "choose")?.as_str() {
                "" | "one" => Choose::One,
                "many" => Choose::Many,
                "extended" => Choose::Extended,
                other => return Err(format!("choose is one, many or extended, not {other}")),
            },
            marks: flag(json, "marks", false)?,
        },
        "drop" => Kind::Drop,
        "combo" => Kind::Combo,
        "tabs" => Kind::Tabs,
        "check" => Kind::Check,
        "toggle" => Kind::Toggle,
        "spin" => Kind::Spin,
        _ => Kind::Group,
    };
    let place = place(json)?;
    let items = json["items"].as_array().into_iter().flatten().map(|row| match row {
        Json::Array(cells) => cells.iter().map(shown).collect(),
        cell => vec![shown(cell)],
    });
    let value = match (&kind, &json["value"]) {
        (Kind::Text { .. } | Kind::Reference { .. } | Kind::Combo, Json::Null) => Value::Text(String::new()),
        (Kind::Text { .. } | Kind::Reference { .. } | Kind::Combo, value) => Value::Text(shown(value)),
        (Kind::Check | Kind::Toggle | Kind::Choice { .. }, value) => Value::Flag(Some(value.as_bool().unwrap_or(false))),
        (Kind::List { .. } | Kind::Drop | Kind::Tabs, Json::Array(rows)) => {
            Value::Rows(rows.iter().filter_map(Json::as_u64).map(|row| row as usize).collect())
        }
        (Kind::List { .. } | Kind::Drop | Kind::Tabs, value) => {
            Value::Rows(value.as_u64().map(|row| row as usize).into_iter().collect())
        }
        _ => Value::None,
    };
    Ok(Control {
        parent: Some(words(json, "parent")?).filter(|parent| !parent.is_empty()),
        caption: words(json, "caption")?,
        key: words(json, "key")?.chars().next(),
        underlined: json["underlined"].as_u64().map(|at| at as usize),
        tip: words(json, "tip")?,
        enabled: flag(json, "enabled", true)?,
        shown: flag(json, "shown", true)?,
        bold: flag(json, "bold", false)?,
        picture: Some(words(json, "picture")?).filter(|picture| !picture.is_empty()).map(Into::into),
        items: items.collect(),
        value,
        marks: json["picks"].as_str().map(|picks| (PICKS.into(), picks.into())).into_iter().collect(),
        ..Control::new(id, kind, place)
    })
}

fn shown(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// What the person did, as JSON. `None` for what only the kinds report that [`form`] doesn't read.
pub fn event(event: &Event) -> Option<Json> {
    Some(match event {
        Event::Changed { id, value } => {
            let value = match value {
                Value::Text(text) => json!(text),
                Value::Flag(flag) => json!(flag),
                Value::Rows(rows) => json!(rows),
                Value::Number(number) => json!(number),
                Value::None | Value::Color(_) | Value::Face(_) => return None,
            };
            json!({ "event": "changed", "id": id, "value": value })
        }
        Event::Pressed { id } => json!({ "event": "pressed", "id": id }),
        Event::Stepped { id, up } => json!({ "event": "stepped", "id": id, "up": up }),
        Event::Opened { id, row } => json!({ "event": "opened", "id": id, "row": row }),
        _ => return None,
    })
}

/// The form has another room now, in points. Its owner can answer with a form that fills it.
pub fn resized(width: f64, height: f64) -> Json {
    json!({ "event": "resized", "width": width, "height": height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_is_read_with_its_values_and_defaults() {
        let form = form(
            r#"{ "title": "Order", "width": 180, "height": 90, "controls": [
                { "id": "g", "kind": "group", "place": [0, 0, 180, 60], "caption": "Who" },
                { "id": "c", "kind": "text", "parent": "g", "place": [6, 14, 100, 18], "value": "Contoso" },
                { "id": "u", "kind": "drop", "place": [6, 34, 60, 18], "items": ["box", ["each", 1]], "value": 1 } ] }"#,
        )
        .unwrap();
        assert_eq!((form.title.as_str(), form.width, form.controls.len()), ("Order", 180.0, 3));
        assert_eq!(form.controls[1].value, Value::Text("Contoso".into()));
        assert_eq!(form.controls[1].parent.as_deref(), Some("g"));
        assert_eq!(form.controls[2].items, [vec!["box".to_owned()], vec!["each".to_owned(), "1".to_owned()]]);
        assert_eq!(form.controls[2].value, Value::Rows(vec![1]));
        assert!(form.controls[2].enabled);
    }

    #[test]
    fn a_place_for_a_web_page_is_told_beside_the_form() {
        let text = r#"{ "width": 90, "height": 90, "controls": [
            { "id": "go", "kind": "button", "place": [0, 0, 30, 18] },
            { "id": "view", "kind": "web", "place": [0, 20, 90, 70] },
            { "id": "other", "kind": "web", "place": [0, 20, 90, 70], "shown": false } ] }"#;
        assert_eq!(form(text).unwrap().controls.len(), 1);
        assert_eq!(webs(text).unwrap(), [("view".to_owned(), Place { x: 0., y: 20., w: 90., h: 70. })]);
        let grouped = r#"{ "controls": [
            { "id": "box", "kind": "group", "place": [5, 6, 80, 80] },
            { "id": "view", "kind": "web", "place": [1, 2, 9, 9], "parent": "box" } ] }"#;
        assert_eq!(webs(grouped).unwrap(), [("view".to_owned(), Place { x: 6., y: 8., w: 9., h: 9. })]);
        let wrong = r#"{ "controls": [{ "id": "view", "kind": "web", "page": "x" }] }"#;
        assert_eq!(webs(wrong).unwrap_err(), "view: there is no page");
    }

    #[test]
    fn a_wrong_form_says_what_is_wrong() {
        let one = |control: &str| form(&format!(r#"{{ "width": 1, "height": 1, "controls": [{control}] }}"#)).unwrap_err();
        assert_eq!(one(r#"{ "id": "a", "kind": "knob", "place": [0,0,1,1] }"#), "a: there is no kind \"knob\"");
        assert_eq!(one(r#"{ "id": "a", "kind": "text", "place": [0,0,1,1], "text": "x" }"#), "a: there is no text");
        assert_eq!(one(r#"{ "id": "a", "kind": "text" }"#), "a: place is not [left, top, width, height]");
        assert_eq!(one(r#"{ "id": "a", "kind": "check", "parent": "g", "place": [0,0,1,1] }"#), "a: no group g stands before it");
    }

    #[test]
    fn dc_p1ef1__a_text_that_picks_is_a_box_for_cells() {
        let one = |control: &str| form(&format!(r#"{{ "width": 1, "height": 1, "controls": [{control}] }}"#));
        let made = one(r#"{ "id": "a", "kind": "text", "place": [0,0,90,18], "picks": "formula", "value": "=A1" }"#).unwrap();
        assert_eq!((&made.controls[0].kind, &made.controls[0].value), (&Kind::Reference { folded: false }, &Value::Text("=A1".into())));
        assert_eq!(made.controls[0].marks, [(PICKS.to_owned(), PICKS_FORMULA.to_owned())]);
        let wrong = one(r#"{ "id": "a", "kind": "text", "place": [0,0,1,1], "picks": "cells" }"#).unwrap_err();
        assert_eq!(wrong, "a: picks is reference or formula, not cells");
        assert!(one(r#"{ "id": "a", "kind": "text", "place": [0,0,1,1], "picks": "formula", "lines": true }"#).is_err());
    }

    #[test]
    fn events_are_told_as_json() {
        let changed = Event::Changed { id: "c".into(), value: Value::Rows(vec![2]) };
        assert_eq!(event(&changed).unwrap().to_string(), r#"{"event":"changed","id":"c","value":[2]}"#);
        assert_eq!(event(&Event::SubmenuLeft { id: "m".into() }), None);
    }
}
