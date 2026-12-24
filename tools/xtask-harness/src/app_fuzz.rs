//! `cargo xtask app fuzz classic-preview [--bundle <dir>] [--seconds <s>] [--seed <n>] [--out <dir>]
//! [--replay <case.json>]`: random things a person does with the mouse and the keyboard in the real page, and the
//! rules of docs/design/front-end/UI_RULES.md that need a page checked after each.
//!
//! What is checked are places and pictures, not how the grid draws: a click selects the cell under it, the selection
//! box fits its cells, the cell editor stands on its cell, and what must change nothing leaves the same picture. A
//! grid that offers `dnacalcGrid.redraw()` is also compared with its own fresh drawing, and one that offers
//! `dnacalcGrid.report()` has to draw every cell where the page's elements have it.
//!
//! One case in five is keys alone: they are pressed as fast as they go in one page and with a rest after each in a
//! second one, and both pages must end alike.
//!
//! `tools/ui-fuzz` checks the rules beneath the page, a thousand times faster.

use super::play::{Place, Press, decoded, keys, open, point, rest};
use super::{App, Session, bundle, faults, open_attached, serve, start_group, usage, webdriver};
use crate::accept::BROWSERS;
use crate::cargo::Workspace;
use crate::site::SiteHeaders;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use smart_fuzz::choices::Choices;
use smart_fuzz::rng::Rng;
use smart_fuzz::shrink::runs;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const LONGEST: usize = 12;
/// How many things a hurried person does in a case.
const HURRIED: usize = 7;
/// How long a case may be made smaller.
const SMALLER: Duration = Duration::from_secs(60);
/// How far apart two edges may be and still be one, in page pixels.
const NEAR: f64 = 2.0;
const CTRL: char = '\u{E009}';
const SHIFT: char = '\u{E008}';
const ENTER: &str = "\u{E007}";
const ESCAPE: &str = "\u{E00C}";
const F2: &str = "\u{E032}";

/// Something a person does. Places are thousandths of the visible cells, so a step means something at any scroll
/// position and zoom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Step {
    /// Click, with Shift held or not.
    Click { across: u64, down: u64, extend: bool },
    /// Keys pressed one after another with the modifiers held.
    Press { with: String, key: String, times: u64 },
    /// Typed over the active cell and entered.
    Enter(String),
    Wheel { across: i64, down: i64 },
    /// Turns of the wheel with Control held: closer when positive.
    Zoom(i64),
    /// Select a cell and freeze the panes there, or unfreeze.
    Freeze,
    /// Clicks on the ribbon's places, one after another: a button, or a menu and what is in it.
    Ribbon(Vec<String>),
    /// One of the cast's workbooks, which bring merged cells, tables, charts and notes. Only as the first step.
    Open(String),
    /// F2 and Escape.
    EditAndLeave,
    ScrollAndReturn(i64),
    ZoomAndReturn(i64),
    /// Enter a slow formula and scroll while it is calculated.
    ScrollWhileCalculating,
    /// Types a number, ends it with this key, and turns the wheel at once.
    WheelAfterEntry(String),
    /// Opens a dialog, with Control and a key or by the ribbon's places, uses what `turns` picks in it, and leaves
    /// it with Escape. A turn of 0 is the Tab key.
    Dialog { open: String, turns: Vec<u64> },
    /// Only as the first step: all others are `Keys`, pressed fast in one page and slowly in another.
    Hurry,
    /// Keys one after another with the modifiers held.
    Keys { with: String, keys: String },
}

const TEXTS: &[&str] = &[
    "1", "2.5", "text", "a text that is much longer than its column is wide", "=A1", "=SUM(A1:B9)", "=SEQUENCE(6,3)",
    "=1/0", "10%", "=REPT(\"wide \",12)", "=A1&\" and more\"",
];

/// A key for Control, or places on the ribbon.
const DIALOGS: &[&str] = &["1", "h", "g", "f", "h-f-n", "h-f-a", "h-f-m"];

/// The cast's workbooks that a case may start with.
const BOOKS: &[&str] = &["Budget", "ClassicTable", "ClassicNotes", "ClassicCharts", "Sales", "Stock", "StockTicked", "Inherited"];

fn step(choices: &mut Choices) -> Step {
    let press = |with: &str, key: &str, times: u64| Step::Press { with: with.to_owned(), key: key.to_owned(), times };
    match choices.below(28) {
        0..=4 => Step::Click { across: choices.below(1000), down: choices.below(1000), extend: choices.below(4) == 0 },
        5..=7 => Step::Enter((*choices.pick(TEXTS)).to_owned()),
        8 | 9 => {
            let key = *choices.pick(&["\u{E015}", "\u{E014}", "\u{E013}", "\u{E012}", "\u{E00F}", "\u{E00E}"]);
            let with = *choices.pick(&["", "", "\u{E008}", "\u{E009}"]);
            press(with, key, choices.below(12) + 1)
        }
        10 | 11 => Step::Wheel {
            across: *choices.pick(&[0, 0, 0, 170, -170]),
            down: *choices.pick(&[37, 120, 613, 5000, -120, -613]),
        },
        12 | 13 => Step::Zoom(*choices.pick(&[1, 2, 5, 9, -1, -3, -5])),
        14 => Step::Freeze,
        // Merge and centre, wrap, fill, data bars, colour scales and icons.
        15 => Step::Ribbon(
            choices.pick(&["h-m", "h-m", "h-w", "h-1", "h-l h-l-d h-l-d-green-solid", "h-l h-l-d h-l-d-blue-gradient",
                "h-l h-l-s h-l-s-green-yellow-red", "h-l h-l-i h-l-i-3arrows"]).split(' ').map(str::to_owned).collect(),
        ),
        // Hide the rows or columns, show them again, filter, undo, redo, delete.
        16 => press("\u{E009}", "0", 1),
        17 => press("\u{E009}\u{E008}", *choices.pick(&["(", "l"]), 1),
        18 => press("\u{E009}", *choices.pick(&["z", "y"]), 1),
        19 => Step::EditAndLeave,
        20 => Step::ScrollAndReturn(*choices.pick(&[120, 613, 5000, 90_000])),
        21 => Step::ZoomAndReturn(*choices.pick(&[1, 4, -3])),
        22 => Step::ScrollWhileCalculating,
        25 | 26 => Step::WheelAfterEntry((*choices.pick(&[ENTER, "\u{E004}"])).to_owned()),
        23 | 24 => Step::Dialog {
            open: (*choices.pick(DIALOGS)).to_owned(),
            turns: (0..choices.below(8)).map(|_| if choices.below(4) == 0 { 0 } else { choices.below(1000) + 1 }).collect(),
        },
        _ => press("\u{E009}", "9", 1),
    }
}

/// What a hurried person presses without looking: entries, moves, formats, Undo, copies, the ribbon and Go To.
fn hurried(choices: &mut Choices) -> Vec<Step> {
    let keys = |with: &str, keys: &str| Step::Keys { with: with.to_owned(), keys: keys.to_owned() };
    let number = choices.below(90) + 10;
    // What opens an editor, a dialog, a list or a menu, or asks the workbook first, and what may follow at once.
    const MORE: &[&[(&str, &str)]] = &[
        &[("\u{E009}", " "), ("\u{E009}\u{E008}", "+")], &[("\u{E008}", " "), ("\u{E009}", "-")],
        &[("\u{E008}", "\u{E015}\u{E014}"), ("", "7"), ("\u{E009}", ENTER)], &[("\u{E008}", "\u{E015}"), ("\u{E009}", "d")],
        &[("\u{E008}", "\u{E014}"), ("\u{E009}", "r")], &[("\u{E009}", "f"), ("", "1\u{E007}\u{E00C}")],
        &[("", "\u{E032}\u{E012}\u{E014}8\u{E004}")], &[("", "=\u{E013}+1\u{E007}")],
        &[("", "=SUM("), ("\u{E008}", "\u{E013}"), ("", ")\u{E007}")], &[("", "\u{E00A}hmc")], &[("", "\u{E00A}hoi")],
        &[("", "\u{E00A}hus\u{E007}")], &[("", "\u{E00A}hdr")], &[("", "\u{E00A}hir")], &[("\u{E009}", "1"), ("", ENTER)],
        &[("\u{E008}", "\u{E040}"), ("", ESCAPE)], &[("\u{E00A}", "\u{E015}"), ("", ESCAPE)],
        &[("\u{E00A}", "\u{E015}"), ("", "\u{E015}\u{E007}")], &[("\u{E009}", ";"), ("", ENTER)], &[("\u{E009}", "'"), ("", ENTER)],
        &[("\u{E008}", "\u{E03B}")], &[("\u{E009}", "\u{E00E}")], &[("\u{E009}", "\u{E00F}")], &[("\u{E009}", "a")],
        &[("\u{E009}", "x"), ("", "\u{E015}"), ("\u{E009}", "v")], &[("", "3\u{E00C}")], &[("", "4\u{E015}")], &[("", "\u{E032}\u{E00C}")],
        &[("", "\u{E003}2\u{E007}")], &[("", "\u{E011}")], &[("\u{E009}", "\u{E011}")], &[("", "\u{E00F}")], &[("\u{E008}", ENTER)],
        &[("\u{E009}", "9")], &[("", "\u{E034}")],
    ];
    if choices.below(2) == 0 {
        return choices.pick(MORE).iter().map(|(with, all)| keys(with, all)).collect();
    }
    match choices.below(24) {
        0..=6 => vec![keys("", &format!("{number}{ENTER}"))],
        7 | 8 => vec![keys("", &format!("{number}\u{E004}"))],
        9 => vec![keys("", &format!("=1+{number}{ENTER}"))],
        10..=12 => vec![keys("", *choices.pick(&["\u{E013}", "\u{E015}", "\u{E012}", "\u{E014}"]))],
        13 | 14 => vec![keys("\u{E008}", *choices.pick(&["\u{E015}", "\u{E014}", "\u{E013}"]))],
        15 => vec![keys("\u{E009}", *choices.pick(&["b", "i", "5"]))],
        16 => vec![keys("", "\u{E017}")],
        17 | 18 => vec![keys("\u{E009}", "z")],
        19 => vec![keys("\u{E009}", "y")],
        20 => vec![keys("\u{E009}", "c"), keys("", "\u{E015}"), keys("\u{E009}", "v"), keys("", ESCAPE)],
        21 => vec![keys("", &format!("{F2}{}{ENTER}", number % 10))],
        22 => vec![keys("", *choices.pick(&["\u{E00A}h1", "\u{E00A}hac"]))],
        _ => vec![keys("", &format!("\u{E035}{}{ENTER}", *choices.pick(&["B3", "D6", "C2"])))],
    }
}

/// What the page shows, in page pixels. Only cells that can be pointed at are listed: not those under frozen panes
/// or outside the grid's window.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Seen {
    cells: Vec<Cell>,
    active: Option<(u32, u32)>,
    /// First and last cell of the selected range, as far as the page holds it.
    range: Option<(u32, u32, u32, u32)>,
    boxes: Vec<[f64; 4]>,
    editor: Option<[f64; 4]>,
    scroll: (f64, f64),
    revision: Value,
    dialog: bool,
    focus: String,
    in_grid: bool,
    /// Whether something is being typed.
    entering: bool,
    can_redraw: bool,
    /// Where the grid's picture and the page's cells differ.
    misdrawn: Option<String>,
    painted: bool,
}

/// The active cell, the selection, an open entry or dialog, and each filled cell with its bold, italic and centring.
const OUTCOME: &str = r"
const probe = window.__dnaProbe(), all = {};
for (const cell of document.querySelectorAll('[data-dnacalc=grid] td[data-cell]')) {
  const look = getComputedStyle(cell), text = cell.textContent.trim();
  const format = `${+look.fontWeight > 500 ? ' bold' : ''}${look.fontStyle === 'italic' ? ' italic' : ''}${look.textAlign === 'center' ? ' centred' : ''}`;
  if (text || format) all[cell.dataset.cell] = text + format;
}
return {...all, changes: probe.seam, active: probe.active, mode: probe.mode, draft: probe.draft ?? null, dialog: !!probe.dialog,
  selected: [...document.querySelectorAll('[data-dnacalc=grid] td[aria-selected=true]')].map(cell => cell.dataset.cell).join(' ')};
";

/// A cell's row and column, and its left, top, right and bottom edges.
#[derive(Clone, Debug, Deserialize)]
struct Cell {
    row: u32,
    column: u32,
    edges: [f64; 4],
}

const LOOK: &str = r#"
const probe = window.__dnaProbe?.() ?? {}, own = window.dnacalcGrid?.report?.();
const grid = document.querySelector('[data-dnacalc=grid]');
if (!grid) return null;
const edges = r => [r.left, r.top, r.right, r.bottom];
const number = letters => [...letters].reduce((n, c) => 26 * n + c.charCodeAt(0) - 64, 0);
const area = grid.getBoundingClientRect();
let cells = [];
for (const e of grid.querySelectorAll('td[data-cell]')) {
    const r = e.getBoundingClientRect(), name = /^([A-Z]+)(\d+)$/.exec(e.dataset.cell);
    if (!name || r.width < 4 || r.height < 4 || r.left < area.left || r.top < area.top || r.right > area.left + grid.clientWidth || r.bottom > area.top + grid.clientHeight) continue;
    cells.push({row: Number(name[2]), column: number(name[1]), edges: edges(r), e});
}
// Frozen panes lie over the cells scrolled under them, but never at the right and lower ends. One cell of each row
// and one of each column there tells whether the row or column can be pointed at.
const free = ({e, edges: [left, top, right, bottom]}) => [[left + 2, top + 2], [right - 2, bottom - 2], [(left + right) / 2, (top + bottom) / 2]]
    .every(([x, y]) => { const hit = document.elementFromPoint(x, y); return hit && (e.contains(hit) || hit.closest('.dna-overflow-text')); });
const last = (key, along) => {
    const ends = new Map();
    for (const cell of cells) if (!(ends.get(cell[key])?.edges[along] > cell.edges[along])) ends.set(cell[key], cell);
    return new Set([...ends].filter(([, cell]) => free(cell)).map(([at]) => at));
};
const rows = last('row', 0), columns = last('column', 1);
cells = cells.filter(cell => rows.has(cell.row) && columns.has(cell.column)).map(({row, column, edges, e}) => ({row, column, edges, merged: e.colSpan > 1 || e.rowSpan > 1}));
// The picture of the new grid stands over the page's cells: both have to agree where a cell is.
let misdrawn = null;
if (own?.painted) for (const {row, column, merged, edges: [left, top, right, bottom]} of cells) {
    const block = own.blocks.find(b => b.rows.some(r => r[0] === row) && b.columns.some(c => c[0] === column));
    if (!block) continue;
    const [, y, height] = block.rows.find(r => r[0] === row), [, x, width] = block.columns.find(c => c[0] === column);
    const drawn = [x, y, x + width, y + height];
    if ([left, top, right, bottom].some((edge, i) => (i < 2 || !merged) && Math.abs(edge - drawn[i]) > 2)) {
        misdrawn = `row ${row}, column ${column} is drawn at ${drawn.map(v => v.toFixed(1))} and stands in the page at ${[left, top, right, bottom].map(v => v.toFixed(1))}`;
        break;
    }
}
const chosen = [...grid.querySelectorAll('td[data-cell][aria-selected=true]')].map(e => /^([A-Z]+)(\d+)$/.exec(e.dataset.cell)).filter(Boolean)
    .map(name => [Number(name[2]), number(name[1])]);
const ends = (pick, axis) => pick(...chosen.map(at => at[axis]));
// A window of very many cells is shown by the picture alone: which of its cells are selected can't be read here.
const range = (chosen.length && !grid.querySelector('td.dna-waiting') ? [ends(Math.min, 0), ends(Math.min, 1), ends(Math.max, 0), ends(Math.max, 1)] : null);
const shown = r => r.width > 0 && r.height > 0;
const editor = [...grid.querySelectorAll('.dna-inline-editor')].map(e => e.getBoundingClientRect()).find(shown);
const bar = a => document.querySelector(`[data-sheet-scroll=${a}]`);
const focus = document.activeElement;
return {
    cells, range, misdrawn, painted: !!own?.painted,
    active: probe.active ? [probe.active[2], probe.active[3]] : null,
    boxes: [...grid.querySelectorAll('[data-dnacalc=selection-box]')].map(e => e.getBoundingClientRect()).filter(shown).map(edges),
    editor: probe.draft != null && editor ? edges(editor) : null,
    scroll: [bar('column') ? Number(bar('column').value) : grid.scrollLeft, bar('row') ? Number(bar('row').value) : grid.scrollTop],
    revision: probe.stamp?.model ?? null,
    dialog: !!probe.dialog,
    focus: focus ? `${focus.tagName} ${focus.getAttribute('data-dnacalc') ?? focus.className ?? ''}`.trim() : 'nothing',
    in_grid: !!focus && (grid.contains(focus) || focus.contains(grid) && focus !== document.body),
    entering: probe.draft != null,
    can_redraw: !!window.dnacalcGrid?.redraw,
};
"#;

/// One control of a form that CalcForms draws: the unseen page element over it.
#[derive(Clone, Debug, Deserialize)]
struct Control {
    name: String,
    /// The element's type, role or tag.
    kind: String,
    at: [f64; 2],
    /// The other control that takes a click in the middle of this one.
    covered: Option<String>,
    value: Value,
}

#[derive(Clone, Debug, Deserialize)]
struct Form {
    controls: Vec<Control>,
    fault: Option<String>,
    /// Whether the keyboard is in the dialog, on the form or on a page element that stands in it.
    focused: bool,
}

/// `PLACE` is what the form stands in.
const FORM: &str = r#"
const form = [...document.querySelectorAll(PLACE + ' .dna-form')].filter(e => e.getClientRects().length).pop();
if (!form) return null;
const canvas = form.querySelector('canvas'), layer = form.querySelector('.dna-form-controls');
let fault = form.querySelector('.dna-form-failure')?.textContent ?? null;
const [c, l] = [canvas, layer].map(e => e.getBoundingClientRect());
if (['left', 'top', 'width', 'height'].some(side => Math.abs(c[side] - l[side]) > 1)) fault ??= 'the picture and the controls are not in the same place';
if (canvas.width && canvas.height) {
    const points = new Uint32Array(canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data.buffer);
    if (points.every(point => point === points[0])) fault ??= 'the form is empty';
} else fault ??= 'the form has no size';
const controls = [];
for (const e of layer.querySelectorAll('button, input, select, textarea')) {
    const r = e.getBoundingClientRect(), [x, y] = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
    if (e.disabled || getComputedStyle(e).visibility === 'hidden' || r.width < 1 || r.height < 1) continue;
    const hit = document.elementFromPoint(x, y), name = one => one.closest('[data-control]')?.dataset.control ?? one.className;
    controls.push({
        name: e.getAttribute('role') === 'tab' ? `${name(e)} ${e.textContent}` : name(e),
        kind: e.getAttribute('role') ?? (e.tagName === 'INPUT' ? e.type : e.tagName === 'SELECT' && e.size > 1 ? 'list' : e.tagName.toLowerCase()),
        at: [x, y],
        covered: hit && e.contains(hit) ? null : hit ? name(hit) || hit.tagName : 'nothing: it is outside the window',
        value: e.type === 'checkbox' || e.type === 'radio' ? e.checked : e.getAttribute('role') === 'tab' ? e.getAttribute('aria-selected') === 'true' : e.value,
    });
}
return {controls, fault, focused: !!form.closest(PLACE).contains(document.activeElement)};
"#;

#[derive(Clone, Debug)]
struct Broken {
    rule: &'static str,
    detail: String,
    /// Two pictures that should be the same.
    pictures: Vec<Vec<u8>>,
}

impl Broken {
    /// Its pictures: what is expected and what was seen, or the window alone.
    fn save(&self, folder: &Path) -> Result<(), String> {
        fs::create_dir_all(folder).map_err(|why| why.to_string())?;
        for (picture, name) in self.pictures.iter().rev().zip(["seen.png", "expected.png"]) {
            fs::write(folder.join(name), picture).map_err(|why| why.to_string())?;
        }
        Ok(())
    }
}

/// Why a step ended: a broken rule, or the browser failed.
enum Stop {
    Broken(Broken),
    Browser(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Stop::Browser(why)
    }
}

fn broken(rule: &'static str, detail: String) -> Stop {
    Stop::Broken(Broken { rule, detail, pictures: Vec::new() })
}

struct Page<'a> {
    app: &'a App,
    session: &'a Session,
    /// A picture that is a pixel or two off breaks a rule in a replay. A search only counts it, as it comes after many
    /// scrolls and would hide the rest.
    strict: bool,
    pixel_off: std::cell::Cell<u64>,
}

impl Page<'_> {
    fn look(&self) -> Result<Seen, Stop> {
        let seen = self.session.script(LOOK)?;
        serde_json::from_value(seen.clone()).map_err(|why| Stop::Browser(format!("{why}: {seen}")))
    }

    /// Waits until the workbook has taken the last edit and the page has drawn it.
    fn settle(&self) -> Result<(), Stop> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(20) {
            rest(self.session)?;
            if self.session.script("return window.__dnaProbe?.()?.seam === 'idle' && window.dnacalcGrid?.report?.()?.settled !== false && document.querySelector('[data-dnacalc=calculation]')?.dataset.running !== 'true';")? == json!(true) {
                return Ok(());
            }
        }
        let state = self.session.script("const now = window.dnacalcGrid?.report?.(), row = document.querySelector('[data-dnacalc=grid] tbody tr'); return {page: `${row?.querySelectorAll('td[data-cell]').length} columns, ${Math.round(row?.getBoundingClientRect().width)} wide`, edit: window.__dnaProbe?.()?.seam, grid_settled: now?.settled, painted: now?.painted, zoom: now?.zoom, blocks: now?.blocks.map(b => `${b.rows.length} rows, ${b.columns.length} columns, ${Math.round(b.columns.reduce((n, c) => n + c[2], 0))} x ${Math.round(b.rows.reduce((n, r) => n + r[2], 0))}`)};")?;
        Err(broken("the page settles", format!("after 20 seconds it still says {state}")))
    }

    fn pointer(&self, x: f64, y: f64, press: bool) -> Result<(), Stop> {
        let mut actions = vec![json!({"type":"pointerMove","duration":0,"x":x.round() as i64,"y":y.round() as i64})];
        if press {
            actions.extend([json!({"type":"pointerDown","button":0}), json!({"type":"pointerUp","button":0})]);
        }
        let mouse = json!({"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":actions});
        self.session.post("/actions", json!({ "actions": [mouse] }))?;
        Ok(())
    }

    fn wheel(&self, across: i64, down: i64, control: bool) -> Result<(), Stop> {
        let at = self.session.script("const r = document.querySelector('[data-dnacalc=grid]').getBoundingClientRect(); return [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)];")?;
        let mut actions = vec![json!({"type":"wheel","id":"wheel","actions":[{"type":"pause"},
            {"type":"scroll","x":at[0],"y":at[1],"deltaX":across,"deltaY":down}]})];
        if control {
            let key = |kind: &str| json!({"type":kind,"value":CTRL.to_string()});
            actions.push(json!({"type":"key","id":"modifiers","actions":[key("keyDown"),{"type":"pause"},key("keyUp")]}));
        }
        self.session.post("/actions", json!({ "actions": actions }))?;
        Ok(())
    }

    fn zoom(&self, turns: i64) -> Result<(), Stop> {
        for _ in 0..turns.abs() {
            self.wheel(0, if turns > 0 { -100 } else { 100 }, true)?;
        }
        self.settle()
    }

    fn press(&self, with: &str, key: &str, times: u64) -> Result<(), Stop> {
        keys(self.session, with, (0..times).map(|_| key.to_owned()))?;
        self.settle()
    }

    fn type_in(&self, text: &str) -> Result<(), Stop> {
        keys(self.session, "", text.chars().map(String::from).chain([ENTER.to_owned()]))?;
        Ok(())
    }

    /// The grid as it looks with the mouse out of the way.
    fn picture(&self) -> Result<Vec<u8>, Stop> {
        self.pointer(1.0, 1.0, false)?;
        self.settle()?;
        let grid = self.session.element("[data-dnacalc=grid]")?;
        let path = format!("/session/{}/element/{grid}/screenshot", self.session.id);
        let shot = webdriver(self.session.port, "GET", &path, None)?;
        Ok(decoded(shot.as_str().ok_or_else(|| "WebDriver returned no picture".to_owned())?)?)
    }

    fn same_picture(&self, rule: &'static str, before: Vec<u8>) -> Result<(), Stop> {
        let mut after = self.picture()?;
        // A late picture is not a wrong one.
        for _ in 0..3 {
            if after == before {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(300));
            after = self.picture()?;
        }
        match difference(&before, &after)? {
            Some((_, false)) if !self.strict => {
                self.pixel_off.set(self.pixel_off.get() + 1);
                Ok(())
            }
            Some((detail, _)) => Err(Stop::Broken(Broken { rule, detail, pictures: vec![before, after] })),
            None => Ok(()),
        }
    }

    /// What keys can change, after nothing has moved for a second.
    fn outcome(&self) -> Result<BTreeMap<String, Value>, Stop> {
        let (started, mut last, mut since) = (Instant::now(), BTreeMap::new(), Instant::now());
        while since.elapsed() < Duration::from_secs(1) || last["changes"] != json!("idle") {
            let now = self.session.script(OUTCOME)?;
            let now: BTreeMap<String, Value> = serde_json::from_value(now.clone()).map_err(|why| Stop::Browser(format!("{why}: {now}")))?;
            if now != last {
                (last, since) = (now, Instant::now());
            }
            if started.elapsed() > Duration::from_secs(20) {
                return Err(broken("the page settles", format!("after 20 seconds it still says {last:?}")));
            }
            thread::sleep(Duration::from_millis(100));
        }
        Ok(last)
    }

    /// Clicks on the ribbon's places. A button is off while something is typed, and not there in a narrow window.
    fn ribbon<'p>(&self, mut places: impl Iterator<Item = &'p str>) -> Result<bool, Stop> {
        if places.all(|place| point(self.session, &Press::Click, &Place::Css(format!("[data-node='{place}']"))).is_ok()) {
            return Ok(true);
        }
        self.press("", ESCAPE, 2)?;
        Ok(false)
    }

    /// The form in a place of the page, when CalcForms draws one there, after the rules that hold for it at rest.
    fn form_in(&self, place: &str, rules: [&'static str; 2], focused: bool) -> Result<Option<Form>, Stop> {
        let script = FORM.replace("PLACE", &json!(place).to_string());
        let wrong = |form: &Form| {
            let covered = form.controls.iter().find_map(|one| Some((&one.name, one.covered.as_ref()?)));
            form.fault.as_ref().map(|fault| (rules[0], fault.clone()))
                .or_else(|| covered.map(|(name, over)| (rules[1], format!("a click on {name} meets {over}"))))
                .or_else(|| (focused && !form.focused).then(|| ("the keyboard is in the open dialog", "it is elsewhere".to_owned())))
        };
        let started = Instant::now();
        loop {
            let form = self.session.script(&script)?;
            let form: Option<Form> = serde_json::from_value(form.clone()).map_err(|why| Stop::Browser(format!("{why}: {form}")))?;
            let Some(form) = form else { return Ok(None) };
            match wrong(&form) {
                None => return Ok(Some(form)),
                Some((rule, detail)) if started.elapsed() > Duration::from_secs(2) => return Err(broken(rule, detail)),
                Some(_) => thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    fn form(&self) -> Result<Option<Form>, Stop> {
        self.form_in(".dna-dialog", ["a dialog is drawn", "a dialog's controls can be clicked"], true)
    }

    /// Uses one control of the open dialog, or presses Tab, and checks that it took it.
    fn turn(&self, turn: u64) -> Result<(), Stop> {
        let Some(form) = self.form()? else { return Ok(()) };
        // Buttons may finish the dialog, so they are left alone.
        let useful: Vec<_> = form.controls.iter().filter(|one| one.kind != "button").collect();
        if turn == 0 || useful.is_empty() {
            self.press("", "\u{E004}", 1)?;
            return self.form().map(drop);
        }
        let control = useful[turn as usize % useful.len()];
        let now = || -> Result<Option<Control>, Stop> {
            Ok(self.form()?.and_then(|form| form.controls.into_iter().find(|one| one.name == control.name)))
        };
        self.pointer(control.at[0], control.at[1], true)?;
        self.settle()?;
        let took = |rule: &'static str, right: &dyn Fn(&Control) -> bool| match now()? {
            Some(after) if right(&after) => Ok(()),
            after => Err(broken(rule, format!("{} {}: before {}, after {:?}", control.kind, control.name, control.value, after.map(|one| one.value)))),
        };
        match control.kind.as_str() {
            "checkbox" => took("a click changes a check box", &|after| after.value != control.value),
            "radio" | "tab" => took("a click chooses an option or a tab", &|after| after.value == json!(true)),
            "text" | "textarea" | "combobox" => {
                self.press("", "7", 1)?;
                took("a clicked field takes what is typed", &|after| after.value.as_str().is_some_and(|text| text.contains('7')))
            }
            "select" => {
                self.press("", ESCAPE, 1)?;
                if self.look()?.dialog {
                    Ok(())
                } else {
                    Err(broken("Escape closes an open list before its dialog", control.name.clone()))
                }
            }
            _ => self.form().map(drop),
        }
    }

    /// Does the step and checks the rules. Says whether it did anything, as most keys do not everywhere.
    fn take(&self, step: &Step) -> Result<bool, Stop> {
        let before = self.look()?;
        match step {
            Step::Click { across, down, extend } => {
                let Some(cell) = before.pointed(*across, *down) else { return Ok(false) };
                let [left, top, right, bottom] = cell.edges;
                // A chart or a shape over the cell takes the click.
                let over = format!("return !!document.elementFromPoint({}, {})?.closest('.dna-sheet-objects');", (left + right) / 2.0, (top + bottom) / 2.0);
                if self.session.script(&over)? == json!(true) {
                    return Ok(false);
                }
                let hold = |kind: &str| json!({"actions":[{"type":"key","id":"hold","actions":[{"type":kind,"value":SHIFT.to_string()}]}]});
                if *extend {
                    self.session.post("/actions", hold("keyDown"))?;
                }
                self.pointer((left + right) / 2.0, (top + bottom) / 2.0, true)?;
                if *extend {
                    self.session.post("/actions", hold("keyUp"))?;
                }
                self.settle()?;
                let after = self.look()?;
                let Some((row, column)) = after.active else { return Ok(false) };
                let hit = after.range.is_none_or(|(r1, c1, r2, c2)| {
                    (r1..=r2).contains(&cell.row) && (c1..=c2).contains(&cell.column)
                });
                // An entry that was refused, or a formula that takes the cell in, stays open.
                if after.entering {
                    return self.press("", ESCAPE, 1).map(|()| true);
                }
                // A merged cell is entered at its first cell, so only its row and column can be before the cell.
                if !hit || !extend && (row > cell.row || column > cell.column) {
                    let detail = format!(
                        "a click in the middle of {} selected {} (range {:?})",
                        name(cell.row, cell.column), name(row, column), after.range
                    );
                    return Err(broken("a click selects the cell under it", detail));
                }
            }
            Step::Press { with, key, times } => self.press(with, key, *times)?,
            Step::Enter(text) => self.type_in(text)?,
            Step::Wheel { across, down } => self.wheel(*across, *down, false)?,
            Step::Zoom(turns) => self.zoom(*turns)?,
            Step::Freeze => {
                // Alt, W, F, F as in Excel.
                keys(self.session, "", ["\u{E00A}", "w", "f", "f"].into_iter().map(str::to_owned))?;
            }
            Step::Ribbon(places) => {
                if !self.ribbon(places.iter().map(String::as_str))? {
                    return Ok(false);
                }
            }
            Step::Open(name) => open(self.session, name)?,
            Step::Hurry => return Ok(false),
            Step::Keys { with, keys: all } => keys(self.session, with, all.chars().map(String::from))?,
            Step::EditAndLeave => {
                // F2 in an entry that is still open only changes how its arrow keys work.
                if before.entering {
                    return Ok(false);
                }
                let Some(cell) = before.active.and_then(|at| before.cell(at)) else { return Ok(false) };
                let picture = self.picture()?;
                self.press("", F2, 1)?;
                let during = self.look()?;
                if let (Some(editor), Some(now)) = (during.editor, during.cell((cell.row, cell.column)).or(Some(cell))) {
                    if (editor[0] - now.edges[0]).abs() > 2.0 * NEAR || (editor[1] - now.edges[1]).abs() > 2.0 * NEAR {
                        let detail = format!("the editor of {} is at {editor:?}, its cell at {:?}", name(cell.row, cell.column), now.edges);
                        return Err(broken("the editor stands on its cell", detail));
                    }
                }
                self.press("", ESCAPE, 1)?;
                self.same_picture("leaving the editor leaves the picture", picture)?;
            }
            Step::ScrollAndReturn(down) => {
                let picture = self.picture()?;
                let from = self.look()?.scroll;
                self.wheel(0, *down, false)?;
                self.settle()?;
                let moved = self.look()?.scroll.1 - from.1;
                self.wheel(0, -*down, false)?;
                self.settle()?;
                // At the end of the sheet the way back is longer than the way there.
                if moved > 0.0 && self.look()?.scroll == from {
                    self.same_picture("scrolling away and back leaves the picture", picture)?;
                }
            }
            Step::ZoomAndReturn(turns) => {
                let picture = self.picture()?;
                let from = self.look()?;
                self.zoom(*turns)?;
                self.zoom(-turns)?;
                let back = self.look()?;
                if back.scroll == from.scroll && back.cells.len() == from.cells.len() {
                    self.same_picture("zooming away and back leaves the picture", picture)?;
                }
            }
            Step::ScrollWhileCalculating => {
                self.type_in("=SUM(MAP(SEQUENCE(20000),LAMBDA(x,SUM(SEQUENCE(100)+x))))")?;
                let from = self.look()?.scroll;
                let started = Instant::now();
                // Up where there is something above, as the sheet may be at its end.
                self.wheel(0, if from.1 > 0.0 { -613 } else { 613 }, false)?;
                while self.look()?.scroll == from {
                    if started.elapsed() > Duration::from_secs(2) {
                        let detail = format!("the sheet stood at {from:?} and had not moved two seconds after the wheel turned");
                        return Err(broken("scrolling goes on during a calculation", detail));
                    }
                    thread::sleep(Duration::from_millis(30));
                }
                // The entry shows its next cell before the wheel turns, not after it.
                self.settle()?;
                if self.look()?.scroll == from {
                    return Err(broken("scrolling goes on during a calculation", "the sheet went back to where it was".to_owned()));
                }
            }
            Step::WheelAfterEntry(key) => {
                // From elsewhere the entry first brings its own cell into view.
                if before.entering || before.active.is_none_or(|at| before.cell(at).is_none()) {
                    return Ok(false);
                }
                let up = before.scroll.1 > 0.0;
                keys(self.session, "", ["5", key].into_iter().map(str::to_owned))?;
                self.wheel(0, if up { -613 } else { 613 }, false)?;
                self.settle()?;
                let (from, to) = (before.scroll.1, self.look()?.scroll.1);
                if (to - from).abs() < if up { from.min(300.0) } else { 300.0 } {
                    return Err(broken("a turn of the wheel right after an entry arrives", format!("the sheet went from {from} to {to}")));
                }
            }
            Step::Dialog { open, turns } => {
                if open.len() == 1 {
                    self.press(&CTRL.to_string(), open, 1)?;
                } else if !self.ribbon(open.split(' '))? {
                    return Ok(false);
                }
                self.settle()?;
                if !self.look()?.dialog {
                    self.press("", ESCAPE, 1)?;
                    return Ok(false);
                }
                self.form()?;
                for turn in turns {
                    self.turn(*turn)?;
                }
                self.press("", ESCAPE, 1)?;
                // The first Escape may have closed an open list.
                if self.look()?.dialog {
                    self.press("", ESCAPE, 1)?;
                }
                let after = self.look()?;
                let opened = match open.as_str() {
                    "1" => "Format Cells",
                    "h" => "Replace",
                    "g" => "Go To",
                    "f" => "Find",
                    other => other,
                };
                if after.dialog {
                    return Err(broken("Escape leaves a dialog", format!("{opened} is still open after two Escapes")));
                }
                if after.revision != before.revision {
                    return Err(broken("a dialog left with Escape changes nothing", format!("{opened} changed the workbook")));
                }
                if before.in_grid && !after.in_grid {
                    return Err(broken("closing a dialog gives the keyboard back", format!("{opened} left it in {}", after.focus)));
                }
            }
        }
        self.settle()?;
        self.holds()?;
        let after = self.look()?;
        let there_and_back = matches!(step, Step::Dialog { .. } | Step::EditAndLeave | Step::ScrollAndReturn(_) | Step::ZoomAndReturn(_));
        Ok(there_and_back || format!("{before:?}") != format!("{after:?}"))
    }

    /// The rules that hold at any moment of rest.
    fn holds(&self) -> Result<(), Stop> {
        let wrong = faults(self.app, self.session)?;
        if !wrong.is_empty() {
            return Err(broken("the page does not fail", wrong.join("; ")));
        }
        let mut seen = self.look()?;
        // A selection box that comes late is not a wrong one.
        for _ in 0..5 {
            if seen.misplaced_box().is_none() && seen.misdrawn.is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(200));
            seen = self.look()?;
        }
        if !seen.dialog {
            self.form_in("[role=tabpanel]", ["the ribbon is drawn", "the ribbon's controls can be clicked"], false)?;
        }
        if let Some(detail) = seen.misplaced_box() {
            return Err(broken("the selection box fits its cells", detail));
        }
        if let Some(detail) = seen.misdrawn {
            return Err(broken("the picture and the pointer agree where a cell is", detail));
        }
        if seen.can_redraw && seen.editor.is_none() {
            let picture = self.picture()?;
            self.session.script("window.dnacalcGrid.redraw(); return true;")?;
            self.same_picture("the picture is the one a fresh drawing gives", picture)?;
        }
        Ok(())
    }
}

impl Seen {
    fn cell(&self, (row, column): (u32, u32)) -> Option<&Cell> {
        self.cells.iter().find(|cell| cell.row == row && cell.column == column)
    }

    fn pointed(&self, across: u64, down: u64) -> Option<&Cell> {
        let place = |mut all: Vec<u32>, part: u64| {
            all.sort_unstable();
            all.dedup();
            all.get(all.len() * part as usize / 1000).copied()
        };
        let row = place(self.cells.iter().map(|cell| cell.row).collect(), down)?;
        let column = place(self.cells.iter().map(|cell| cell.column).collect(), across)?;
        self.cell((row, column))
    }

    /// Where a corner of the selection that can be seen has no corner of a box.
    fn misplaced_box(&self) -> Option<String> {
        let (row, column) = self.active?;
        if self.editor.is_some() {
            return None;
        }
        let (r1, c1, r2, c2) = self.range.unwrap_or((row, column, row, column));
        let near = |a: f64, b: f64| (a - b).abs() <= NEAR;
        for (at, first) in [((r1, c1), true), ((r2, c2), false)] {
            let Some(cell) = self.cell(at) else { continue };
            let [left, top, right, bottom] = cell.edges;
            let fits = |edges: &[f64; 4]| if first {
                near(edges[0], left) && near(edges[1], top)
            } else {
                near(edges[2], right) && near(edges[3], bottom)
            };
            if !self.boxes.iter().any(fits) {
                let corner = if first { "first" } else { "last" };
                return Some(format!("{corner} cell {} is at {:?}, the boxes at {:?}", name(at.0, at.1), cell.edges, self.boxes));
            }
        }
        None
    }
}

/// Where two outcomes differ, the first of each pair from the fast keys.
fn unlike(fast: &BTreeMap<String, Value>, slow: &BTreeMap<String, Value>) -> Option<String> {
    let names: std::collections::BTreeSet<_> = fast.keys().chain(slow.keys()).collect();
    let say = |of: Option<&Value>| of.map_or("nothing".to_owned(), Value::to_string);
    let all: Vec<_> = names.into_iter().filter(|name| fast.get(*name) != slow.get(*name))
        .map(|name| format!("{name} is {}, slowly {}", say(fast.get(name)), say(slow.get(name)))).collect();
    (!all.is_empty()).then(|| all.join("; "))
}

fn name(row: u32, mut column: u32) -> String {
    let mut letters = String::new();
    while column > 0 {
        letters.insert(0, char::from(b'A' + ((column - 1) % 26) as u8));
        column = (column - 1) / 26;
    }
    format!("{letters}{row}")
}

/// Width, bytes a pixel, and the rows of a picture as browsers write them: 8 bits, not interlaced.
fn pixels(png: &[u8]) -> Result<(usize, usize, Vec<Vec<u8>>), String> {
    let mut packed = Vec::new();
    let (mut at, mut width, mut size) = (8, 0, 0);
    while let Some(head) = png.get(at..at + 8) {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let data = png.get(at + 8..at + 8 + length).ok_or("the picture is cut off")?;
        match &head[4..8] {
            b"IHDR" => {
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
                size = match (data[8], data[9], data[12]) {
                    (8, 2, 0) => 3,
                    (8, 6, 0) => 4,
                    other => return Err(format!("a picture of the kind {other:?}")),
                };
            }
            b"IDAT" => packed.extend_from_slice(data),
            _ => {}
        }
        at += 12 + length;
    }
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).map_err(|why| why.to_string())?;
    let mut rows: Vec<Vec<u8>> = Vec::new();
    for line in bytes.chunks_exact(width * size + 1) {
        let mut row = line[1..].to_vec();
        for i in 0..row.len() {
            let left = if i >= size { row[i - size] } else { 0 };
            let up = rows.last().map_or(0, |above| above[i]);
            let corner = if i >= size { rows.last().map_or(0, |above| above[i - size]) } else { 0 };
            let guess = match line[0] {
                0 => 0,
                1 => left,
                2 => up,
                3 => u8::midpoint(left, up),
                _ => {
                    let whole = i32::from(left) + i32::from(up) - i32::from(corner);
                    let far = |of: u8| (whole - i32::from(of)).abs();
                    if far(left) <= far(up) && far(left) <= far(corner) { left } else if far(up) <= far(corner) { up } else { corner }
                }
            };
            row[i] = row[i].wrapping_add(guess);
        }
        rows.push(row);
    }
    Ok((width, size, rows))
}

/// Where two pictures differ, when one can see it.
/// Whether they also differ when each point may stand two pixels away in the other picture, but for a few at the edges.
fn difference(a: &[u8], b: &[u8]) -> Result<Option<(String, bool)>, String> {
    let ((width, size, a), (other, size_b, b)) = (pixels(a)?, pixels(b)?);
    if (width, size, a.len()) != (other, size_b, b.len()) {
        return Ok(Some((format!("the pictures are {width} x {} and {other} x {}", a.len(), b.len()), true)));
    }
    let unlike = |a: &[u8], b: &[u8]| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24);
    let nowhere = |point: &[u8], other: &[Vec<u8>], x: usize, y: usize| !(y.saturating_sub(2)..=(y + 2).min(other.len() - 1))
        .any(|y| (x.saturating_sub(2)..=(x + 2).min(width - 1)).any(|x| !unlike(point, &other[y][x * size..(x + 1) * size])));
    let mut far = 0;
    let (mut count, mut left, mut top, mut right, mut bottom) = (0, usize::MAX, usize::MAX, 0, 0);
    for (y, (row_a, row_b)) in a.iter().zip(&b).enumerate() {
        for (x, (point_a, point_b)) in row_a.chunks(size).zip(row_b.chunks(size)).enumerate() {
            if unlike(point_a, point_b) {
                far += usize::from(nowhere(point_a, &b, x, y) || nowhere(point_b, &a, x, y));
                count += 1;
                (left, right) = (left.min(x), right.max(x));
                (top, bottom) = (top.min(y), bottom.max(y));
            }
        }
    }
    Ok((count > 3).then(|| (format!("{count} pixels differ, from ({left}, {top}) to ({right}, {bottom}) of the grid"), far * 20 > count)))
}

/// `Wheel`, `Zoom`, or for keys the keys.
fn kind(step: &Step) -> String {
    match step {
        Step::Press { with, key, .. } => format!("Press {}", with.chars().chain(key.chars()).map(|c| match c {
            CTRL => "Ctrl+".to_owned(),
            SHIFT => "Shift+".to_owned(),
            '\u{E000}'..='\u{F8FF}' => format!("{:X}", u32::from(c)),
            _ => c.to_string(),
        }).collect::<String>()),
        Step::Dialog { open, .. } => format!("Dialog {open}"),
        Step::Ribbon(places) => format!("Ribbon {}", places.last().map_or("", String::as_str)),
        _ => format!("{step:?}").split([' ', '(']).next().unwrap_or_default().to_owned(),
    }
}

struct Run<'a> {
    page: Page<'a>,
    address: String,
    /// How often each kind of step was done, and how often it did something.
    tally: RefCell<BTreeMap<String, (u64, u64)>>,
}

impl Run<'_> {
    fn start(&self) -> Result<(), String> {
        start_group(self.page.app, self.page.session, &self.address)?;
        // The new grid draws with the graphics chip, which a browser without a screen only imitates.
        self.page.session.script("localStorage.setItem('dnacalc.grid.painter', 'always'); return true;")?;
        self.page.session.post("/refresh", json!({}))?;
        let started = Instant::now();
        while self.page.session.script("return !!window.__dnaProbe?.()?.stamp && !!document.querySelector('td[data-cell=B2]');")? != json!(true) {
            if started.elapsed() > Duration::from_secs(30) {
                return Err("no workbook opened".to_owned());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// The keys in a fresh page, with a rest after each or without, and what they left. `None` when the workbook refused
    /// something during the rests: the keys that wait behind a refused entry are dropped, so the two may differ.
    fn pressed(&self, steps: &[Step], rests: bool) -> Result<Option<BTreeMap<String, Value>>, Stop> {
        self.start()?;
        for step in steps {
            let Step::Keys { with, keys: all } = step else { continue };
            if !rests {
                keys(self.page.session, with, all.chars().map(String::from))?;
                continue;
            }
            for key in all.chars() {
                keys(self.page.session, with, std::iter::once(key.to_string()))?;
                self.page.settle()?;
                if self.page.session.script(r"return /^(?!Undid|Redid)./.test(window.__dnaProbe().notice ?? '');")? == json!(true) {
                    return Ok(None);
                }
            }
        }
        self.page.outcome().map(Some)
    }

    /// Fast and slow keys do the same.
    fn both_speeds(&self, steps: &[Step]) -> Result<Option<Broken>, String> {
        let ended = |rests| match self.pressed(steps, rests) {
            Ok(outcome) => Ok(Ok(outcome)),
            Err(Stop::Broken(broken)) => Ok(Err(broken)),
            Err(Stop::Browser(why)) => Err(why),
        };
        let (fast, slow) = match (ended(false)?, ended(true)?) {
            (Ok(Some(fast)), Ok(Some(slow))) => (fast, slow),
            (Ok(_), Ok(_)) => return Ok(None),
            (Err(broken), _) | (_, Err(broken)) => return Ok(Some(broken)),
        };
        self.tally.borrow_mut().entry("Hurry".to_owned()).and_modify(|(times, _)| *times += 1).or_insert((1, 0));
        Ok(unlike(&fast, &slow).map(|detail| Broken { rule: "fast keys do what slow ones do", detail, pictures: Vec::new() }))
    }

    /// Runs steps in a fresh page until a rule breaks.
    fn steps(&self, mut next: impl Iterator<Item = Step>) -> Result<(Vec<Step>, Option<Broken>), String> {
        let first = next.next();
        if first == Some(Step::Hurry) {
            let steps: Vec<Step> = first.into_iter().chain(next).collect();
            let broken = self.both_speeds(&steps)?;
            return Ok((steps, broken));
        }
        let next = first.into_iter().chain(next);
        self.start()?;
        let mut done = Vec::new();
        for step in next {
            done.push(step.clone());
            match self.page.take(&step) {
                Ok(did) => {
                    let mut tally = self.tally.borrow_mut();
                    let (times, effects) = tally.entry(kind(&step)).or_default();
                    *times += 1;
                    *effects += u64::from(did);
                }
                Err(Stop::Broken(mut broken)) => {
                    // One picture is the window as it stands.
                    if broken.pictures.is_empty() {
                        let path = format!("/session/{}/screenshot", self.page.session.id);
                        let shot = webdriver(self.page.session.port, "GET", &path, None)?;
                        broken.pictures.extend(shot.as_str().map(decoded).transpose()?);
                    }
                    return Ok((done, Some(broken)));
                }
                Err(Stop::Browser(why)) => return Err(format!("{why} (at {step:?})")),
            }
        }
        Ok((done, None))
    }

    /// Leaves out what the broken rule does not need. A trial takes seconds, so not for long.
    fn smaller(&self, mut steps: Vec<Step>, mut broken: Broken) -> Result<(Vec<Step>, Broken), String> {
        let began = Instant::now();
        loop {
            let mut cut = false;
            for (first, count) in runs(steps.len()).skip(1).collect::<Vec<_>>() {
                if began.elapsed() > SMALLER || first + count > steps.len() || count == steps.len() {
                    continue;
                }
                let mut fewer = steps.clone();
                fewer.drain(first..first + count);
                if let (done, Some(now)) = self.steps(fewer.into_iter())? && now.rule == broken.rule {
                    (steps, broken, cut) = (done, now, true);
                }
            }
            if !cut || began.elapsed() > SMALLER {
                return Ok((steps, broken));
            }
        }
    }

    fn fuzz(&self, seconds: u64, seed: u64, out: &Path) -> Result<bool, String> {
        let (began, mut rng) = (Instant::now(), Rng::tagged(seed, "page"));
        let (mut cases, mut count) = (0, 0);
        let mut seen: BTreeMap<String, u64> = BTreeMap::new();
        while began.elapsed() < Duration::from_secs(seconds) {
            let mut choices = Choices::random(Rng::from_seed(rng.next_u64()));
            let mut length = 0;
            let mut hurry = Vec::new();
            if choices.below(5) == 0 {
                hurry.push(Step::Hurry);
                hurry.extend((0..HURRIED).flat_map(|_| hurried(&mut choices)));
            }
            let alone = !hurry.is_empty();
            let next = hurry.into_iter().chain(std::iter::from_fn(|| {
                if alone {
                    return None;
                }
                length += 1;
                if length == 1 && choices.below(3) == 0 {
                    return Some(Step::Open((*choices.pick(BOOKS)).to_owned()));
                }
                (length <= LONGEST).then(|| step(&mut choices))
            }));
            let (steps, broken) = self.steps(next)?;
            cases += 1;
            count += steps.len();
            let Some(broken) = broken else { continue };
            // One rule is one fault here until it is repaired: more of them only repeat the same story.
            let times = seen.entry(broken.rule.to_owned()).or_default();
            *times += 1;
            if *times > 1 {
                continue;
            }
            println!("Broken after {} s: {}", began.elapsed().as_secs(), broken.rule);
            let (steps, broken) = self.smaller(steps, broken)?;
            let folder = out.join(broken.rule.replace(' ', "-"));
            broken.save(&folder)?;
            let case = json!({"rule": broken.rule, "detail": broken.detail, "seed": seed, "steps": steps});
            let text = serde_json::to_string_pretty(&case).map_err(|why| why.to_string())?;
            fs::write(folder.join("case.json"), text + "\n").map_err(|why| why.to_string())?;
            println!("BROKEN {}\n  {}\n  {steps:?}\n  {}", broken.rule, broken.detail, folder.display());
        }
        println!("Steps, and how many did something: {:?}", self.tally.borrow());
        let painted = self.page.look().is_ok_and(|seen| seen.painted);
        println!("The grid is drawn by {}", if painted { "the new painter" } else { "the page's table" });
        let pixel_off = self.page.pixel_off.get();
        println!("FUZZ {cases} cases, {count} steps, broken: {seen:?}, pictures a pixel or two off: {pixel_off}");
        Ok(seen.is_empty() && pixel_off == 0)
    }

    fn replay(&self, file: &Path, out: &Path) -> Result<bool, String> {
        let text = fs::read_to_string(file).map_err(|why| format!("{}: {why}", file.display()))?;
        let case: Value = serde_json::from_str(&text).map_err(|why| why.to_string())?;
        let steps: Vec<Step> = serde_json::from_value(case["steps"].clone()).map_err(|why| why.to_string())?;
        let (done, broken) = self.steps(steps.into_iter())?;
        match &broken {
            Some(broken) => {
                println!("BROKEN {} at step {}: {}", broken.rule, done.len(), broken.detail);
                broken.save(&out.join(broken.rule.replace(' ', "-")))?;
            }
            None => println!("holds: {}", file.display()),
        }
        Ok(broken.is_none())
    }
}

pub(super) fn run(ws: &Workspace, app: &App, raw: &[String]) -> ExitCode {
    let mut out = ws.root.join("target/page-fuzz");
    let (mut bundle_dir, mut replay, mut seconds, mut seed) = (None, None, 120, 1);
    for pair in raw.chunks(2) {
        let [option, value] = pair else { return usage(raw) };
        match (option.as_str(), value.parse()) {
            ("--out", _) => out = PathBuf::from(value),
            ("--bundle", _) => bundle_dir = Some(PathBuf::from(value)),
            ("--replay", _) => replay = Some(PathBuf::from(value)),
            ("--seconds", Ok(number)) => seconds = number,
            ("--seed", Ok(number)) => seed = number,
            _ => return usage(raw),
        }
    }
    let fuzzed = || {
        let dir = match bundle_dir {
            Some(dir) => dir,
            None => {
                let dir = ws.root.join(app.default_out);
                bundle(ws, app, &dir)?;
                dir
            }
        };
        let port = serve(dir, Some(Arc::new(SiteHeaders::load(ws)?)))?;
        let downloads = out.join("downloads");
        fs::create_dir_all(&downloads).map_err(|why| why.to_string())?;
        let (_driver, session) = open_attached(&BROWSERS[0], &downloads, None, None, None)?;
        let run = Run { page: Page { app, session: &session, strict: replay.is_some(), pixel_off: std::cell::Cell::default() }, address: format!("http://127.0.0.1:{port}/index.html"), tally: RefCell::default() };
        let done = replay.map_or_else(|| run.fuzz(seconds, seed, &out), |file| run.replay(&file, &out));
        session.end();
        done
    };
    match fuzzed() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            println!("FUZZ RESULT failed: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(boxes: Vec<[f64; 4]>) -> Seen {
        let cell = |row, column| {
            let (x, y) = (f64::from(column) * 60.0, f64::from(row) * 20.0);
            Cell { row, column, edges: [x, y, x + 60.0, y + 20.0] }
        };
        let cells = (1..=3).flat_map(|row| (1..=3).map(move |column| cell(row, column))).collect();
        Seen { cells, active: Some((2, 2)), range: Some((2, 2, 3, 3)), boxes, ..Seen::default() }
    }

    /// Native-only: the harness runs only natively.
    #[test]
    fn a_box_beside_its_cells_is_noticed() {
        assert_eq!(seen(vec![[119.0, 39.0, 241.0, 81.0]]).misplaced_box(), None);
        // One box in each of two panes.
        assert_eq!(seen(vec![[120.0, 40.0, 240.0, 60.0], [120.0, 60.0, 240.0, 80.0]]).misplaced_box(), None);
        let shifted = seen(vec![[120.0, 46.0, 240.0, 86.0]]).misplaced_box().expect("it is shifted");
        assert!(shifted.starts_with("first cell B2"), "{shifted}");
    }

    /// Native-only: the harness runs only natively.
    #[test]
    fn a_lost_key_is_noticed() {
        let end = |cells: &[(&str, &str)]| cells.iter().map(|(name, text)| ((*name).to_owned(), json!(text))).collect();
        assert_eq!(unlike(&end(&[("B2", "5")]), &end(&[("B2", "5")])), None);
        let lost = unlike(&end(&[("B2", "5")]), &end(&[("B2", "57"), ("B3", "1")]));
        assert_eq!(lost.as_deref(), Some("B2 is \"5\", slowly \"57\"; B3 is nothing, slowly \"1\""));
    }

    /// Native-only: the harness runs only natively.
    #[test]
    fn a_place_is_a_part_of_what_can_be_seen() {
        let seen = seen(Vec::new());
        let at = |across, down| seen.pointed(across, down).map(|cell| name(cell.row, cell.column));
        assert_eq!((at(0, 0), at(999, 500)), (Some("A1".to_owned()), Some("C2".to_owned())));
        assert_eq!(name(7, 703), "AAA7");
    }
}
