//! A key press and the mouse. A key goes to an open question first, then to the keymap, and is text or a movement of the
//! caret when no command wants it.

use crate::sheet::Layout;
use crate::window::Window;
use calc_skin::grid::{Area, Direction, Key};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use dna_skin_runtime::commands::{Chord, InputMode, Invocation, KeyInput, Resolution};
use dna_skin_runtime::movement::{LAST_COLUMN, LAST_ROW, merge_at};
use std::time::{Duration, Instant};

/// How far the wheel turns the sheet.
const WHEEL: usize = 3;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What the mouse did last.
#[derive(Default)]
pub(crate) struct Mouse {
    /// The cell a drag began at.
    from: Option<Key>,
    clicked: Option<(Instant, Key)>,
}

impl Mouse {
    pub fn dragging(&self) -> bool {
        self.from.is_some()
    }
}

/// A key press in the words of the keymap, which are the browser's.
fn input(event: &KeyEvent) -> Option<KeyInput> {
    let held = |modifier| event.modifiers.contains(modifier);
    let mut shift = held(KeyModifiers::SHIFT);
    let key = match event.code {
        KeyCode::Char(c) => {
            // A terminal may send Shift only in the letter itself.
            shift |= c.is_uppercase();
            c.to_string()
        }
        KeyCode::Up => "ArrowUp".into(),
        KeyCode::Down => "ArrowDown".into(),
        KeyCode::Left => "ArrowLeft".into(),
        KeyCode::Right => "ArrowRight".into(),
        KeyCode::BackTab => {
            shift = true;
            "Tab".into()
        }
        KeyCode::Esc => "Escape".into(),
        KeyCode::F(number) => format!("F{number}"),
        KeyCode::Menu => "ContextMenu".into(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Insert => "Insert".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::PageUp => "PageUp".into(),
        KeyCode::PageDown => "PageDown".into(),
        _ => return None,
    };
    Some(KeyInput {
        key,
        ctrl: held(KeyModifiers::CONTROL),
        alt: held(KeyModifiers::ALT),
        shift,
        meta: held(KeyModifiers::SUPER),
        alt_graph: false,
        composing: false,
    })
}

/// A chord as this program writes it: arrows as arrows.
pub(crate) fn shown(chord: &str) -> String {
    let short = [("ArrowUp", "↑"), ("ArrowDown", "↓"), ("ArrowLeft", "←"), ("ArrowRight", "→"), ("Escape", "Esc"), ("Delete", "Del")];
    short.iter().fold(chord.to_owned(), |chord, (long, short)| chord.replace(long, short))
}

impl Window {
    /// What the terminal reports: a key, the mouse, pasted text or its new size.
    pub fn event(&self, event: Event) {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if let Some(input) = input(&key) {
                    self.key(&input);
                }
            }
            Event::Mouse(mouse) => self.mouse(mouse),
            Event::Paste(text) => self.paste(&text),
            Event::Resize(columns, rows) => self.resize(columns, rows),
            _ => {}
        }
    }

    /// Presses one key by the name the keymap has for it, such as `Ctrl+ArrowDown`: for a script or a test.
    pub fn press(&self, chord: &str) -> Result<(), String> {
        let Chord { ctrl, alt, shift, meta, key } = Chord::parse(chord)?;
        self.key(&KeyInput { key, ctrl, alt, shift, meta, alt_graph: false, composing: false });
        Ok(())
    }

    /// Text that came in one piece from the terminal's clipboard.
    pub fn paste(&self, text: &str) {
        if self.view(|view| view.ask.is_some()) {
            self.paste_into_ask(text);
        } else if self.in_app() {
            self.paste_into_app(text);
        } else if let Err(reason) = self.paste_text(text) {
            self.say(reason);
        }
    }

    /// Types `text`, one key for each character.
    pub fn type_keys(&self, text: &str) {
        for c in text.chars() {
            self.key(&KeyInput {
                key: c.to_string(), ctrl: false, alt: false, shift: c.is_uppercase(), meta: false, alt_graph: false, composing: false,
            });
        }
    }

    /// The keys that a macro sent.
    pub(crate) fn press_sent(&self, keys: Vec<calc_skin::PressedKey>) {
        for calc_skin::PressedKey { key, ctrl, alt, shift } in keys {
            self.key(&KeyInput { key, ctrl, alt, shift, meta: false, alt_graph: false, composing: false });
        }
    }

    fn key(&self, input: &KeyInput) {
        if let Some(ask) = self.view(|view| view.ask.clone()) {
            return self.answer_key(ask, input);
        }
        if self.in_app() && self.app_key(input) {
            return;
        }
        let context = self.context();
        let resolve = |input: &KeyInput| self.commands(|_, keymap| keymap.resolve(input, &context));
        let mut resolution = resolve(input);
        if resolution == Resolution::Unbound && input.ctrl && !input.shift {
            // The sign that Shift and a digit give arrives without the Shift: Ctrl+$ is the keymap's Ctrl+Shift+$.
            let shifted = KeyInput { shift: true, ..input.clone() };
            if input.key.chars().all(|c| c.is_ascii_punctuation()) {
                resolution = resolve(&shifted);
            }
        }
        match resolution {
            Resolution::Command(command) => self.invoke(&Invocation::of(command)),
            Resolution::Text | Resolution::Unbound if self.in_app() => {}
            Resolution::Text | Resolution::Unbound => self.unbound(input),
        }
    }

    /// A key that is no command: text, or the caret of the open draft.
    fn unbound(&self, input: &KeyInput) {
        let editing = self.mode().editing();
        if let Some(text) = input.text() {
            if editing {
                self.type_text(text);
            } else if self.context().read_only {
                self.say("This workbook is read-only.");
            } else {
                self.begin(Some(text.to_owned()));
            }
            return;
        }
        if !editing {
            return;
        }
        let arrow = |direction| self.arrow(direction, input.shift, input.ctrl);
        match input.key.as_str() {
            "ArrowUp" => arrow(Direction::Up),
            "ArrowDown" => arrow(Direction::Down),
            "ArrowLeft" => arrow(Direction::Left),
            "ArrowRight" => arrow(Direction::Right),
            "Home" => self.caret_to_line(false),
            "End" => self.caret_to_line(true),
            "Backspace" => self.rub_out(false),
            "Delete" => self.rub_out(true),
            _ => {}
        }
    }

    fn mouse(&self, event: MouseEvent) {
        if self.in_app() {
            return match event.kind {
                _ if self.view(|view| view.ask.is_some()) => {}
                MouseEventKind::ScrollDown => self.scroll_app(1),
                MouseEventKind::ScrollUp => self.scroll_app(-1),
                MouseEventKind::Down(MouseButton::Left) => self.click_app(event.column, event.row),
                _ => {}
            };
        }
        let Some(layout) = self.layout().filter(|_| self.view(|view| view.ask.is_none())) else { return };
        let (x, y) = (event.column, event.row);
        match event.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = event.kind == MouseEventKind::ScrollDown;
                self.scroll_to((layout.along(true, layout.first.0, down, WHEEL), layout.first.1));
            }
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => {
                let right = event.kind == MouseEventKind::ScrollRight;
                self.scroll_to((layout.first.0, layout.along(false, layout.first.1, right, 1)));
            }
            MouseEventKind::Down(MouseButton::Left) => self.click(&layout, x, y, event.modifiers.contains(KeyModifiers::SHIFT)),
            MouseEventKind::Drag(MouseButton::Left) => {
                let (Some(from), Some(at)) = (self.view(|view| view.mouse.from), layout.cell_at(x, y)) else { return };
                if self.mode().editing() {
                    self.point_at(at, true);
                } else {
                    self.select_to(from, at);
                }
            }
            MouseEventKind::Up(_) => self.view(|view| view.mouse.from = None),
            _ => {}
        }
    }

    fn click(&self, layout: &Layout, x: u16, y: u16, extend: bool) {
        if let Some(at) = layout.cell_at(x, y) {
            let at = merge_at(&layout.merges, at).map_or(at, |area| area.0);
            return self.click_cell(at, extend);
        }
        if self.mode().editing() {
            return;
        }
        if let Some(sheet) = crate::draw::tab_at(self, x, y) {
            return self.go_to_sheet(sheet);
        }
        if y == 0 {
            return self.command("grid.edit-cell");
        }
        // A heading selects its row or column.
        let whole = |first: Key, last: Key| self.select(first, vec![Area(first, last)]);
        let cell = |row, column| Key(layout.sheet.0, layout.sheet.1, row, column);
        if let Some(column) = layout.columns.iter().find(|column| y == 1 && (column.x..column.x + column.width).contains(&x)) {
            whole(cell(1, column.index), cell(LAST_ROW, column.index));
        } else if let Some(row) = layout.rows.iter().find(|row| row.y == y && x < layout.heading) {
            whole(cell(row.index, 1), cell(row.index, LAST_COLUMN));
        }
    }

    fn click_cell(&self, at: Key, extend: bool) {
        let now = Instant::now();
        if self.mode().editing() {
            if self.point_at(at, extend) {
                self.view(|view| view.mouse.from = Some(at));
                return;
            }
            let window = self.clone();
            return self.commit_then(move |_| window.select_whole(at));
        }
        let twice = self.view(|view| view.mouse.clicked.replace((now, at)))
            .is_some_and(|(before, cell)| cell == at && now - before < DOUBLE_CLICK);
        if twice && self.mode() == InputMode::Ready {
            return self.command("grid.edit-cell");
        }
        match self.active().filter(|_| extend || self.peek(dna_skin_runtime::client::Client::extending_selection)) {
            Some(anchor) => self.select_to(anchor, at),
            None => self.select_whole(at),
        }
        self.view(|view| view.mouse.from = Some(at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_press_reads_as_the_keymap_writes_it() {
        let chord = |code, modifiers| input(&KeyEvent::new(code, modifiers)).unwrap().chord().to_string();
        assert_eq!(chord(KeyCode::BackTab, KeyModifiers::NONE), "Shift+Tab");
        assert_eq!(chord(KeyCode::Char('Q'), KeyModifiers::CONTROL), "Ctrl+Shift+Q");
        assert_eq!(chord(KeyCode::Char(' '), KeyModifiers::CONTROL), "Ctrl+Space");
        assert_eq!(shown("Ctrl+ArrowDown"), "Ctrl+↓");
    }
}
