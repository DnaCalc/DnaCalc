//! `cargo xtask app play classic-preview <scenario.txt>... [--bundle <dir>] [--out <dir>]`: works
//! through a scenario as a person would and keeps a picture of the window after every step.
//!
//! The smoke cases prove that a control does what it promises. A scenario shows what doing a piece
//! of work in one view is like: it names what a person reads on the screen, uses only the mouse and
//! the keyboard, and goes on after a step that fails, so one run shows every place where the work
//! gets stuck. `index.html` in the output folder shows the pictures in order.
//!
//! One step a line; the scenarios are in `apps/dna-calc-preview/tests/scenarios`:
//!
//! ```text
//! open Budget                   a cast workbook (see `cargo xtask app cast`)
//! view Notebook                 the view menu in the title bar
//! click "New formula"           the visible thing with this text, label or placeholder
//! click "Delete" 2              the second one
//! click [data-cell=B3]          a place with no text of its own
//! double "…", right "…"         a double click, a right click
//! type "=1+1"                   into whatever has the keyboard (\n is Enter)
//! press Ctrl+Enter              one key with its modifiers
//! expect "216,000"              this text is visible (waits for it)
//! expect no "…"                 it is not
//! expect focus "Markdown"       the keyboard is in the thing with this label
//! say Why this step matters     a caption
//! ```

use super::{
    App, ESCAPE, Session, bundle, faults, open_attached, serve, settle, start_group, usage, webdriver,
};
use crate::accept::BROWSERS;
use crate::cargo::Workspace;
use crate::site::SiteHeaders;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub(super) enum Place {
    /// What a person reads there, and which of several.
    Text(String, usize),
    Css(String),
}

#[derive(Debug, PartialEq)]
pub(super) enum Press {
    Click,
    Double,
    Right,
}

#[derive(Debug, PartialEq)]
enum Step {
    Open(String),
    View(String),
    Point(Press, Place),
    Type(String),
    Press(String, String),
    Expect(String),
    ExpectNo(String),
    ExpectFocus(String),
    Say(String),
}

/// The text in double quotes at the start, and what follows it. A doubled quote stands for one, as in a formula.
fn quoted(text: &str) -> Result<(String, &str), String> {
    let mut rest = text.strip_prefix('"').ok_or("put the text in double quotes")?;
    let mut inside = String::new();
    loop {
        let (part, after) = rest.split_once('"').ok_or("the text has no closing quote")?;
        inside.push_str(part);
        match after.strip_prefix('"') {
            Some(more) => {
                inside.push('"');
                rest = more;
            }
            None => return Ok((inside.replace("\\n", "\n"), after.trim())),
        }
    }
}

fn whole(text: &str) -> Result<String, String> {
    match quoted(text)? {
        (text, "") => Ok(text),
        (_, more) => Err(format!("unexpected {more:?} after the text")),
    }
}

fn place(text: &str) -> Result<Place, String> {
    if text.starts_with('[') {
        return Ok(Place::Css(text.into()));
    }
    let (text, which) = quoted(text)?;
    let which = if which.is_empty() { 1 } else {
        which.parse().ok().filter(|which| *which > 0).ok_or("after the text comes only which one: 2")?
    };
    Ok(Place::Text(text, which))
}

fn key(name: &str) -> Result<String, String> {
    Ok(match name {
        "Enter" => "\u{E007}",
        "Escape" => ESCAPE,
        "Tab" => "\u{E004}",
        "Space" => " ",
        "Backspace" => "\u{E003}",
        "Delete" => "\u{E017}",
        "Left" => "\u{E012}",
        "Up" => "\u{E013}",
        "Right" => "\u{E014}",
        "Down" => "\u{E015}",
        "Home" => "\u{E011}",
        "End" => "\u{E010}",
        "Alt" => "\u{E00A}",
        "F2" => "\u{E032}",
        "F4" => "\u{E034}",
        "F9" => "\u{E039}",
        one if one.chars().count() == 1 => one,
        _ => return Err(format!("no key is called {name}")),
    }.into())
}

fn chord(text: &str) -> Result<Step, String> {
    let mut parts: Vec<_> = text.split('+').collect();
    let last = parts.pop().unwrap_or_default();
    let modifiers = parts.into_iter().map(|part| match part {
        "Ctrl" => Ok('\u{E009}'),
        "Shift" => Ok('\u{E008}'),
        "Alt" => Ok('\u{E00A}'),
        _ => Err(format!("no modifier is called {part}")),
    }).collect::<Result<String, _>>()?;
    // A key cap says B, and pressing it types b: the driver would hold Shift for the capital.
    let last = if last.len() == 1 { last.to_ascii_lowercase() } else { last.to_owned() };
    Ok(Step::Press(modifiers, key(&last)?))
}

fn step(line: &str) -> Result<Step, String> {
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    Ok(match verb {
        "open" => Step::Open(rest.into()),
        "view" => Step::View(rest.into()),
        "click" => Step::Point(Press::Click, place(rest)?),
        "double" => Step::Point(Press::Double, place(rest)?),
        "right" => Step::Point(Press::Right, place(rest)?),
        "type" => Step::Type(whole(rest)?),
        "press" => chord(rest)?,
        "expect" => match (rest.strip_prefix("no "), rest.strip_prefix("focus ")) {
            (Some(text), _) => Step::ExpectNo(whole(text)?),
            (_, Some(text)) => Step::ExpectFocus(whole(text)?),
            _ => Step::Expect(whole(rest)?),
        },
        "say" => Step::Say(rest.into()),
        _ => return Err(format!("no step is called {verb}")),
    })
}

struct Scenario {
    name: String,
    title: String,
    steps: Vec<(String, Step)>,
}

fn read(path: &Path) -> Result<Scenario, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut title = String::new();
    let mut steps = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if let Some(comment) = line.strip_prefix('#') {
            if title.is_empty() {
                title = comment.trim().into();
            }
        } else if !line.is_empty() {
            let step = step(line).map_err(|e| format!("{}:{}: {e}", path.display(), number + 1))?;
            steps.push((line.to_owned(), step));
        }
    }
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Ok(Scenario { name, title, steps })
}

/// Finds what a person would point at: the innermost visible things with this text, label or
/// placeholder. Returns the middle of the chosen one, or why it cannot be reached.
const FIND: &str = r#"
const [want, which] = [WANT, WHICH];
const plain = text => (text ?? '').replace(/\s+/g, ' ').trim();
const names = e => [e.children.length > 12 ? '' : e.innerText, e.getAttribute('aria-label'), e.getAttribute('placeholder'),
    e.tagName === 'INPUT' && /button|submit/.test(e.type) ? e.value : ''].map(plain);
const seen = e => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
const all = [...document.body.querySelectorAll('*')].filter(seen);
let found = all.filter(e => names(e).includes(plain(want)));
found = found.filter(e => !found.some(other => other !== e && e.contains(other)));
if (found.length < which) return {problem: `nothing visible says "${want}"` + (found.length ? ` ${which} times` : '')};
const e = found[which - 1];
return point(e);
"#;

const POINT: &str = r#"
function point(e) {
    e.scrollIntoView({block: 'nearest', inline: 'nearest'});
    const r = e.getBoundingClientRect();
    const x = Math.round(r.left + r.width / 2), y = Math.round(r.top + r.height / 2);
    const top = document.elementFromPoint(x, y);
    if (!top || !(e.contains(top) || top.contains(e))) {
        const cover = top ? (top.getAttribute('data-dnacalc') ?? top.className ?? top.tagName) : 'the edge of the window';
        return {problem: `it is covered by ${cover}`};
    }
    const control = e.closest('button,input,select,textarea,[aria-disabled]');
    if (control?.disabled || control?.getAttribute('aria-disabled') === 'true') return {problem: 'it is drawn disabled'};
    return {x, y};
}
"#;

const STATE: &str = r#"
const f = document.activeElement, page = window.__dnaProbe?.() ?? {};
const label = f && (f.getAttribute('aria-label') ?? f.labels?.[0]?.innerText ?? (f === document.body ? 'nothing' : f.innerText?.trim().replace(/\s+/g, ' ').slice(0, 40)));
return {focus: label ?? 'nothing', view: page.view, notice: page.notice ?? null, busy: page.seam !== undefined && page.seam !== 'idle' ? page.seam : null,
    text: document.body.innerText + '\n' + [...document.querySelectorAll('input,textarea')].filter(e => e.getClientRects().length).map(e => e.value).join('\n')};
"#;

pub(super) fn point(session: &Session, how: &Press, at: &Place) -> Result<(), String> {
    let script = match at {
        Place::Text(text, which) => FIND.replace("WANT", &json!(text).to_string()).replace("WHICH", &which.to_string()),
        Place::Css(css) => format!("const e = document.querySelector({}); return e ? point(e) : {{problem: 'it is not on the page'}};", json!(css)),
    };
    let started = Instant::now();
    let found = loop {
        let found = session.script(&format!("{POINT}{script}"))?;
        // A reply from the worker may still have to draw it.
        if found["problem"].is_null() || started.elapsed() > Duration::from_secs(3) {
            break found;
        }
        thread::sleep(Duration::from_millis(100));
    };
    if let Some(error) = found["problem"].as_str() {
        return Err(error.into());
    }
    let button = if *how == Press::Right { 2 } else { 0 };
    let mut actions = vec![json!({"type":"pointerMove","duration":0,"x":found["x"],"y":found["y"]})];
    for _ in 0..if *how == Press::Double { 2 } else { 1 } {
        actions.push(json!({"type":"pointerDown","button":button}));
        actions.push(json!({"type":"pointerUp","button":button}));
    }
    session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":actions}]}))?;
    Ok(())
}

pub(super) fn keys(session: &Session, modifiers: &str, keys: impl Iterator<Item = String>) -> Result<(), String> {
    let down = |key: String| json!({"type":"keyDown","value":key});
    let up = |key: String| json!({"type":"keyUp","value":key});
    let actions: Vec<_> = modifiers.chars().map(|key| down(key.to_string()))
        .chain(keys.flat_map(|key| [down(key.clone()), up(key)]))
        .chain(modifiers.chars().rev().map(|key| up(key.to_string())))
        .collect();
    session.post("/actions", json!({"actions":[{"type":"key","id":"keyboard","actions":actions}]}))?;
    Ok(())
}

fn visible(session: &Session) -> Result<String, String> {
    let state = session.script(STATE)?;
    Ok(state["text"].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Tries until it holds, or says what was seen instead.
fn until(mut holds: impl FnMut() -> Result<Result<(), String>, String>) -> Result<(), String> {
    let started = Instant::now();
    loop {
        match holds()? {
            Ok(()) => return Ok(()),
            Err(seen) if started.elapsed() > settle() => return Err(seen),
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Opens a workbook of the cast through the page's file input.
pub(super) fn open(session: &Session, name: &str) -> Result<(), String> {
    let path = session.downloads.join(format!("{name}.xlsx"));
    fs::write(&path, super::cast::fixture(name)?).map_err(|e| e.to_string())?;
    session.keys("[data-dnacalc=open-file]", &super::uploadable(&path)?)?;
    until(|| {
        let title = session.script("return document.querySelector('.dna-book-title')?.textContent;")?;
        Ok(if title.as_str() == Some(&format!("{name}.xlsx")) { Ok(()) } else { Err(format!("the title is {title}")) })
    })
}

fn take(session: &Session, step: &Step) -> Result<(), String> {
    match step {
        Step::Open(name) => open(session, name),
        Step::View(name) => {
            point(session, &Press::Click, &Place::Css("[data-dnacalc=view-menu] [data-node='views']".into()))?;
            thread::sleep(Duration::from_millis(150));
            // The menu's rows say the name and its keys.
            let row = session.script(&format!(
                "{POINT}const e=[...document.querySelectorAll('[role^=menuitem]')].find(e=>e.getClientRects().length&&(e.innerText.trim().split('\\n')[0]||'').startsWith({}));return e?point(e):null;",
                json!(name)
            ))?;
            if row.is_null() {
                return Err(format!("the view menu has no {name}"));
            }
            if let Some(problem) = row["problem"].as_str() {
                return Err(problem.into());
            }
            session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                {"type":"pointerMove","duration":0,"x":row["x"],"y":row["y"]},{"type":"pointerDown","button":0},{"type":"pointerUp","button":0}]}]}))?;
            until(|| {
                let shown = session.script("return document.querySelector('[data-dnacalc=view-menu]')?.innerText ?? '';")?;
                let shown = shown.as_str().unwrap_or_default().trim().to_owned();
                Ok(if shown.starts_with(name.as_str()) { Ok(()) } else { Err(format!("the window shows {shown:?}")) })
            })
        }
        Step::Point(how, at) => point(session, how, at),
        Step::Type(text) => keys(session, "", text.chars().map(|key| if key == '\n' { "\u{E007}".into() } else { key.to_string() })),
        Step::Press(modifiers, key) => keys(session, modifiers, std::iter::once(key.clone())),
        Step::Expect(text) => {
            let want = text.split_whitespace().collect::<Vec<_>>().join(" ");
            until(|| Ok(if visible(session)?.contains(&want) { Ok(()) } else { Err(format!("{want:?} is not on the screen")) }))
        }
        Step::ExpectNo(text) => {
            let want = text.split_whitespace().collect::<Vec<_>>().join(" ");
            until(|| Ok(if visible(session)?.contains(&want) { Err(format!("{want:?} is on the screen")) } else { Ok(()) }))
        }
        Step::ExpectFocus(label) => until(|| {
            let state = session.script(STATE)?;
            let focus = state["focus"].as_str().unwrap_or_default().to_owned();
            Ok(if focus.trim() == label { Ok(()) } else { Err(format!("the keyboard is in {focus:?}")) })
        }),
        Step::Say(_) => Ok(()),
    }
}

/// Waits until the page has drawn nothing for a moment. A page with a running clock never stops, so not for long.
pub(super) fn rest(session: &Session) -> Result<(), String> {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(4) {
        let quiet = session.script(
            "if(!window.__playDrawn){window.__playDrawn=performance.now();new MutationObserver(()=>{window.__playDrawn=performance.now();}).observe(document.body,{subtree:true,childList:true,attributes:true,characterData:true});}return performance.now()-window.__playDrawn;",
        )?;
        if quiet.as_f64().is_some_and(|quiet| quiet > 250.0) {
            break;
        }
        thread::sleep(Duration::from_millis(60));
    }
    Ok(())
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn play(app: &App, session: &Session, page: &str, scenario: &Scenario, out: &Path) -> Result<(usize, String), String> {
    start_group(app, session, page)?;
    // The window is up before its empty workbook is.
    until(|| Ok(if session.script("return !!window.__dnaProbe?.()?.stamp;")? == json!(true) { Ok(()) } else { Err("no workbook opened".into()) }))?;
    let folder = out.join(&scenario.name);
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    println!("SCENARIO {} · {}", scenario.name, scenario.title);
    let mut failed = 0;
    let mut story = format!("<h2 id=\"{0}\">{1}</h2>\n", html(&scenario.name), html(&scenario.title));
    let mut known = Vec::new();
    for (number, (line, step)) in scenario.steps.iter().enumerate() {
        if let Step::Say(text) = step {
            println!("       {text}");
            story.push_str(&format!("<p>{}</p>\n", html(text)));
            continue;
        }
        let mut problem = take(session, step).err();
        rest(session)?;
        let new: Vec<_> = faults(app, session)?.into_iter().filter(|fault| !known.contains(fault)).collect();
        if !new.is_empty() {
            problem = Some(format!("{} The page failed: {}", problem.unwrap_or_default(), new.join("; ")).trim().into());
            known.extend(new);
        }
        let state = session.script(STATE)?;
        let picture = format!("{:02}.png", number + 1);
        let shot = webdriver(session.port, "GET", &format!("/session/{}/screenshot", session.id), None)?;
        let bytes = decoded(shot.as_str().ok_or("WebDriver returned no picture")?)?;
        fs::write(folder.join(&picture), bytes).map_err(|e| e.to_string())?;
        let mut about = format!("keyboard in {}", state["focus"]);
        for (name, value) in [("notice", &state["notice"]), ("busy", &state["busy"])] {
            if !value.is_null() && value.as_str() != Some("") {
                about.push_str(&format!(" · {name} {value}"));
            }
        }
        let mark = if problem.is_some() { "FAIL" } else { "ok" };
        println!("  {:02} {mark:4} {line}   [{about}]{}", number + 1, problem.as_ref().map(|p| format!("\n          {p}")).unwrap_or_default());
        failed += usize::from(problem.is_some());
        story.push_str(&format!(
            "<figure{}><figcaption><b>{}</b> <code>{}</code>{}<small>{}</small></figcaption><img loading=\"lazy\" src=\"{}/{picture}\" alt=\"\"></figure>\n",
            if problem.is_some() { " class=\"failed\"" } else { "" },
            number + 1, html(line),
            problem.map(|p| format!("<em>{}</em>", html(&p))).unwrap_or_default(),
            html(&about), html(&scenario.name),
        ));
    }
    println!("SCENARIO {}: {} of {} steps failed", scenario.name, failed, scenario.steps.iter().filter(|(_, step)| !matches!(step, Step::Say(_))).count());
    Ok((failed, story))
}

/// The bytes of a WebDriver picture, which comes in base64.
pub(super) fn decoded(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for letter in text.bytes().filter(|letter| *letter != b'=') {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("WebDriver's picture is not base64".into()),
        };
        held = (held << 6 | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    Ok(bytes)
}

pub(super) fn run(ws: &Workspace, app: &App, raw: &[String]) -> ExitCode {
    let mut out = ws.root.join("target/scenarios");
    let mut bundle_dir = None;
    let mut files = Vec::new();
    let mut options = raw.iter();
    while let Some(option) = options.next() {
        match option.as_str() {
            "--out" | "--bundle" => match options.next() {
                Some(value) if option == "--out" => out = PathBuf::from(value),
                Some(value) => bundle_dir = Some(PathBuf::from(value)),
                None => return usage(raw),
            },
            flag if flag.starts_with("--") => return usage(raw),
            file => files.push(PathBuf::from(file)),
        }
    }
    if files.is_empty() {
        return usage(raw);
    }
    match play_all(ws, app, bundle_dir, &files, &out) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            println!("SCENARIO RESULT failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn play_all(ws: &Workspace, app: &App, bundle_dir: Option<PathBuf>, files: &[PathBuf], out: &Path) -> Result<usize, String> {
    let scenarios = files.iter().map(|file| read(file)).collect::<Result<Vec<_>, _>>()?;
    let dir = match bundle_dir {
        Some(dir) => dir,
        None => {
            let dir = ws.root.join(app.default_out);
            bundle(ws, app, &dir)?;
            dir
        }
    };
    let port = serve(dir, Some(Arc::new(SiteHeaders::load(ws)?)))?;
    let page = format!("http://127.0.0.1:{port}/index.html");
    let downloads = out.join("downloads");
    fs::create_dir_all(&downloads).map_err(|e| e.to_string())?;
    let (_driver, session) = open_attached(&BROWSERS[0], &downloads, None, None, None)?;
    let mut failed = 0;
    let mut stories = String::new();
    let played = scenarios.iter().try_for_each(|scenario| {
        let (missed, story) = play(app, &session, &page, scenario, out)?;
        failed += missed;
        stories.push_str(&story);
        Ok(())
    });
    session.end();
    let index = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>DNA Calc scenarios</title><style>body{{font:15px/1.5 system-ui;max-width:1100px;margin:2rem auto;padding:0 1rem}}figure{{margin:0 0 2rem}}figcaption{{margin-bottom:.4rem}}figcaption small{{display:block;color:#667}}figcaption em{{display:block;color:#a21;font-style:normal}}img{{width:100%;border:1px solid #ccd}}.failed img{{border-color:#a21}}</style>\n{stories}</html>\n"
    );
    fs::write(out.join("index.html"), index).map_err(|e| e.to_string())?;
    println!("Pictures: {}", out.join("index.html").display());
    played.map(|()| failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the harness runs only natively.
    #[test]
    fn a_step_reads_as_it_is_written() {
        assert_eq!(step(r#"click "New formula""#), Ok(Step::Point(Press::Click, Place::Text("New formula".into(), 1))));
        assert_eq!(step(r#"right "Rent" 2"#), Ok(Step::Point(Press::Right, Place::Text("Rent".into(), 2))));
        assert_eq!(step("click [data-cell=B3]"), Ok(Step::Point(Press::Click, Place::Css("[data-cell=B3]".into()))));
        assert_eq!(step(r#"type "=IF(A1="""",1,2)\n""#), Ok(Step::Type("=IF(A1=\"\",1,2)\n".into())));
        assert_eq!(step("press Ctrl+Shift+Enter"), Ok(Step::Press("\u{E009}\u{E008}".into(), "\u{E007}".into())));
        assert_eq!(step(r#"expect no "Error""#), Ok(Step::ExpectNo("Error".into())));
        assert_eq!(step(r#"expect focus "Markdown""#), Ok(Step::ExpectFocus("Markdown".into())));
        assert_eq!(step("press B"), Ok(Step::Press(String::new(), "b".into())));
        assert!(step("hover here").is_err());
        assert!(step("press Hyper+K").is_err());
        assert!(step("click New formula").is_err());
    }

    /// Native-only: the harness runs only natively.
    #[test]
    fn a_picture_is_decoded() {
        assert_eq!(decoded("iVBORw0KGgo=").unwrap(), b"\x89PNG\r\n\x1a\n");
        assert_eq!(decoded("/+8="), Ok(vec![0xff, 0xef]));
        assert!(decoded("no picture").is_err());
    }

    /// Native-only: it reads the repository's scenario files.
    #[test]
    fn every_scenario_can_be_read() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/dna-calc-preview/tests/scenarios");
        let mut count = 0;
        for entry in fs::read_dir(folder).unwrap() {
            let scenario = read(&entry.unwrap().path()).unwrap();
            assert!(!scenario.title.is_empty(), "{} has no title", scenario.name);
            count += 1;
        }
        assert!(count > 0);
    }
}
