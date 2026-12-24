//! One form with every kind of control, to look at in a browser. See `sample.html`.

use dna_forms::{Choose, Control, Event, Form, FormView, Handle, Kind, MenuItem, MenuRow, Place, Value, menu_size};
use leptos::prelude::*;

fn control(id: &str, kind: Kind, caption: &str, [x, y, w, h]: [f64; 4]) -> Control {
    Control {
        caption: caption.into(),
        marks: vec![("data-field".into(), id.into())],
        ..Control::new(id, kind, Place { x, y, w, h })
    }
}

fn rows(rows: &[&str]) -> Vec<Vec<String>> {
    rows.iter().map(|row| row.split('|').map(String::from).collect()).collect()
}

fn sample() -> Form {
    let choice = |id: &str, caption: &str, y: f64, on: bool| Control {
        parent: Some("series".into()),
        value: Value::Flag(Some(on)),
        key: caption.chars().next(),
        ..control(id, Kind::Choice { group: "series".into() }, caption, [9.0, y, 70.0, 15.0])
    };
    let label = |id: &str, caption: &str, y: f64| control(id, Kind::Label { wrap: false }, caption, [110.0, y, 60.0, 14.0]);
    let text = Kind::Text { lines: false, secret: false, locked: false, most: 0 };
    let list = Kind::List { columns: vec![60.0, 80.0], choose: Choose::One, marks: false };
    let marked = Kind::List { columns: vec![], choose: Choose::Many, marks: true };
    Form {
        title: "Series".into(),
        width: 400.0,
        height: 300.0,
        controls: vec![
            Control {
                items: rows(&["Number", "Alignment", "Font"]),
                value: Value::Rows(vec![0]),
                ..control("tabs", Kind::Tabs, "", [6.0, 6.0, 388.0, 20.0])
            },
            control("series", Kind::Group, "Series in", [9.0, 34.0, 90.0, 66.0]),
            choice("series=rows", "Rows", 14.0, true),
            choice("series=columns", "Columns", 32.0, false),
            label("step-label", "Step value:", 39.0),
            Control { value: Value::Text("1".into()), ..control("step", text.clone(), "", [172.0, 36.0, 70.0, 18.0]) },
            control("step-spin", Kind::Spin, "", [243.0, 36.0, 13.0, 18.0]),
            label("kind-label", "Type:", 63.0),
            Control {
                items: rows(&["Linear", "Growth", "Date", "AutoFill"]),
                value: Value::Rows(vec![0]),
                ..control("kind", Kind::Drop, "", [172.0, 60.0, 84.0, 18.0])
            },
            Control { value: Value::Flag(Some(true)), key: Some('T'), ..control("trend", Kind::Check, "Trend", [110.0, 84.0, 70.0, 15.0]) },
            Control { value: Value::Flag(None), ..control("mixed", Kind::Check, "Mixed", [180.0, 84.0, 70.0, 15.0]) },
            Control { enabled: false, ..control("grey", text, "", [270.0, 36.0, 70.0, 18.0]) },
            Control {
                items: rows(&["Sales|=A1:A5", "Costs|=B1:B5", "Total|=C1", "Tax|=D1", "Net|=E1", "Rate|=F1"]),
                value: Value::Rows(vec![1]),
                ..control("names", list, "", [9.0, 110.0, 180.0, 70.0])
            },
            Control {
                items: rows(&["Column A", "Column B", "Column C"]),
                value: Value::Rows(vec![0, 2]),
                ..control("columns", marked, "", [200.0, 110.0, 120.0, 70.0])
            },
            control("hole", Kind::Hole, "", [9.0, 190.0, 180.0, 40.0]),
            Control { value: Value::Text("Two\nlines".into()), ..control("note", Kind::Text { lines: true, secret: false, locked: false, most: 0 }, "", [200.0, 190.0, 120.0, 40.0]) },
            control("ok", Kind::Button { default: true }, "OK", [260.0, 268.0, 62.0, 21.0]),
            control("cancel", Kind::Button { default: false }, "Cancel", [328.0, 268.0, 62.0, 21.0]),
        ],
    }
}

/// A menu is a form of its own; so is its submenu.
fn menu(rows: Vec<MenuRow>) -> Form {
    let (width, height) = menu_size(&rows);
    let list = Control { menu: rows, ..control("menu", Kind::Menu, "", [0.0, 0.0, width, height]) };
    Form { title: "Menu".into(), width, height, controls: vec![list] }
}

fn menu_rows(open: bool) -> Vec<MenuRow> {
    let item = |id: &str, caption: &str, shortcut: &str| MenuItem {
        key: caption.chars().next(),
        shortcut: shortcut.into(),
        marks: vec![("data-command".into(), id.into())],
        ..MenuItem::new(id, caption)
    };
    vec![
        MenuRow::Heading("Clipboard".into()),
        MenuRow::Item(item("cut", "Cut", "Ctrl+X")),
        MenuRow::Item(item("copy", "Copy as picture", "Ctrl+Shift+C")),
        MenuRow::Item(MenuItem { enabled: false, ..item("paste", "Paste", "Ctrl+V") }),
        MenuRow::Line,
        MenuRow::Item(MenuItem { submenu: Some(open), ..item("special", "Special", "") }),
        MenuRow::Item(MenuItem { checked: true, ..item("wrap", "Wrap text", "") }),
    ]
}

fn main() {
    leptos::mount::mount_to_body(|| {
        let (form, log) = (RwSignal::new(sample()), RwSignal::new(Vec::<String>::new()));
        let handle = Handle::default();
        let on_event = Callback::new(move |event: Event| {
            log.update(|log| log.push(format!("{event:?}")));
            match event {
                Event::Changed { id, value } => form.update(|form| {
                    for control in &mut form.controls {
                        if control.id == id {
                            control.value = value.clone();
                        } else if id.starts_with("series=") && control.id.starts_with("series=") {
                            control.value = Value::Flag(Some(false));
                        }
                    }
                }),
                Event::Stepped { up, .. } => form.update(|form| {
                    for control in form.controls.iter_mut().filter(|control| control.id == "step") {
                        let Value::Text(text) = &control.value else { continue };
                        let now = text.parse::<i32>().unwrap_or(0);
                        control.value = Value::Text((now + if up { 1 } else { -1 }).to_string());
                    }
                }),
                Event::EnteredHole { id, forwards } => handle.focus_beside(Some(&id), forwards),
                _ => {}
            }
        });
        let hole: dna_forms::Hole = std::sync::Arc::new(|id| view! { <p>{format!("the owner's own: {id}")}</p> }.into_any());
        let submenu = RwSignal::new(None::<f64>);
        let rows = Signal::derive(move || menu(menu_rows(submenu.get().is_some())));
        let submenu_rows = Signal::derive(|| menu(["Values", "Formulas", "Formats"].map(|id| MenuRow::Item(MenuItem::new(id, id))).to_vec()));
        let on_menu = Callback::new(move |event: Event| {
            log.update(|log| log.push(format!("{event:?}")));
            match event {
                Event::Submenu { top, .. } => submenu.set(Some(top)),
                Event::SubmenuLeft { .. } => submenu.set(None),
                _ => {}
            }
        });
        view! {
            <div id="menus" style:position="relative" style:z-index="1" style:float="right" style:margin-right="6rem">
                <FormView form=rows on_event=on_menu />
                {move || submenu.get().map(|top| view! {
                    <div id="submenu" style:position="absolute" style:left="100%" style:top=format!("{top}pt")>
                        <FormView form=submenu_rows on_event=on_menu />
                    </div>
                })}
            </div>
            <FormView form=form handle=handle on_event=on_event hole=hole />
            <pre id="log">{move || log.get().join("\n")}</pre>
        }
    });
}
