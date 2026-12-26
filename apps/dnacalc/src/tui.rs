//! `dnacalc tui`: the worksheet in this terminal. The window is `dna_terminal`, which knows the skin contract alone;
//! here are the workbook it talks to, in this process, and the files.

use calc_host::SpreadsheetFormat;
use calc_skin_host::{Pace, WireSession};
use dna_terminal::{Colors, Host, Options, Packets, Window};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const USAGE: &str = "usage: dnacalc tui [<book>] [--app] [--locale <culture>] [--colors terminal|workbook] [--no-mouse]
  <book>               the workbook to open; a new one with that name when there is no such file
  --app                show the workbook's App by itself: its inputs and results, without the sheet
  --locale <culture>   the regional settings (default this computer's)
  --colors workbook    the workbook's own colors, for a terminal with 24-bit color (default: the terminal's 16)
  --no-mouse           leave the mouse to the terminal";

/// The workbook on show and its file.
struct Workbook {
    wire: WireSession,
    pace: Pace,
}

impl Workbook {
    fn new(locale: Option<&str>) -> Result<Self, String> {
        let wire = WireSession::open_blank(crate::serve::regional_options(locale)?).map_err(|why| format!("{why:?}"))?;
        wire.host().set_wall_clock(|| Some(crate::session::clock_now()));
        wire.host().set_function_info_reader(calc_addin_host::function_info_beside);
        Ok(Self { wire, pace: Pace::default() })
    }
}

impl Host for Workbook {
    fn send(&mut self, control: &str, bytes: Option<Vec<u8>>) -> Packets {
        self.wire.handle_text(control, bytes)
    }

    fn tick(&mut self, elapsed: Duration) -> Packets {
        let begun = Instant::now();
        let packets = self.wire.tick(elapsed, self.pace.formulas());
        self.pace = self.pace.after(begun.elapsed());
        packets
    }

    fn calculating(&self) -> bool {
        self.wire.host().has_pending_calculation()
    }

    fn read(&mut self, path: &str) -> Result<(String, Vec<u8>), String> {
        let path = full(path);
        let bytes = std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        Ok((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), bytes))
    }

    fn opened(&mut self, path: &str) {
        self.wire.host().set_file_location(full(path).to_string_lossy().into_owned());
    }

    fn exists(&self, path: &str) -> bool {
        full(path).exists()
    }

    fn location(&self) -> Option<String> {
        self.wire.host().file()?.location
    }

    fn loses_macros(&self, path: &str) -> bool {
        format_of(&full(path)).is_some_and(|format| !format.macro_enabled())
            && self.wire.host().file().is_some_and(|file| file.macros)
    }

    fn save(&mut self, path: &str, drop_macros: bool) -> Result<bool, String> {
        let path = full(path);
        let format = format_of(&path).ok_or("DNA Calc saves .xlsx, .xlsm, .xltx, .xltm and .xlam files.")?;
        let (host, name, write) = (self.wire.host(), path.to_string_lossy(), |bytes: &[u8]| write_replacing(&path, bytes));
        if drop_macros { host.save_without_macros(&name, format, write) } else { host.save_as(&name, format, write) }
    }
}

/// The whole path of what a person typed.
fn full(path: &str) -> PathBuf {
    let home = path.strip_prefix("~/").and_then(|rest| Some(std::env::home_dir()?.join(rest)));
    let path = home.unwrap_or_else(|| PathBuf::from(path));
    std::path::absolute(&path).unwrap_or(path)
}

fn format_of(path: &Path) -> Option<SpreadsheetFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    [SpreadsheetFormat::Xlsx, SpreadsheetFormat::Xlsm, SpreadsheetFormat::Xltx, SpreadsheetFormat::Xltm, SpreadsheetFormat::Xlam]
        .into_iter().find(|format| format.extension() == extension)
}

/// Writes beside the file and puts the result in its place, so that a failure leaves the old file whole.
fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    // A link stays one: the file it leads to is replaced.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut temporary = path.clone().into_os_string();
    temporary.push(".dnacalc-saving");
    let temporary = PathBuf::from(temporary);
    let written = std::fs::write(&temporary, bytes).and_then(|()| {
        if let Ok(before) = std::fs::metadata(&path) {
            std::fs::set_permissions(&temporary, before.permissions())?;
        }
        std::fs::rename(&temporary, &path)
    });
    written.map_err(|why| {
        let _ = std::fs::remove_file(&temporary);
        format!("{}: {why}", path.display())
    })
}

/// A window over a new workbook, with `book` opened in it. A file that is not there yet gives its name to Save.
fn open(book: Option<&str>, locale: Option<&str>) -> Result<Window, String> {
    let window = Window::new(Box::new(Workbook::new(locale)?), &crate::skin::installed());
    match book {
        Some(book) if matches!(std::fs::metadata(full(book)), Err(why) if why.kind() == ErrorKind::NotFound) => window.offer_path(book),
        Some(book) => window.open_file(book)?,
        None => {}
    }
    Ok(window)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let (mut book, mut app, mut locale, mut options) = (None, false, None, Options::default());
    let mut rest = args.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        match arg {
            "--app" => app = true,
            "--locale" => locale = Some(rest.next().ok_or("--locale needs a culture")?),
            "--colors" => {
                options.colors = match rest.next() {
                    Some("terminal") => Colors::Terminal,
                    Some("workbook") => Colors::Workbook,
                    _ => return Err("--colors needs terminal or workbook".into()),
                }
            }
            "--no-mouse" => options.mouse = false,
            option if option.starts_with('-') => return Err(format!("unknown option {option}\n{USAGE}")),
            path if book.is_none() => book = Some(path),
            _ => return Err(USAGE.into()),
        }
    }
    let window = open(book, locale)?;
    if app {
        window.open_app(true)?;
    }
    dna_terminal::run(&window, options).map_err(|why| why.to_string())
}

#[cfg(test)]
#[path = "tui/tests.rs"]
mod tests;
