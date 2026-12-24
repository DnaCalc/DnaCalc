//! An experiment: several people in one workbook, `dnacalc serve --together`.
//!
//! The workbook has one owner, the thread that runs every page's requests, so all edits already stand in one line.
//! Each person gets a window of the workbook, as Excel's New Window gives one, with a selection and a scroll place of
//! its own. This module adds what a crowd needs on top: who is where and typing what, an Undo that takes back a
//! person's own last edit, and edits that go in although somebody else's came first. The engine knows nothing of it.
use super::{Conn, Entry, Out, Owner, Packets};
use calc_host::automation::{Actor, HostRuntime, ViewCommand};
use calc_host::portability::{HostKind, HostProfile};
use calc_host::value::{CellKey, Selection};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Batch, Budget, CellWindow, Change, Envelope, Interest, Message, ModelChange, ModelPropertyDiff, Operation, Origin,
    PreviewDepth, Refusal, Revision, Stamp, ViewId, WorkbookPort, WorkbookQuery, WorkbookReply, WorkbookRequest,
    WritePolicy, address, decode,
};
use calc_skin_host::{Connection, SkinHost, WindowAttachment, WireSession};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

mod game;

/// The mark of a message about the people, both ways, apart from every workbook channel (as `@form` is).
pub(super) const MARK: &str = "@room\u{2}";
pub(super) const SCRIPT: &str = include_str!("together/together.js");
pub(super) const STYLE: &str = include_str!("together/together.css");
/// The most cells an own Undo puts back.
const OWN_UNDO_CELLS: usize = 5_000;
const COLOURS: [&str; 8] = ["#d6336c", "#1c7ed6", "#e8590c", "#7048e8", "#0c8599", "#c2a000", "#ae3ec9", "#5c940d"];
const NEWS_EVERY: Duration = Duration::from_millis(33);
const BUDGET: Budget = Budget { cells: 8_192, nodes: 8_192, edges: 8_192, bytes: 4 * 1024 * 1024, millis: 1_000 };

/// What `--together`, `--open`, `--game` and `--robot` asked for.
#[derive(Clone, Default)]
pub(super) struct Invitation {
    pub file: Option<(String, Vec<u8>)>,
    pub game: bool,
    pub robot: bool,
    /// Open a browser window for each of these names.
    pub show: Vec<String>,
}

/// Open the shared workbook in a window for each name: side by side in Edge on Windows, else in the usual browser.
pub(super) fn show(url: &str, names: &[String]) {
    for (at, name) in names.iter().enumerate() {
        let url = format!("{url}?name={}", percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC));
        let opened = if cfg!(windows) {
            std::process::Command::new("cmd")
                .args(["/C", "start", "", "msedge", &format!("--app={url}"), "--window-size=960,1000"])
                .arg(format!("--window-position={},0", at * 960)).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(&url).spawn()
        };
        if let Err(reason) = opened {
            eprintln!("no browser started for {name} ({reason}); open the address yourself");
        }
    }
}

pub(super) type Seat = (u64, u32);

struct Person {
    number: u32,
    window: u32,
    name: String,
    /// What is being typed now, and the pointer's place on the sheet, as the page tells them. Shown, never read.
    typing: Option<String>,
    pointer: Value,
    said: Option<(String, Instant)>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// What to tell this person alone: what their Undo did, since the page names the workbook's last step instead.
    whisper: Option<String>,
}

/// One change a person made.
#[derive(Clone)]
struct Step {
    id: u64,
    /// The cells written: what they held and what they got. Empty when the change was no plain entry.
    writes: Vec<(Key, String, String)>,
    /// How many steps the workbook's own Undo held before it.
    depth: u64,
}

pub(super) struct Room {
    runtime: Rc<HostRuntime>,
    book: u64,
    /// The program's own window (1) and connection: it reads, takes back single edits and runs the game.
    house: SkinHost,
    desk: Connection,
    batches: u64,
    people: BTreeMap<Seat, Person>,
    numbers: u32,
    /// Windows whose person left, for the next one to come.
    free: Vec<u32>,
    /// The steps the workbook's own Undo would take back, newest last. `None` is a step of the program.
    trail: Vec<(Option<u32>, u64, u64)>,
    steps: u64,
    /// The last revision that moved cells or changed sheets: an edit made on an older picture is refused as ever.
    layout: Revision,
    /// What was edited since the last news.
    edits: Vec<Value>,
    told: String,
    told_at: Instant,
    game: Option<game::Game>,
}

fn invalid(reason: impl Into<String>) -> Refusal {
    Refusal::Excel { reason: reason.into() }
}

fn a1(at: Key) -> String {
    format!("{}{}", address::column_letters(at.3), at.2)
}

/// Whether a change stays right when others have written cells since the page last looked.
fn stays_in_place(change: &Change) -> bool {
    matches!(change, Change::Model(
        ModelChange::Enter { .. } | ModelChange::PasteText { .. } | ModelChange::EnterStyled { .. }
        | ModelChange::EnterSelection { .. } | ModelChange::EnterLiteral { .. } | ModelChange::ClearContents { .. }
        | ModelChange::Clear { .. } | ModelChange::FormatCells { .. } | ModelChange::StepIndent { .. }
        | ModelChange::ApplyCellStyle { .. } | ModelChange::Checkboxes { .. } | ModelChange::FillRange { .. }
        | ModelChange::PasteCopied { .. } | ModelChange::SetAllBorders { .. } | ModelChange::SetOutlineBorder { .. }
        | ModelChange::ClearBorders { .. } | ModelChange::SetSideBorder { .. } | ModelChange::SetAxisSize { .. }
        | ModelChange::ReviewCell { .. }
    ))
}

impl Room {
    fn new(runtime: Rc<HostRuntime>, book: u64, house: SkinHost, invitation: &Invitation) -> Self {
        let desk = house.connect(Origin::User { view: ViewId("together".into()) }, WritePolicy::Commit);
        let mut room = Self {
            runtime,
            book,
            house,
            desk,
            batches: 0,
            people: BTreeMap::new(),
            numbers: 0,
            free: Vec::new(),
            trail: Vec::new(),
            steps: 0,
            layout: Revision(0),
            edits: Vec::new(),
            told: String::new(),
            told_at: Instant::now(),
            game: None,
        };
        room.layout = room.stamp().model;
        if invitation.game {
            room.game = game::Game::sit_down(&room, invitation.robot);
        }
        room
    }

    fn stamp(&self) -> Stamp {
        self.house.with_session(calc_skin::SelectionCause::Open, |session| session.host().skin_stamp())
    }

    fn sheets(&self) -> Vec<(Sheet, String)> {
        self.house.with_session(calc_skin::SelectionCause::Open, |session| {
            session.host().sheets().iter().map(|sheet| (Sheet::of(sheet.id()), sheet.name().text().to_string_lossy())).collect()
        })
    }

    fn depth(&self) -> u64 {
        self.desk.ask(WorkbookQuery::History, BUDGET).ok().and_then(|answer| answer.body["undo_depth"].as_u64()).unwrap_or(0)
    }

    fn cells(&self, area: Area) -> Vec<calc_skin::WorkbookCell> {
        let asked = self.desk.ask(WorkbookQuery::Cells { interest: Interest::Area(area) }, BUDGET);
        asked.ok().and_then(|answer| serde_json::from_value::<CellWindow>(answer.body).ok()).map_or_else(Vec::new, |window| window.cells)
    }

    fn input(&self, at: Key) -> String {
        self.desk.ask(WorkbookQuery::Formula { at }, BUDGET).ok()
            .and_then(|answer| answer.body["input"].as_str().map(str::to_owned)).unwrap_or_default()
    }

    /// Enter cells for the program itself.
    fn enter(&mut self, label: &str, cells: impl IntoIterator<Item = (Key, String)>) -> Result<Stamp, Refusal> {
        self.batches += 1;
        let changes = cells.into_iter()
            .map(|(at, text)| Change::Model(ModelChange::Enter { at, text, over: false }))
            .collect::<Vec<_>>();
        let entered = self.desk.commit(Batch {
            id: self.batches.to_string(),
            workbook: None,
            base: None,
            expects: Vec::new(),
            selection_seq: None,
            label: Some(label.into()),
            changes,
        });
        if let Err(reason) = &entered {
            eprintln!("the shared workbook refused \"{label}\": {reason:?}");
        } else {
            self.trail.push((None, 0, 0));
        }
        entered
    }

    fn select(&self, window: u32, at: Key) {
        if let Ok(at) = CellKey::new(at_sheet(at), at.2, at.3) {
            let _ = self.runtime.execute_view(Actor::Face, ViewCommand::Select {
                workbook: self.book, window, selection: Selection::cell(at),
            });
        }
    }

    fn note(&mut self, number: u32, cells: &[Key], how: &str) {
        if how != "changed"
            && let Some(person) = self.people.values_mut().find(|person| person.number == number)
        {
            let done = if how == "undid" { "Took back" } else { "Made again:" };
            person.whisper = Some(match cells {
                [] => format!("{done} your last change."),
                [at] => format!("{done} your {}.", a1(*at)),
                [at, rest @ ..] => format!("{done} your {} and {} more.", a1(*at), rest.len()),
            });
        }
        let sheets = self.sheets();
        let sheet = cells.first().and_then(|at| sheets.iter().find(|(sheet, _)| *sheet == Sheet(at.0, at.1)));
        self.edits.push(json!({
            "by": number, "how": how, "sheet": sheet.map(|(_, name)| name),
            "count": cells.len(), "cells": cells.iter().take(400).map(|at| a1(*at)).collect::<Vec<_>>(),
        }));
    }

    /// Take back `number`'s last change, or make it again.
    fn step(&mut self, seat: Seat, back: bool, skin: &WireSession, control: &str) -> Result<Option<Packets>, Refusal> {
        let person = self.people.get_mut(&seat).ok_or(Refusal::StaleSelection)?;
        let (number, window) = (person.number, person.window);
        let step = if back { person.undo.last() } else { person.redo.last() }.cloned();
        let Some(step) = step else {
            return Err(invalid(if back { "You have nothing to undo here." } else { "You have nothing to redo here." }));
        };
        // The workbook's own Undo when nobody did anything since: it restores formats and layout too.
        if back && self.trail.last().is_some_and(|(by, id, _)| *by == Some(number) && *id == step.id) {
            let before = self.stamp();
            let posts = skin.handle_text(control, None);
            let after = self.stamp();
            if after.model != before.model {
                if step.writes.is_empty() {
                    self.layout = after.model;
                }
                if self.depth() <= step.depth {
                    self.trail.pop();
                    let person = self.people.get_mut(&seat).expect("found above");
                    person.undo.pop();
                    person.redo.push(step.clone());
                }
                self.note(number, &step.writes.iter().map(|write| write.0).collect::<Vec<_>>(), "undid");
            }
            return Ok(Some(posts));
        }
        if step.writes.is_empty() {
            return Err(invalid("Others have worked on since. Only what you typed can be taken back now, and your last change was something else."));
        }
        // Cells that still hold what this step left there go back; the others are somebody else's now.
        let mine: Vec<_> = step.writes.iter()
            .map(|(at, old, new)| if back { (*at, new, old) } else { (*at, old, new) })
            .filter(|(at, held, _)| self.input(*at) == **held)
            .map(|(at, _, to)| (at, to.clone()))
            .collect();
        let person = self.people.get_mut(&seat).expect("found above");
        if back { person.undo.pop(); } else { person.redo.pop(); }
        if mine.is_empty() {
            return Err(invalid("Somebody has changed those cells since, so they stay as they are."));
        }
        let cells: Vec<_> = mine.iter().map(|(at, _)| *at).collect();
        self.enter(if back { "Undo" } else { "Redo" }, mine)?;
        let person = self.people.get_mut(&seat).expect("found above");
        if back { person.redo.push(step); } else { person.undo.push(step); }
        self.select(window, cells[0]);
        self.note(number, &cells, if back { "undid" } else { "redid" });
        Ok(None)
    }

    /// The last one to press Enter wins. What others wrote meanwhile is no reason to refuse, unless cells moved.
    fn last_wins(&self, batch: &mut Batch) {
        if batch.base.is_some_and(|base| base >= self.layout) && batch.changes.iter().all(stays_in_place) {
            batch.base = None;
        }
    }

    /// One request of a person's page. `None` when it is an ordinary one.
    fn request(&mut self, seat: Seat, skin: &WireSession, control: &str, bytes: Option<Vec<u8>>) -> Packets {
        let Ok(mut packet) = decode(control.as_bytes(), bytes.clone()) else {
            return skin.handle_text(control, bytes);
        };
        let request = packet.envelope.request;
        let answer = |message| {
            let mut posts = vec![(serde_json::to_string(&Envelope::new(request, message)).expect("a reply is plain data"), None)];
            posts.extend(skin.drain_packets());
            posts
        };
        let mut writes = Vec::new();
        match &mut packet.envelope.message {
            Message::WorkbookRequest(WorkbookRequest::Open { .. }) => {
                return answer(Message::Failure(invalid(
                    "Everybody here works in this one workbook. Start dnacalc serve --together --open FILE for another.",
                )));
            }
            Message::WorkbookRequest(WorkbookRequest::Run(operation @ (Operation::Undo | Operation::Redo))) => {
                let back = matches!(operation, Operation::Undo);
                let done = self.step(seat, back, skin, control);
                if let (Err(Refusal::Excel { reason }), Some(person)) = (&done, self.people.get_mut(&seat)) {
                    person.whisper = Some(reason.clone());
                }
                return match done {
                    Ok(Some(posts)) => posts,
                    Ok(None) => answer(Message::WorkbookReply(WorkbookReply::Stamp(self.stamp()))),
                    Err(reason) => answer(Message::Failure(reason)),
                };
            }
            Message::WorkbookRequest(WorkbookRequest::Commit(batch)) => {
                self.last_wins(batch);
                // Read on the program's own window, which has another selection.
                let read = Batch { selection_seq: None, ..batch.clone() };
                if let Ok(preview) = self.desk.preview(&read, PreviewDepth::WritesOnly)
                    && preview.properties.iter().all(|property| matches!(property, ModelPropertyDiff::CellFormat { .. }))
                    && preview.presentation.is_empty()
                    && preview.writes.len() <= OWN_UNDO_CELLS
                {
                    writes = preview.writes.into_iter()
                        .map(|write| (write.at, write.before.unwrap_or_default(), write.after.unwrap_or_default()))
                        .collect();
                }
            }
            Message::WorkbookRequest(WorkbookRequest::Preview { batch, .. }) => {
                self.last_wins(batch);
                let control = serde_json::to_string(&packet.envelope).expect("a request that was read can be written");
                return skin.handle_text(&control, bytes);
            }
            Message::WorkbookRequest(WorkbookRequest::Run(_)) => {}
            _ => return skin.handle_text(control, bytes),
        }
        let still = matches!(&packet.envelope.message, Message::WorkbookRequest(WorkbookRequest::Commit(batch))
            if batch.changes.iter().all(stays_in_place));
        let control = serde_json::to_string(&packet.envelope).expect("a request that was read can be written");
        let (before, depth) = (self.stamp(), self.depth());
        let posts = skin.handle_text(&control, bytes);
        let after = self.stamp();
        if after.model != before.model {
            if !still {
                self.layout = after.model;
            }
            self.steps += 1;
            let step = Step { id: self.steps, writes, depth };
            let cells: Vec<_> = step.writes.iter().map(|write| write.0).collect();
            if let Some(person) = self.people.get_mut(&seat) {
                let number = person.number;
                person.redo.clear();
                person.undo.push(step);
                self.trail.push((Some(number), self.steps, depth));
                self.note(number, &cells, "changed");
                if let Some(mut game) = self.game.take() {
                    game.edited(self, &cells);
                    self.game = Some(game);
                }
            }
        }
        posts
    }

    /// What a page says about its person.
    fn hear(&mut self, seat: Seat, text: &str) -> Result<(), String> {
        let said: Value = serde_json::from_str(text).map_err(|_| "invalid message about a person")?;
        let short = |value: &Value, most: usize| value.as_str().map(|text| text.chars().filter(|c| !c.is_control()).take(most).collect::<String>());
        let target = said["go_to"].as_u64()
            .and_then(|number| self.people.values().find(|person| u64::from(person.number) == number))
            .and_then(|person| self.runtime.window_selection(self.book, person.window).active);
        let Some(person) = self.people.get_mut(&seat) else { return Ok(()) };
        if let Some(name) = short(&said["name"], 24).filter(|name| !name.trim().is_empty()) {
            person.name = name.trim().into();
        }
        if said.get("typing").is_some() {
            person.typing = short(&said["typing"], 200);
        }
        if let Some(pointer) = said.get("pointer") {
            person.pointer = match (short(&pointer["cell"], 12), pointer["x"].as_f64(), pointer["y"].as_f64()) {
                (Some(cell), Some(x), Some(y)) => json!({"cell": cell, "x": x, "y": y}),
                _ => Value::Null,
            };
        }
        if let Some(text) = short(&said["say"], 160).filter(|text| !text.is_empty()) {
            person.said = Some((text, Instant::now()));
        }
        if let Some(cell) = target {
            let window = person.window;
            self.select(window, Key::of(cell));
        }
        Ok(())
    }

    fn people_now(&self) -> Vec<Value> {
        let sheets = self.sheets();
        let place = |window: u32| {
            let selection = self.runtime.window_selection(self.book, window);
            let active = selection.active.map(Key::of);
            let name = active.and_then(|at| sheets.iter().find(|(sheet, _)| *sheet == Sheet(at.0, at.1))).map(|(_, name)| name.clone());
            let areas: Vec<_> = selection.areas.iter().take(8).map(|area| {
                let area = Area::of(*area);
                json!([area.0.2, area.0.3, area.1.2, area.1.3])
            }).collect();
            (name, active.map(a1), areas)
        };
        let colour = |number: u32| COLOURS[(number as usize - 1) % COLOURS.len()];
        let mut people: Vec<_> = self.people.values().map(|person| {
            let (sheet, active, areas) = place(person.window);
            json!({
                "id": person.number, "name": person.name, "colour": colour(person.number), "sheet": sheet, "active": active,
                "areas": areas, "typing": person.typing, "pointer": person.pointer,
                "said": person.said.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(8)).map(|(text, _)| text),
            })
        }).collect();
        if let Some(robot) = self.game.as_ref().and_then(|game| game.robot_now()) {
            people.push(robot);
        }
        people
    }

    /// Tell every page who is where, when that changed, a few dozen times a second at most.
    fn news(&mut self, conns: &BTreeMap<u64, Conn>) {
        if self.told_at.elapsed() < NEWS_EVERY {
            return;
        }
        self.told_at = Instant::now();
        let people = Value::Array(self.people_now()).to_string();
        if people == self.told && self.edits.is_empty() && self.people.values().all(|person| person.whisper.is_none()) {
            return;
        }
        let edits = Value::Array(std::mem::take(&mut self.edits));
        for (seat, person) in &mut self.people {
            let whisper = Value::from(person.whisper.take());
            if let Some(conn) = conns.get(&seat.0) {
                let _ = conn.out.send(Out::Room(format!("{{\"you\":{},\"people\":{people},\"edits\":{edits},\"whisper\":{whisper}}}", person.number)));
            }
        }
        self.told = people;
    }
}

fn at_sheet(at: Key) -> calc_host::value::SheetId {
    Sheet(at.0, at.1).id()
}

impl Owner {
    /// A person comes in: the first one finds the workbook opened, every one gets a window of it.
    pub(super) fn open_together(&mut self, seat: Seat) -> Result<Entry, String> {
        let invitation = self.invitation.clone().ok_or("this server keeps workbooks apart")?;
        if self.room.is_none() {
            let (first, book) = WireSession::open_blank_in(self.runtime.clone()).map_err(|err| format!("{err:?}"))?;
            first.host().set_wall_clock(|| Some(crate::session::clock_now()));
            first.welcome().map_err(|err| format!("{err:?}"))?;
            let file = if invitation.game { Some(game::workbook()) } else { invitation.file.clone() };
            if let Some((name, bytes)) = file {
                let open = Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name }));
                let posts = first.handle_text(&serde_json::to_string(&open).map_err(|e| e.to_string())?, Some(bytes));
                if let Some((reply, _)) = posts.first()
                    && let Ok(reply) = decode(reply.as_bytes(), None)
                    && let Message::Failure(reason) = reply.envelope.message
                {
                    return Err(format!("the workbook did not open: {reason:?}"));
                }
            }
            let house = SkinHost::attach(self.runtime.clone(), book, false, HostProfile::new(HostKind::local()))
                .ok_or("the workbook has closed")?;
            while house.advance() {}
            self.room = Some(Room::new(self.runtime.clone(), book, house, &invitation));
        }
        let room = self.room.as_mut().expect("opened above");
        let window = room.free.pop().or_else(|| room.runtime.open_window(room.book)).ok_or("the workbook has no window to give")?;
        let host = SkinHost::attach_window(
            room.runtime.clone(), room.book, WindowAttachment::Window(window), false, HostProfile::new(HostKind::local()),
        ).ok_or("the workbook has closed")?;
        host.start_file_macros(calc_skin_host::MacroCarrier::Page, self.policy, calc_skin_host::FileOrigin::Unknown)
            .map_err(|why| format!("macro policy: {why:?}"))?;
        room.numbers += 1;
        let number = room.numbers;
        room.people.insert(seat, Person {
            number,
            window,
            name: format!("Person {number}"),
            typing: None,
            pointer: Value::Null,
            said: None,
            undo: Vec::new(),
            redo: Vec::new(),
            whisper: None,
        });
        room.told.clear();
        Ok(Entry::Skin(WireSession::from_host(host), room.book))
    }

    /// The workbook stays when a person goes, and when the last one does.
    pub(super) fn left_together(&mut self, seat: Seat) {
        if let Some(room) = &mut self.room
            && let Some(person) = room.people.remove(&seat)
        {
            room.free.push(person.window);
        }
    }

    pub(super) fn together_text(&mut self, seat: Seat, control: &str, bytes: Option<Vec<u8>>) -> Packets {
        let entry = self.conns.get(&seat.0).and_then(|conn| conn.channels.get(&seat.1));
        match (&mut self.room, entry) {
            (Some(room), Some(Entry::Skin(skin, _))) => room.request(seat, skin, control, bytes),
            _ => Packets::new(),
        }
    }

    pub(super) fn hear(&mut self, id: u64, text: &str) -> Result<(), String> {
        let Some(room) = &mut self.room else { return Ok(()) };
        let seats: Vec<_> = room.people.keys().filter(|seat| seat.0 == id).copied().collect();
        seats.into_iter().try_for_each(|seat| room.hear(seat, text))
    }

    pub(super) fn tick_together(&mut self) {
        let Some(room) = &mut self.room else { return };
        if let Some(mut game) = room.game.take() {
            game.tick(room);
            room.game = Some(game);
        }
        room.news(&self.conns);
    }
}
