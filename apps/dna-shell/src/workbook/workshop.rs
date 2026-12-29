//! The Workshop's page: at the left the kinds of code and the person's projects, at the right one kind: what opens it,
//! what works there and how it is connected. What is chosen, and which editors there are, the program knows
//! (`dna_kit::workshop`). Everything that changes something on the computer is a button that says so, or a command shown
//! for the person to run.

use dna_forms::{Control, Face, Form, Kind as Look, Place, Value};
use dna_kit::pane_form::{Column, mark};
use dna_kit::workshop::{self, Kind, Known, RunButton, System, Told};
use dna_kit::{Session, icons};
use leptos::prelude::*;

use super::full_page::{self, FullPage};

const BACK: &str = "back";
const CHANGE: &str = "change";
const KEEP: &str = "keep";
/// The button that copies the lines of a piece, by the piece's number.
const LINES: &str = "lines ";
/// Before the number in the name of a button that is on the page a second time.
const AGAIN: char = '\u{2}';
const EDGE: f64 = 9.;
const GAP: f64 = 6.;
const ROW: f64 = 21.;
/// The longest line of text that reads well.
const TEXT: f64 = 480.;
const ADD_INS: &str = dna_kit::dialogs::add_ins::OPEN;
const SECURITY: &str = dna_kit::dialogs::macro_security::OPEN;
/// The macros of the workbook, as a list to run and read.
const MACROS: &str = "macro.review";

/// A piece of the right side.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Title(&'static str),
    Heading(&'static str),
    Text(String),
    /// What stands in the way.
    Warning(String),
    /// Buttons beside each other: what each does, and its caption.
    Buttons(Vec<(String, String)>),
    /// A button and where its editor or project is.
    Placed(String, String, String),
    /// Lines to run or to copy, with what they do.
    Lines(&'static str),
}

fn text(text: impl Into<String>) -> Piece {
    Piece::Text(text.into())
}

fn button(act: impl Into<String>, caption: impl Into<String>) -> (String, String) {
    (act.into(), caption.into())
}

/// The button that opens one of the program's pages on the web.
fn page(name: &str, caption: &str) -> (String, String) {
    (format!("workshop.page:{name}"), caption.into())
}

fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Vba => "VBA",
        Kind::Dotnet => "C#, VB.NET and F#",
        Kind::Python => "Python",
        Kind::Java => "Java",
        Kind::Javascript => "JavaScript",
    }
}

/// How ready a kind of code is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    /// Nothing is chosen.
    Open,
    Missing(String),
    Ready(String),
    /// Not on this system.
    Never(&'static str),
}

impl State {
    fn color(&self) -> &'static str {
        match self {
            Self::Open => "none",
            Self::Missing(_) => "#d99a00",
            Self::Ready(_) => "#2e9e4f",
            Self::Never(_) => "#9a9a9a",
        }
    }

    fn line(&self) -> String {
        match self {
            Self::Open => "Not set up".into(),
            Self::Missing(why) => why.clone(),
            Self::Ready(editor) => format!("Opens in {editor}"),
            Self::Never(why) => (*why).into(),
        }
    }
}

fn state(told: Option<&Told>, kind: Kind) -> State {
    let Some(told) = told else {
        return State::Never(match kind {
            Kind::Python | Kind::Java => "Not in a browser",
            _ => "In the app on your computer",
        });
    };
    if told.system != System::Windows && matches!(kind, Kind::Python | Kind::Java) {
        return State::Never("Only on Windows");
    }
    match told.kinds.get(&kind) {
        Some(Known { gone: Some(_), .. }) => State::Missing("Your editor is missing".into()),
        Some(Known { editor: Some(editor), .. }) if editor.name.is_empty() => State::Ready("an editor you start yourself".into()),
        Some(Known { editor: Some(editor), .. }) => State::Ready(editor.name.clone()),
        _ => State::Open,
    }
}

/// What the right side says of `kind`. `changing`: the person wants another editor.
fn pieces(told: Option<&Told>, kind: Kind, changing: bool) -> Vec<Piece> {
    let mut all = vec![Piece::Title(name(kind)), text(about(kind))];
    let Some(told) = told else {
        all.extend(in_a_browser(kind));
        return all;
    };
    if let State::Never(_) = state(Some(told), kind) {
        all.extend(only_on_windows(kind));
        return all;
    }
    all.extend(editor(told, kind, changing));
    match kind {
        Kind::Vba => all.extend(vba(told)),
        Kind::Dotnet => all.extend(dotnet(told.system)),
        Kind::Python => all.extend(python(told)),
        Kind::Java => all.extend(java()),
        Kind::Javascript => all.extend(javascript()),
    }
    all
}

fn about(kind: Kind) -> &'static str {
    match kind {
        Kind::Vba => "The macros inside the open workbook. Alt+F11 opens them, as in Excel.",
        Kind::Dotnet => "Add-ins with your own functions, ribbon buttons and panes, made with Excel-DNA, which is free. The same add-in works in Excel.",
        Kind::Python => "Your own functions and macros in Python. An add-in brings Python into the sheet, and there are two to choose from. Both work in Excel too.",
        Kind::Java => "Your own functions and macros in Java, Scala, Kotlin or Clojure. An add-in called Jinx brings them into the sheet. It works in Excel too.",
        Kind::Javascript => "Office Add-ins: functions and panes in JavaScript or TypeScript. The same add-in works in Excel.",
    }
}

/// What opens this kind of code, and the choice of it.
fn editor(told: &Told, kind: Kind, changing: bool) -> Vec<Piece> {
    let none = Known::default();
    let known = told.kinds.get(&kind).unwrap_or(&none);
    let id = kind.id();
    let mut all = Vec::new();
    let waits = told.waits.as_deref().map(|waits| if waits == "macros" { "The macros open".to_owned() } else { format!("{waits} opens") });
    if let (Some(waits), true) = (&waits, known.editor.is_none()) {
        all.push(text(format!("{waits} as soon as you have chosen what to open {} in.", if waits.ends_with("open") { "them" } else { "it" })));
    }
    if let Some(gone) = &known.gone {
        all.push(Piece::Warning(format!("{gone} If it comes back, it opens again by itself. Or choose another:")));
    }
    match &known.editor {
        Some(editor) if !changing => {
            all.push(Piece::Heading("Opens in"));
            all.push(text(if editor.name.is_empty() {
                "An editor you start yourself. DNA Calc shows you the folder with the files.".to_owned()
            } else {
                format!("{} ({})", editor.name, editor.place)
            }));
            let mut buttons = Vec::new();
            if kind == Kind::Vba {
                buttons.push(button("command:macros.edit", "Open the macros"));
            }
            buttons.push(button(CHANGE, "Change…"));
            if known.chosen {
                buttons.push(button(format!("workshop.forget:{id}"), "Forget this choice"));
            }
            all.push(Piece::Buttons(buttons));
        }
        _ => {
            all.push(Piece::Heading("What do you write in?"));
            if known.found.is_empty() {
                all.push(text("DNA Calc found no code editor on this computer. VS Code is a free one from Microsoft. The button opens its download page; DNA Calc installs nothing."));
                all.push(Piece::Buttons(vec![page("vs-code", "Get VS Code…")]));
            }
            all.extend(known.found.iter().map(|editor| {
                Piece::Placed(format!("workshop.choose:{id}:{}", editor.id), editor.name.clone(), editor.place.clone())
            }));
            let mut others = vec![button(format!("workshop.point:{id}"), "Another program…")];
            others.push(button(format!("workshop.choose:{id}:folder"), "Just show me the folder"));
            if changing && known.editor.is_some() {
                others.push(button(KEEP, "Keep it as it is"));
            }
            all.push(Piece::Buttons(others));
        }
    }
    if kind != Kind::Vba {
        all.push(Piece::Heading("Your projects"));
        let own: Vec<_> = told.projects.iter().filter(|project| project.kind == kind).collect();
        if own.is_empty() {
            all.push(text("None yet. Choose a project's folder, and it opens from here from then on. DNA Calc changes nothing in it by itself."));
        }
        for project in own {
            if project.there {
                all.push(Piece::Placed(format!("workshop.open:{}", project.folder), project.name.clone(), project.folder.clone()));
                let run = (project.run == Some(RunButton::Lacks)).then(|| button(format!("workshop.run:{}", project.folder), "Add DNA Calc to its Run button"));
                all.push(Piece::Buttons(run.into_iter().chain([
                    button(format!("workshop.show:{}", project.folder), "Show the folder"),
                    button(format!("workshop.drop:{}", project.folder), "Take off this list"),
                ]).collect()));
            } else {
                all.push(Piece::Warning(format!("{} is no longer there.", project.folder)));
                all.push(Piece::Buttons(vec![button(format!("workshop.drop:{}", project.folder), "Take off this list")]));
            }
        }
        all.push(Piece::Buttons(vec![button(format!("workshop.add:{id}"), "Add a project's folder…")]));
        all.extend(visual_studio(told, kind));
    }
    all
}

/// The lines that connect Neovim, as CalcVBA's docs/reference/EDITORS.md has them.
const NEOVIM: &str = r#"vim.filetype.add({ extension = { bas = "vb", cls = "vb", frm = "vb" } })
vim.lsp.config("calcvba", {
  cmd = { "calcvba-cli", "lsp" },
  filetypes = { "vb" },
  root_dir = function(buffer, use)
    use(vim.fs.root(buffer, function(name) return name:match("%.basproj$") ~= nil end))
  end,
})
vim.lsp.enable("calcvba")"#;

fn vba(told: &Told) -> Vec<Piece> {
    let Some(editor) = told.kinds.get(&Kind::Vba).and_then(|known| known.editor.as_ref()) else { return Vec::new() };
    let mut all = vec![Piece::Heading("What works")];
    if editor.id == "dna-kode" {
        all.push(text("Your edits come into the workbook as you type. Errors, completion and debugging are built in."));
    } else {
        all.push(text("Your edits come into the workbook when you save a file in the editor. The workbook's own file changes only when you save the workbook."));
        all.push(Piece::Heading("Errors, completion and debugging"));
        match editor.id.as_str() {
            "vs-code" | "vscodium" | "cursor" => {
                all.push(text("The CalcVBA extension for VS Code has all three, and your edits then come as you type. It isn't in the marketplace yet. The page says how to add it."));
            }
            "neovim" => {
                all.push(text("Neovim 0.11 or later gets them from CalcVBA, which comes with DNA Calc. Put these lines in your init.lua. DNA Calc doesn't change that file."));
                all.push(Piece::Lines(NEOVIM));
            }
            _ => all.push(text("An editor that can start a language server gets them from CalcVBA, which comes with DNA Calc. The page has the command.")),
        }
        all.push(Piece::Buttons(vec![page("editors", "How to connect an editor…")]));
    }
    all.push(Piece::Heading("Stop in a running macro"));
    all.push(text("This is off until you turn it on, because macros run slower with it. The workbook's macros must be allowed to run."));
    all.push(Piece::Buttons(vec![button("command:macros.debug", "Debugging on or off"), button(format!("command:{SECURITY}"), "Macro security…")]));
    all
}

/// Visual Studio is what most people who make Excel-DNA add-ins have.
fn visual_studio(told: &Told, kind: Kind) -> Vec<Piece> {
    if kind != Kind::Dotnet || told.system != System::Windows {
        return Vec::new();
    }
    let mut all = vec![Piece::Heading("Visual Studio")];
    if !told.kinds.get(&kind).is_some_and(|known| known.found.iter().any(|editor| editor.id == "visual-studio")) {
        all.push(text("Microsoft's own editor for .NET, for Windows. It builds and debugs Excel-DNA add-ins, those for .NET Framework too. DNA Calc didn't find it on this computer. Its Community edition is free for many people."));
        all.push(Piece::Buttons(vec![page("visual-studio", "Get Visual Studio…"), page("debug", "How it works with DNA Calc…")]));
        return all;
    }
    let runs = |state| told.projects.iter().any(|project| project.run == Some(state));
    all.push(text("F5 there builds your add-in, starts DNA Calc with it and stops at your breakpoints, as it does with Excel."));
    if runs(RunButton::Lacks) {
        all.push(text("Add DNA Calc to its Run button puts one more entry in the project's Properties\\launchSettings.json. Everything else in that file stays, the entry for Excel too."));
    }
    if runs(RunButton::Has) {
        all.push(text("In Visual Studio, choose DNA Calc from the arrow beside the Run button. It keeps your choice."));
    }
    if runs(RunButton::Older) {
        all.push(text("A project of the older kind has no such list. The guide says where Visual Studio keeps its program to start."));
    }
    all.push(Piece::Buttons(vec![page("debug", "How it works with DNA Calc…")]));
    all
}

fn dotnet(system: System) -> Vec<Piece> {
    let mut all = vec![
        Piece::Heading("Start a new add-in"),
        text("You need Microsoft's .NET SDK, which is free. These lines get Excel-DNA's templates and make a project with one working function, in a new folder below the one you are in:"),
        Piece::Lines("dotnet new install ExcelDna.Templates\ndotnet new excelfunc -o MyFunctions"),
        text("Add -lang VB or -lang F# to the second line for those languages. The template names .NET 6, which Microsoft no longer supports: in the project file, change net6.0-windows to net10.0-windows. Then add the new folder here."),
        Piece::Buttons(vec![page("dotnet", "Get the .NET SDK…"), page("excel-dna", "About Excel-DNA…")]),
        Piece::Heading("Use it in the sheet"),
    ];
    if system == System::Windows {
        all.push(text("After a build, load the .xll from the project's bin folder in the Add-ins window. Windows holds the file of a loaded add-in, so unload it there before you build again."));
    } else {
        all.push(text("An .xll is a Windows program. Here an add-in has to be built for this system, or on Linux tried with Windows compatibility. The guide says which add-ins work where."));
    }
    let mut buttons = vec![button(format!("command:{ADD_INS}"), "Add-ins…")];
    if system != System::Windows {
        buttons.push(page("add-ins", "Which add-ins work where…"));
    }
    all.push(Piece::Buttons(buttons));
    all
}

fn python(told: &Told) -> Vec<Piece> {
    let mut all = vec![
        Piece::Heading("xlOil"),
        text("Free and open source, for Python 3.7 to 3.14. To install it, run these two lines in the Python you want to use:"),
        Piece::Lines("pip install xlOil\nxloil install"),
        text("The first downloads xlOil. The second also sets it up in Excel, if you have Excel."),
    ];
    if let Some(place) = &told.excel_xloil {
        all.push(text(format!("xlOil is set up on this computer. To use it here too, load this file in the Add-ins window: {place}")));
    }
    all.extend([
        Piece::Buttons(vec![page("xloil", "About xlOil…"), button(format!("command:{ADD_INS}"), "Add-ins…")]),
        Piece::Heading("PyXLL"),
        text("A commercial product of another company, with a trial of 30 days. You buy it from its makers, not from us. To install it, run these two lines:"),
        Piece::Lines("pip install pyxll\npyxll install"),
        text("The second also sets it up in Excel. To use it here too, run pyxll status, which says where pyxll.xll is, and load that file in the Add-ins window. DNA Calc and Excel then read the same pyxll.cfg."),
        Piece::Buttons(vec![page("pyxll", "PyXLL's website (commercial)…"), button(format!("command:{ADD_INS}"), "Add-ins…")]),
    ]);
    all
}

fn java() -> Vec<Piece> {
    vec![
        Piece::Heading("Jinx"),
        text("A commercial product of the company that makes PyXLL, with a trial of 30 days. You buy it from its makers, not from us. You also need Java, and a JDK to compile your code."),
        text("Unpack Jinx into a folder. The file jinx.ini there names your jars and classes. Then load jinx64.xll from that folder in the Add-ins window. Jinx reads a jar again after you build it."),
        Piece::Buttons(vec![page("jinx", "Jinx's website (commercial)…"), button(format!("command:{ADD_INS}"), "Add-ins…")]),
    ]
}

fn javascript() -> Vec<Piece> {
    vec![
        Piece::Heading("Use it in the sheet"),
        text("In the Add-ins window, choose the manifest.xml in your project. DNA Calc takes the add-in's files from the same folder, so you need no web server. After you build again, load it once more."),
        Piece::Buttons(vec![button(format!("command:{ADD_INS}"), "Add-ins…"), page("office-js", "How to make an Office Add-in…")]),
    ]
}

fn only_on_windows(kind: Kind) -> Vec<Piece> {
    vec![
        Piece::Heading("Not on this computer"),
        text(if kind == Kind::Java {
            "Jinx exists only for Windows. It is a commercial product."
        } else {
            "xlOil, which is free, and PyXLL, which is a commercial product, are both made for Windows. A build of xlOil for Linux is being tried and isn't out yet."
        }),
        Piece::Buttons(if kind == Kind::Java {
            vec![page("jinx", "Jinx's website (commercial)…")]
        } else {
            vec![page("xloil", "About xlOil…"), page("pyxll", "PyXLL's website (commercial)…")]
        }),
    ]
}

fn in_a_browser(kind: Kind) -> Vec<Piece> {
    let (words, command) = match kind {
        Kind::Vba => ("A web page can't start a code editor on your computer. Here you can read the macros and run them. To change them, open the workbook in DNA Calc on your computer.", Some((MACROS, "Macros…"))),
        Kind::Dotnet => ("An add-in made for Windows can't run in a web page. One that only calculates can often be built again for the browser. You write and build it on your computer.", Some((ADD_INS, "Add-ins…"))),
        Kind::Python => ("Python add-ins don't work in a web page. DNA Calc for Windows works with xlOil, which is free, and with PyXLL, which is a commercial product.", None),
        Kind::Java => ("Jinx doesn't work in a web page. It is a commercial product for Windows.", None),
        Kind::Javascript => ("An Office Add-in works here. Put its manifest.xml and its files in one .zip and choose that in the Add-ins window.", Some((ADD_INS, "Add-ins…"))),
    };
    let mut all = vec![Piece::Heading("In a browser"), text(words)];
    all.extend(command.map(|(command, caption)| Piece::Buttons(vec![button(format!("command:{command}"), caption)])));
    all
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    let Some(at) = workshop::at(session) else { return serde_json::Value::Null };
    let told = workshop::told(session);
    let right = right(told.as_ref(), at, workshop::changing(session), (600., 400.));
    serde_json::json!({
        "at": at.id(),
        "states": Kind::ALL.map(|kind| state(told.as_ref(), kind).line()),
        "text": right.controls.iter().filter(|control| matches!(control.kind, Look::Label { .. })).map(|control| &control.caption).collect::<Vec<_>>(),
        "buttons": right.controls.iter().filter(|control| matches!(control.kind, Look::Button { .. })).map(|control| (&control.id, &control.caption)).collect::<Vec<_>>(),
    })
}

/// Presses a button of the page by its name, as a click does.
pub fn press(session: Session, id: &str) {
    let id = id.split_once(AGAIN).map_or(id, |(id, _)| id);
    if id == BACK {
        workshop::close(session);
    } else if id == CHANGE || id == KEEP {
        workshop::change(session, id == CHANGE);
    } else if let Some(kind) = Kind::ALL.into_iter().find(|kind| id == format!("kind:{}", kind.id())) {
        workshop::turn_to(session, kind);
    } else if let Some(command) = id.strip_prefix("command:") {
        // What the command opens takes the page's place.
        workshop::close(session);
        let command = [ADD_INS, SECURITY, MACROS, "macros.edit", "macros.debug"].into_iter().find(|known| *known == command);
        if let Some(command) = command
            && let Err(why) = session.command(command)
        {
            session.say(session.command_error(&why));
        }
    } else if let Some(at) = id.strip_prefix(LINES).and_then(|at| at.parse::<usize>().ok()) {
        let all = untrack(|| Some(pieces(workshop::told(session).as_ref(), workshop::at(session)?, workshop::changing(session))));
        if let Some(Piece::Lines(lines)) = all.as_ref().and_then(|all| all.get(at)) {
            copy(session, lines);
        }
    } else {
        match workshop::ask(session, id) {
            Ok(()) if id.starts_with("workshop.choose:") => workshop::change(session, false),
            Ok(()) => {}
            Err(why) => session.say(why),
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn copy(session: Session, lines: &str) {
    use leptos::wasm_bindgen::{JsValue, closure::Closure};
    let written = Closure::once(move |_: JsValue| session.say("Copied."));
    let refused = Closure::once(move |_: JsValue| session.say("The page may not copy here. Select the lines and press Ctrl+C."));
    let _ = window().navigator().clipboard().write_text(lines).then2(&written, &refused);
    written.forget();
    refused.forget();
}

#[cfg(not(target_arch = "wasm32"))]
fn copy(session: Session, _: &str) {
    session.say("Copied.");
}

pub(super) fn view(session: Session, stage: NodeRef<leptos::html::Main>) -> impl IntoView {
    let shown = NodeRef::<leptos::html::Dialog>::new();
    dna_kit::dialog::show_modal(shown);
    let open = Memo::new(move |_| workshop::at(session).is_some());
    full_page::keys_go_back(open, stage);
    view! {
        <Show when=move || open.get()>
            <dialog class="dna-file-page" data-dnacalc="workshop" node_ref=shown data-dna-action-field aria-label="Workshop"
                on:cancel=move |event: leptos::ev::Event| {
                    event.prevent_default();
                    workshop::close(session);
                }>
                {full_page::inside(session, FullPage {
                    name: "Workshop",
                    left: move |size| left(workshop::told(session).as_ref(), workshop::at(session), size),
                    right: move |size| {
                        let at = workshop::at(session).unwrap_or(Kind::Vba);
                        right(workshop::told(session).as_ref(), at, workshop::changing(session), size)
                    },
                    pressed: move |id: String| press(session, &id),
                    letter: |_: &str| false,
                    first: Callback::new(move |()| format!("kind:{}", untrack(|| workshop::at(session)).unwrap_or(Kind::Vba).id())),
                    leave: Callback::new(move |()| workshop::close(session)),
                })}
            </dialog>
        </Show>
    }
}

/// The page's two sides, in points, for tests that look at what is drawn.
pub fn forms(told: Option<&Told>, at: Kind, changing: bool, list: (f64, f64), part: (f64, f64)) -> [Form; 2] {
    [left(told, Some(at), list), right(told, at, changing, part)]
}

fn left(told: Option<&Told>, at: Option<Kind>, size: (f64, f64)) -> Form {
    let mut column = Column::new(size.0, EDGE);
    let entry = |id: String, caption: &str, inside: &str, y: f64| Control {
        caption: caption.into(),
        picture: Some(icons::file(inside)),
        marks: vec![mark("data-workshop", id.clone())],
        ..Control::new(id, Look::RibbonButton { large: false, arrow: Default::default() }, Place { x: 3., y, w: size.0 - 6., h: ROW })
    };
    column.controls.push(entry(BACK.into(), "Back", super::file_page::picture(super::file_page::BACK), column.top));
    column.top += ROW + GAP;
    column.top = column.text("title".into(), "Workshop", EDGE, true, Vec::new()) + 3.;
    for kind in Kind::ALL {
        let state = state(told, kind);
        let here = at == Some(kind);
        let ring = format!(r#"<circle cx="8" cy="8" r="4.5" fill="{}"/>"#, state.color());
        let mut button = entry(format!("kind:{}", kind.id()), name(kind), &ring, column.top);
        button.value = Value::Face(Face { on: here.then_some(true), ..Face::default() });
        button.marks.extend(here.then(|| mark("aria-current", "true")));
        column.controls.push(button);
        column.top += ROW - 2.;
        column.top = column.text(format!("{} state", kind.id()), &state.line(), 21., false, Vec::new()) + 6.;
    }
    let projects: Vec<_> = told.iter().flat_map(|told| &told.projects).filter(|project| project.there).take(8).collect();
    if !projects.is_empty() {
        column.top += GAP;
        column.top = column.text("projects".into(), "My projects", EDGE, true, Vec::new()) + 3.;
        for project in projects {
            let picture = icons::picture("open").unwrap_or_default();
            let mut button = entry(format!("workshop.open:{}", project.folder), &project.name, picture, column.top);
            button.tip.clone_from(&project.folder);
            column.controls.push(button);
            column.top += ROW;
        }
    }
    column.top += GAP;
    column.top = column.text("neighbours".into(), "Elsewhere", EDGE, true, Vec::new()) + 3.;
    for (command, caption, note) in [
        (ADD_INS, "Add-ins…", "Load an add-in you have, and see which are loaded"),
        (SECURITY, "Macro security…", "What macros and add-ins may do"),
    ] {
        column.controls.push(entry(format!("command:{command}"), caption, r#"<path d="M3 8h10 M9 4l4 4-4 4"/>"#, column.top));
        column.top += ROW - 2.;
        column.top = column.text(format!("{command} note"), note, 21., false, Vec::new()) + 6.;
    }
    column.form("Workshop", size.1)
}

fn right(told: Option<&Told>, at: Kind, changing: bool, size: (f64, f64)) -> Form {
    let mut column = Column::new(size.0.min(TEXT + 2. * EDGE), EDGE);
    let wide = |caption: &str| dna_forms::text_size(caption, false, None).0 + 18.;
    let push = |column: &mut Column, id: &str, caption: &str, x: f64, w: f64| {
        // The same way to another window may stand on the page twice.
        let twice = column.controls.iter().filter(|control| control.marks.iter().any(|(_, value)| value == id)).count();
        let name = if twice == 0 { id.to_owned() } else { format!("{id}{AGAIN}{twice}") };
        column.controls.push(Control {
            caption: caption.into(),
            marks: vec![mark("data-workshop", id)],
            ..Control::new(name, Look::Button { default: false }, Place { x, y: column.top, w, h: ROW })
        });
    };
    for (at, piece) in pieces(told, at, changing).into_iter().enumerate() {
        let id = format!("text {at}");
        match piece {
            Piece::Title(title) => {
                column.text(id, title, EDGE, true, vec![mark("role", "heading")]);
                let title = column.controls.last_mut().expect("just placed");
                title.font = Some(("Segoe UI".into(), 14.));
                title.place.h = 20.;
                column.top += 20. + GAP;
            }
            Piece::Heading(heading) => {
                column.top += GAP;
                column.top = column.text(id, heading, EDGE, true, vec![mark("role", "heading")]) + 3.;
            }
            Piece::Text(text) => column.top = column.text(id, &text, EDGE, false, Vec::new()) + GAP,
            Piece::Warning(text) => column.top = column.text(id, &text, EDGE, false, vec![mark("role", "alert")]) + GAP,
            Piece::Buttons(buttons) => {
                let mut x = EDGE;
                for (id, caption) in buttons {
                    let w = wide(&caption);
                    if x > EDGE && x + w > column.width - EDGE {
                        x = EDGE;
                        column.top += ROW + 3.;
                    }
                    push(&mut column, &id, &caption, x, w);
                    x += w + GAP;
                }
                column.top += ROW + GAP;
            }
            Piece::Placed(act, caption, place) => {
                let w = wide(&caption).max(96.);
                push(&mut column, &act, &caption, EDGE, w);
                let top = column.top;
                column.top += 4.;
                let end = column.text(id, &place, EDGE + w + EDGE, false, Vec::new());
                column.top = end.max(top + ROW) + 3.;
            }
            Piece::Lines(lines) => {
                let w = wide("Copy");
                let rows = lines.lines().count() as f64;
                let place = Place { x: EDGE, y: column.top, w: column.width - 2. * EDGE - w - GAP, h: rows * 12.5 + 8. };
                column.controls.push(Control {
                    value: Value::Text(lines.to_owned()),
                    font: Some(("Consolas".into(), 9.)),
                    marks: vec![mark("aria-label", "Lines to copy")],
                    ..Control::new(id, Look::Text { lines: true, secret: false, locked: true, most: 0 }, place)
                });
                let x = column.width - EDGE - w;
                column.controls.push(Control {
                    caption: "Copy".into(),
                    marks: vec![mark("data-workshop", "copy")],
                    ..Control::new(format!("{LINES}{at}"), Look::Button { default: false }, Place { x, y: column.top, w, h: ROW })
                });
                column.top += place.h.max(ROW) + GAP;
            }
        }
    }
    let width = size.0;
    let mut form = column.form(name(at), size.1);
    form.width = width;
    form
}
