//! The Workshop's page: what it says for what the program knows, and what its buttons ask of the program.
#![cfg(not(target_arch = "wasm32"))]

use dna_kit::Focus;
use dna_kit::files::{self, Carrier};
use dna_kit::workshop::{self, Kind};
use dna_shell::workbook::workshop::press;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

#[allow(dead_code)]
mod page;
use page::Page;

fn start(program: bool) -> (Page, Rc<RefCell<Vec<String>>>) {
    let page = Page::open();
    let asked = Rc::<RefCell<Vec<String>>>::default();
    let hears = asked.clone();
    files::serve(page.session, Carrier {
        program: program.then(|| Rc::new(move |name: &str| {
            hears.borrow_mut().push(name.to_owned());
            Ok(())
        }) as Rc<dyn Fn(&str) -> Result<(), String>>),
        read: Rc::new(|_, done| done(Ok(Vec::new()))),
        choose: Rc::new(|| Ok(())),
        download: Rc::new(|_, _| Ok(())),
    });
    (page, asked)
}

fn shown(page: &Page) -> Value {
    page.settle();
    dna_shell::workbook::probe(page.session)["workshop"].clone()
}

fn says(page: &Page, words: &str) -> bool {
    shown(page)["text"].as_array().unwrap().iter().any(|line| line.as_str().unwrap().contains(words))
}

fn has(page: &Page, id: &str) -> bool {
    shown(page)["buttons"].as_array().unwrap().iter().any(|button| button[0] == id)
}

/// What the program tells: Zed and VS Code are here, and `editor` opens macros.
fn told(system: &str, editor: Value, more: Value) -> String {
    let found = json!([{ "id": "vs-code", "name": "VS Code", "place": "/usr/bin/code" }, { "id": "zed", "name": "Zed", "place": "/usr/bin/zed" }]);
    let kinds: serde_json::Map<_, _> = Kind::ALL.iter().map(|kind| {
        let editor = if *kind == Kind::Vba { editor.clone() } else { Value::Null };
        (kind.id().to_owned(), json!({ "editor": editor, "gone": null, "chosen": !editor.is_null(), "found": found }))
    }).collect();
    let mut told = json!({ "system": system, "kinds": kinds, "projects": [], "at": null, "waits": null, "excel_xloil": null });
    told.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    told.to_string()
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn the_first_alt_f11_asks_for_an_editor_and_the_choice_leads_back_to_the_sheet() {
    let (page, asked) = start(true);
    assert!(page.press("Alt+F11", Focus::Stage));
    assert_eq!(asked.take(), ["macros.edit"]);
    assert!(shown(&page).is_null(), "the program decides whether there is a question");
    workshop::hear(page.session, &told("linux", Value::Null, json!({ "at": "vba", "waits": "macros" }))).unwrap();
    assert_eq!(shown(&page)["at"], "vba");
    assert!(says(&page, "The macros open as soon as you have chosen"));
    assert!(has(&page, "workshop.choose:vba:vs-code") && has(&page, "workshop.choose:vba:folder") && has(&page, "workshop.point:vba"));
    press(page.session, "workshop.choose:vba:zed");
    assert_eq!(asked.take(), ["workshop.choose:vba:zed"]);
    workshop::hear(page.session, &told("linux", json!({ "id": "zed", "name": "Zed", "place": "/usr/bin/zed" }), json!({}))).unwrap();
    assert!(shown(&page).is_null(), "the macros are open, in front of the sheet");
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn the_workshop_opens_by_its_key_and_changes_an_editor() {
    let (page, asked) = start(true);
    assert!(page.press("Alt+Shift+F11", Focus::Stage));
    assert_eq!(asked.take(), ["workshop.look"]);
    let zed = json!({ "id": "zed", "name": "Zed", "place": "/usr/bin/zed" });
    workshop::hear(page.session, &told("linux", zed.clone(), json!({}))).unwrap();
    assert_eq!(shown(&page)["states"], json!(["Opens in Zed", "Not set up", "Only on Windows", "Only on Windows", "Not set up"]));
    assert!(!has(&page, "workshop.choose:vba:vs-code"), "the others stand behind Change");
    press(page.session, "change");
    press(page.session, "workshop.choose:vba:vs-code");
    assert_eq!(asked.take(), ["workshop.choose:vba:vs-code"]);
    workshop::hear(page.session, &told("linux", json!({ "id": "vs-code", "name": "VS Code", "place": "/usr/bin/code" }), json!({}))).unwrap();
    assert!(says(&page, "VS Code (/usr/bin/code)"), "it stays open: nothing waited");
    press(page.session, "back");
    assert_eq!(asked.take(), ["workshop.close"]);
    assert!(shown(&page).is_null());
    // The older command leads to the same choice.
    assert!(page.session.command(dna_kit::macro_editor::CHOOSE).is_ok());
    assert!(has(&page, "workshop.choose:vba:zed"));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn an_editor_that_is_gone_is_named_and_projects_open_from_the_list() {
    let (page, asked) = start(true);
    page.session.command(workshop::OPEN).unwrap();
    let mut gone: Value = serde_json::from_str(&told("windows", Value::Null, json!({ "projects": [
        { "folder": "/code/Pricing", "name": "Pricing", "kind": "dotnet", "there": true },
        { "folder": "/code/Old", "name": "Old", "kind": "dotnet", "there": false },
    ] }))).unwrap();
    gone["kinds"]["vba"]["gone"] = "Zed is no longer at /usr/bin/zed.".into();
    workshop::hear(page.session, &gone.to_string()).unwrap();
    assert_eq!(shown(&page)["states"][0], "Your editor is missing");
    assert!(says(&page, "Zed is no longer at /usr/bin/zed."));
    press(page.session, "kind:dotnet");
    assert!(has(&page, "workshop.open:/code/Pricing") && !has(&page, "workshop.open:/code/Old") && has(&page, "workshop.drop:/code/Old"));
    asked.take();
    press(page.session, "workshop.open:/code/Pricing");
    assert_eq!(asked.take(), ["workshop.open:/code/Pricing"]);
    // What costs money says so, and nothing of it is a download by DNA Calc.
    for (kind, name) in [("kind:python", "workshop.page:pyxll"), ("kind:java", "workshop.page:jinx")] {
        press(page.session, kind);
        assert!(has(&page, name) && says(&page, "commercial product"), "{kind}");
    }
    press(page.session, "kind:python");
    assert!(has(&page, "workshop.page:xloil") && says(&page, "Free and open source"));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn a_browser_page_explains_what_works_there() {
    let (page, asked) = start(false);
    assert!(page.press("Alt+F11", Focus::Stage));
    assert_eq!(shown(&page)["at"], "vba");
    assert!(says(&page, "can't start a code editor") && has(&page, "command:macro.review"));
    for kind in Kind::ALL {
        press(page.session, &format!("kind:{}", kind.id()));
        assert!(says(&page, "In a browser"), "{kind:?}");
        assert!(!shown(&page)["buttons"].to_string().contains("workshop."), "nothing here needs the program");
    }
    assert!(asked.take().is_empty());
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn visual_studio_has_a_part_of_its_own_and_its_run_button_changes_only_when_asked() {
    let (page, asked) = start(true);
    assert!(page.press("Alt+Shift+F11", Focus::Stage));
    asked.take();
    let project = |run: Value| json!([{ "folder": r"C:\Rates", "name": "Rates", "kind": "dotnet", "there": true, "run": run }]);
    let tell = |system: &str, run: Value, studio: bool| {
        let mut told: Value = serde_json::from_str(&told(system, Value::Null, json!({ "at": "dotnet", "projects": project(run) }))).unwrap();
        if studio {
            told["kinds"]["dotnet"]["found"].as_array_mut().unwrap().push(json!({ "id": "visual-studio", "name": "Visual Studio", "place": "devenv.exe" }));
        }
        workshop::hear(page.session, &told.to_string()).unwrap();
    };
    let button = r"workshop.run:C:\Rates";
    tell("windows", Value::Null, false);
    assert!(has(&page, "workshop.page:visual-studio") && !has(&page, button));
    tell("windows", json!("lacks"), true);
    assert!(says(&page, "launchSettings.json") && !has(&page, "workshop.page:visual-studio"));
    assert!(asked.take().is_empty());
    press(page.session, button);
    assert_eq!(asked.take(), [button]);
    tell("windows", json!("has"), true);
    assert!(says(&page, "choose DNA Calc from the arrow") && !has(&page, button));
    tell("windows", json!("older"), true);
    assert!(says(&page, "of the older kind") && !has(&page, button));
    tell("linux", Value::Null, false);
    assert!(!says(&page, "Visual Studio"));
}
