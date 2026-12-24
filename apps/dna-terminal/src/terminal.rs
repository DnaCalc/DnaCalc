//! The terminal: raw mode, the loop, and the way back to the shell.

use crate::cells::Colors;
use crate::window::Window;
use crossterm::clipboard::CopyToClipboard;
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags, poll, read,
};
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, SetTitle, disable_raw_mode, enable_raw_mode, supports_keyboard_enhancement};
use crossterm::{execute, queue};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

/// How the window uses its terminal.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub colors: Colors,
    /// Whether clicks and the wheel come here. Without it the terminal marks text with the mouse as usual.
    pub mouse: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { colors: Colors::Terminal, mouse: true }
    }
}

/// The workbook works at least this often while no key is pressed: its clock and its timers.
const IDLE: Duration = Duration::from_millis(500);
/// How long a calculation goes on between two pictures.
const FRAME: Duration = Duration::from_millis(50);

/// Gives the terminal back as it was, also when the program panics.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        restore();
    }
}

fn restore() {
    let mut out = io::stdout();
    // Each of these is harmless where it was not on, and nothing helps where one fails.
    let _ = execute!(out, PopKeyboardEnhancementFlags);
    let _ = execute!(out, DisableMouseCapture);
    let _ = execute!(out, DisableBracketedPaste, LeaveAlternateScreen, crossterm::cursor::Show);
    let _ = disable_raw_mode();
}

/// Runs `window` in this terminal until the person closes it.
pub fn run(window: &Window, options: Options) -> io::Result<()> {
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        return Err(io::Error::other("this needs a terminal: its input or output goes somewhere else"));
    }
    window.view(|view| view.colors = options.colors);
    enable_raw_mode()?;
    let _restore = Restore;
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        restore();
        before(panic);
    }));
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen, EnableBracketedPaste)?;
    if options.mouse {
        execute!(out, EnableMouseCapture)?;
    }
    // Where the terminal can, it tells Ctrl+Shift+arrow, Ctrl+Enter and Ctrl+1 apart from the plain keys.
    if supports_keyboard_enhancement().unwrap_or(false) {
        execute!(out, PushKeyboardEnhancementFlags(
            KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS,
        ))?;
    }
    let mut terminal = Terminal::new(CrosstermBackend::new(out))?;
    let size = terminal.size()?;
    window.resize(size.width, size.height);
    let (mut title, mut last) = (String::new(), Instant::now());
    while !window.quits() {
        let now = window.title();
        if now != title {
            queue!(io::stdout(), SetTitle(&now))?;
            title = now;
        }
        terminal.draw(|frame| crate::draw::draw(window, frame))?;
        // Every key that waits is taken before the next picture, so that a held key does not lag behind.
        let drawn = Instant::now();
        let mut wait = if window.calculating() { Duration::ZERO } else { IDLE };
        loop {
            let pressed = poll(wait)?;
            if pressed {
                window.event(read()?);
            }
            let changed = window.tick(last.elapsed());
            last = Instant::now();
            let calculating = window.calculating();
            wait = Duration::ZERO;
            // While it calculates, the picture waits until there is something to show.
            if window.quits() || !(pressed || calculating) || drawn.elapsed() > FRAME && (pressed || changed || calculating) {
                break;
            }
        }
        if let Some(text) = window.view(|view| view.clipboard.out.take()) {
            // A terminal that has no such sequence passes over it.
            execute!(io::stdout(), CopyToClipboard::to_clipboard_from(text))?;
        }
        io::stdout().flush()?;
    }
    Ok(())
}
