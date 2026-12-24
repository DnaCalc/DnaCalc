//! "Make the number", a race for a shared sheet. Six tiles and a target; the move is a formula that makes the target
//! from the tiles. The workbook (number-race.xlsx) deals, checks the moves and keeps the score with ordinary formulas.
//! This program only writes the clock, the names and the round's number, and can sit in as a player.
use super::{Room, a1};
use calc_skin::grid::{Area, Key, Sheet};
use serde_json::{Value, json};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const FIRST_ROW: u32 = 10;
const SEATS: u32 = 6;
const TILE_ROW: u32 = 5;
/// Columns of the Race sheet.
const NAME: u32 = 2;
const ANSWER: u32 = 3;
const AWAY: u32 = 4;
const LEFT: u32 = 5;
const POINTS: u32 = 6;
const ROUND_SECONDS: u32 = 75;
const LAST_SECONDS: u32 = 12;
const PAUSE_SECONDS: u32 = 9;
const ROUNDS: u32 = 5;
const ROBOT_SEAT: u32 = 1;

pub(super) fn workbook() -> (String, Vec<u8>) {
    ("Make the number.xlsx".into(), include_bytes!("number-race.xlsx").to_vec())
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Waiting,
    Playing,
    Pause,
}

pub(super) struct Game {
    race: Sheet,
    state: Sheet,
    rounds: Sheet,
    phase: Phase,
    round: u32,
    played: u32,
    left: u32,
    second: Instant,
    /// Who sits where: the person's number.
    seats: [Option<u32>; SEATS as usize],
    names: Vec<String>,
    robot: Option<Robot>,
}

/// The program's own player. What it types is shown letter by letter as a person's typing is.
struct Robot {
    answer: Option<mpsc::Receiver<Option<String>>>,
    formula: Option<String>,
    starts: Instant,
    typed: usize,
    at: (u32, u32),
    said: Option<(&'static str, Instant)>,
}

impl Game {
    fn key(&self, row: u32, column: u32) -> Key {
        Key(self.race.0, self.race.1, row, column)
    }

    pub(super) fn sit_down(room: &Room, robot: bool) -> Option<Self> {
        let sheets = room.sheets();
        let sheet = |name: &str| sheets.iter().find(|(_, held)| held == name).map(|(sheet, _)| *sheet);
        Some(Self {
            race: sheet("Race")?,
            state: sheet("Game")?,
            rounds: sheet("Rounds")?,
            phase: Phase::Waiting,
            round: 0,
            played: 0,
            left: 0,
            second: Instant::now(),
            seats: [None; SEATS as usize],
            names: vec![String::new(); SEATS as usize],
            robot: robot.then(|| Robot {
                answer: None, formula: None, starts: Instant::now(), typed: 0, at: (FIRST_ROW + ROBOT_SEAT, ANSWER), said: None,
            }),
        })
    }

    fn texts(&self, room: &Room, from: (u32, u32), to: (u32, u32)) -> Vec<(u32, u32, String)> {
        room.cells(Area(self.key(from.0, from.1), self.key(to.0, to.1))).into_iter()
            .map(|cell| (cell.at.2, cell.at.3, cell.text)).collect()
    }

    fn text(&self, room: &Room, row: u32, column: u32) -> String {
        self.texts(room, (row, column), (row, column)).pop().map(|cell| cell.2).unwrap_or_default()
    }

    /// A person entered `cells`.
    pub(super) fn edited(&mut self, room: &mut Room, cells: &[Key]) {
        let mut stamps = Vec::new();
        for at in cells.iter().filter(|at| Sheet(at.0, at.1) == self.race) {
            if at.3 == ANSWER && (FIRST_ROW..FIRST_ROW + SEATS).contains(&at.2) && self.phase == Phase::Playing {
                stamps.push((self.key(at.2, LEFT), self.left.to_string()));
            }
            if (at.2, at.3) == (7, 12) && self.phase == Phase::Waiting && room.input(*at).trim().eq_ignore_ascii_case("go") {
                self.played = 0;
                self.deal(room, true);
                return;
            }
        }
        if !stamps.is_empty() {
            let _ = room.enter("Time", stamps);
        }
    }

    fn deal(&mut self, room: &mut Room, afresh: bool) {
        self.round += 1;
        self.played += 1;
        self.left = ROUND_SECONDS;
        self.second = Instant::now();
        let mut cells = vec![
            (Key(self.state.0, self.state.1, 1, 2), self.round.to_string()),
            (Key(self.state.0, self.state.1, 2, 2), "play".into()),
            (Key(self.state.0, self.state.1, 4, 2), format!("{} of {ROUNDS}", self.played)),
            (self.key(TILE_ROW, 12), self.left.to_string()),
            (self.key(7, 12), String::new()),
        ];
        if afresh {
            let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |past| past.as_secs() % 1_000_000);
            cells.push((Key(self.state.0, self.state.1, 3, 2), day.to_string()));
            for row in 2..2 + ROUNDS {
                cells.extend((1..=SEATS + 2).map(|column| (Key(self.rounds.0, self.rounds.1, row, column), String::new())));
            }
        }
        for seat in 0..SEATS {
            cells.push((self.key(FIRST_ROW + seat, ANSWER), String::new()));
            cells.push((self.key(FIRST_ROW + seat, LEFT), String::new()));
        }
        let _ = room.enter("New round", cells);
        self.phase = Phase::Playing;
        while room.house.advance() {}
        if self.robot.is_some() {
            let tiles: Vec<i64> = self.texts(room, (TILE_ROW, 3), (TILE_ROW, 8)).iter().filter_map(|cell| cell.2.parse().ok()).collect();
            let target = self.text(room, TILE_ROW, 10).parse().unwrap_or(0);
            let robot = self.robot.as_mut().expect("asked above");
            let (tell, answer) = mpsc::channel();
            // Now and then it is content with a number close by.
            let near = if self.round % 3 == 2 { 4 } else { 0 };
            std::thread::spawn(move || {
                let _ = tell.send(solve(&tiles, target, near));
            });
            *robot = Robot {
                answer: Some(answer), formula: None, typed: 0, said: None,
                // Its pace differs from round to round, and leaves a person a fair chance.
                starts: Instant::now() + Duration::from_secs(u64::from(28 + (self.round * 17) % 22)),
                at: (TILE_ROW, 3),
            };
        }
    }

    fn close(&mut self, room: &mut Room) {
        let row = 1 + self.played;
        let points = self.texts(room, (FIRST_ROW, POINTS), (FIRST_ROW + SEATS - 1, POINTS));
        let at = |column| Key(self.rounds.0, self.rounds.1, row, column);
        let mut cells = vec![(at(1), self.round.to_string()), (at(SEATS + 2), self.text(room, TILE_ROW, 10))];
        cells.extend(points.into_iter().map(|(seat, _, points)| (at(2 + seat - FIRST_ROW), points)));
        // The points of this round count from the Rounds sheet from now on, so the state says it is over in the same step.
        cells.push((Key(self.state.0, self.state.1, 2, 2), if self.played < ROUNDS { "pause" } else { "over" }.into()));
        cells.push((self.key(TILE_ROW, 12), "0".into()));
        let _ = room.enter("Round over", cells);
        self.phase = if self.played < ROUNDS { Phase::Pause } else { Phase::Waiting };
        self.left = PAUSE_SECONDS;
    }

    fn seat_people(&mut self, room: &mut Room) {
        let here: Vec<(u32, String)> = room.people.values().map(|person| (person.number, person.name.clone())).collect();
        for seat in &mut self.seats {
            if seat.is_some_and(|number| !here.iter().any(|(held, _)| *held == number)) {
                *seat = None;
            }
        }
        for (number, _) in &here {
            if self.seats.contains(&Some(*number)) {
                continue;
            }
            let free = (0..self.seats.len()).find(|seat| self.seats[*seat].is_none() && !(self.robot.is_some() && *seat == ROBOT_SEAT as usize));
            if let Some(free) = free {
                self.seats[free] = Some(*number);
            }
        }
        let mut changed = Vec::new();
        for seat in 0..self.seats.len() {
            let name = if self.robot.is_some() && seat == ROBOT_SEAT as usize {
                "Robo".to_owned()
            } else {
                self.seats[seat].and_then(|number| here.iter().find(|(held, _)| *held == number)).map(|(_, name)| name.clone()).unwrap_or_default()
            };
            if self.names[seat] != name {
                // A name is text, whatever it looks like.
                let entry = if name.is_empty() { String::new() } else { format!("'{name}") };
                changed.push((self.key(FIRST_ROW + seat as u32, NAME), entry));
                self.names[seat] = name;
            }
        }
        if !changed.is_empty() {
            let _ = room.enter("Names", changed);
        }
    }

    pub(super) fn tick(&mut self, room: &mut Room) {
        if self.phase == Phase::Playing {
            self.play_robot(room);
        }
        if self.second.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.second += Duration::from_secs(1);
        self.seat_people(room);
        match self.phase {
            Phase::Waiting => self.second = Instant::now(),
            Phase::Playing => {
                if room.house.has_pending_calculation() {
                    return;
                }
                let away = self.texts(room, (FIRST_ROW, AWAY), (FIRST_ROW + SEATS - 1, AWAY));
                let exact = away.iter().filter(|cell| cell.2 == "0").count();
                self.left = self.left.saturating_sub(1);
                // Somebody has it: the others get a last chance.
                if exact > 0 {
                    self.left = self.left.min(LAST_SECONDS);
                    if let Some(robot) = &mut self.robot {
                        robot.starts = robot.starts.min(Instant::now() + Duration::from_secs(2));
                    }
                }
                if self.left == 0 || exact > 0 && exact == self.names.iter().filter(|name| !name.is_empty()).count() {
                    self.close(room);
                } else {
                    let _ = room.enter("Clock", [(self.key(TILE_ROW, 12), self.left.to_string())]);
                }
            }
            Phase::Pause => {
                self.left = self.left.saturating_sub(1);
                if self.left == 0 {
                    self.deal(room, false);
                }
            }
        }
    }

    fn play_robot(&mut self, room: &mut Room) {
        let seconds = self.left;
        let Some(robot) = &mut self.robot else { return };
        if let Some(answer) = &robot.answer
            && let Ok(found) = answer.try_recv()
        {
            robot.formula = found;
            robot.answer = None;
        }
        let now = Instant::now();
        let mine = (FIRST_ROW + ROBOT_SEAT, ANSWER);
        if now < robot.starts || robot.answer.is_some() {
            // It looks from tile to tile while it thinks.
            let step = robot.starts.saturating_duration_since(now).as_millis() / 1_700;
            robot.at = (TILE_ROW, 3 + (step as u32 * 5) % 6);
            return;
        }
        let Some(formula) = robot.formula.clone() else { return };
        robot.at = mine;
        let typed = (now.duration_since(robot.starts).as_millis() / 230) as usize;
        if typed <= formula.len() + 2 {
            robot.typed = typed.min(formula.len());
            return;
        }
        robot.formula = None;
        robot.typed = 0;
        let at = Key(self.race.0, self.race.1, mine.0, mine.1);
        let left = Key(self.race.0, self.race.1, mine.0, LEFT);
        if room.enter("Robo's move", [(at, formula), (left, seconds.to_string())]).is_ok() {
            robot.said = Some(("Got something!", now));
            room.note(0, &[at], "changed");
        }
    }

    pub(super) fn robot_now(&self) -> Option<Value> {
        let robot = self.robot.as_ref()?;
        let (row, column) = robot.at;
        let typing = robot.formula.as_ref().filter(|_| robot.typed > 0).map(|formula| &formula[..robot.typed]);
        Some(json!({
            "id": 0, "name": "Robo", "colour": "#2b8a3e", "sheet": "Race", "active": a1(self.key(row, column)),
            "areas": [[row, column, row, column]], "typing": typing, "pointer": null,
            "said": robot.said.filter(|(_, at)| at.elapsed() < Duration::from_secs(4)).map(|(text, _)| text),
        }))
    }
}

/// A formula over the tiles (C5 to H5) whose value is within `near` of `target`: exactly on it unless `near` allows
/// less, and else the closest one found in time.
fn solve(tiles: &[i64], target: i64, near: i64) -> Option<String> {
    struct Search {
        target: i64,
        near: i64,
        best: Option<(i64, String)>,
        until: Instant,
        looked: u32,
    }
    fn look(search: &mut Search, held: &[(i64, String)]) -> bool {
        search.looked += 1;
        if search.looked % 1_024 == 0 && Instant::now() > search.until {
            return true;
        }
        for (first, a) in held.iter().enumerate() {
            for (second, b) in held.iter().enumerate() {
                if first == second {
                    continue;
                }
                let rest = || held.iter().enumerate().filter(|(at, _)| *at != first && *at != second).map(|(_, kept)| kept.clone());
                for sign in ['*', '+', '-', '/'] {
                    let value = match sign {
                        '*' if first < second && a.0 > 1 && b.0 > 1 => a.0 * b.0,
                        '+' if first < second => a.0 + b.0,
                        '-' if a.0 > b.0 => a.0 - b.0,
                        '/' if b.0 > 1 && a.0 % b.0 == 0 => a.0 / b.0,
                        _ => continue,
                    };
                    let off = (value - search.target).abs();
                    let better = search.best.as_ref().is_none_or(|(best, _)| off < *best);
                    if held.len() == 2 && !better {
                        continue;
                    }
                    let text = format!("({}{sign}{})", a.1, b.1);
                    if better && (off > 0 || search.near == 0) {
                        search.best = Some((off, text.clone()));
                    }
                    if search.best.as_ref().is_some_and(|(best, _)| *best <= search.near) {
                        return true;
                    }
                    if held.len() > 2 {
                        let mut next: Vec<_> = rest().collect();
                        next.insert(0, (value, text));
                        if look(search, &next) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
    let held: Vec<_> = tiles.iter().zip('C'..='H').map(|(tile, column)| (*tile, format!("{column}{TILE_ROW}"))).collect();
    let mut search = Search { target, near, best: None, until: Instant::now() + Duration::from_secs(20), looked: 0 };
    look(&mut search, &held);
    // The outermost brackets say nothing.
    search.best.map(|(_, text)| format!("={}", text.strip_prefix('(').and_then(|text| text.strip_suffix(')')).unwrap_or(&text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: plain arithmetic of the served game.
    #[test]
    fn the_robot_finds_a_way_and_uses_each_tile_once() {
        let formula = solve(&[75, 100, 3, 8, 6, 2], 706, 0).unwrap();
        for tile in ["C5", "D5", "E5", "F5", "G5", "H5"] {
            assert!(formula.matches(tile).count() <= 1, "{formula}");
        }
        assert!(formula.starts_with('='));
    }
}
