//! `dnacalc tui`: the worksheet in this terminal. The window is `dna_terminal`, which knows the skin contract alone;
//! here are the workbook it talks to, in this process, and the files.

use calc_host::SaveFormat;
use calc_skin_host::{Pace, WireSession};
use calc_platform_desktop::write_replacing;
use dna_terminal::{Colors, Host, Options, Packets, Window};
use std::io::ErrorKind;
use std::path::PathBuf;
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
    /// The file as this window read or wrote it last: the place, and a hash of what it held.
    seen: Option<(PathBuf, u64)>,
    /// The file read last, which is not open yet.
    reading: Option<(PathBuf, u64)>,
}

fn hash(bytes: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

impl Workbook {
    fn new(locale: Option<&str>) -> Result<Self, String> {
        let wire = WireSession::open_blank(crate::serve::regional_options(locale)?).map_err(|why| format!("{why:?}"))?;
        wire.host().set_wall_clock(|| Some(crate::session::clock_now()));
        wire.host().runtime().set_linked_files(std::rc::Rc::new(calc_skin_host::read_linked_file));
        wire.host().set_function_info_reader(calc_addin_host::function_info_beside);
        Ok(Self { wire, pace: Pace::default(), seen: None, reading: None })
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
        self.reading = Some((path.clone(), hash(&bytes)));
        Ok((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), bytes))
    }

    fn opened(&mut self, path: &str) {
        self.seen = self.reading.take().filter(|(read, _)| *read == full(path));
        self.wire.host().set_file_location(full(path).to_string_lossy().into_owned());
    }

    fn exists(&self, path: &str) -> bool {
        full(path).exists()
    }

    fn changed_elsewhere(&self, path: &str) -> bool {
        let path = full(path);
        self.seen.as_ref().is_some_and(|(place, held)| *place == path && std::fs::read(&path).is_ok_and(|now| hash(&now) != *held))
    }

    fn location(&self) -> Option<String> {
        self.wire.host().file()?.location
    }

    fn loses_macros(&self, path: &str) -> bool {
        matches!(SaveFormat::of_file(path), Some(SaveFormat::Spreadsheet(format)) if !format.macro_enabled())
            && self.wire.host().file().is_some_and(|file| file.macros)
    }

    fn save(&mut self, path: &str, drop_macros: bool) -> Result<bool, String> {
        let path = full(path);
        let name = path.to_string_lossy();
        let format = SaveFormat::of_file(&name).ok_or("DNA Calc saves .xlsx, .xlsm, .xlsb, .xltx, .xltm and .xlam files.")?;
        let mut written = None;
        let (host, write) = (self.wire.host(), |bytes: &[u8]| {
            written = Some(hash(bytes));
            write_replacing(&path, bytes)
        });
        let saved = if drop_macros { host.save_without_macros(&name, format, write) } else { host.save_as(&name, format, write) }?;
        if let (true, Some(held)) = (saved, written) {
            self.seen = Some((path, held));
        }
        Ok(saved)
    }
}

/// The whole path of what a person typed. On a Mac the accents in its name are whole.
fn full(path: &str) -> PathBuf {
    let home = path.strip_prefix("~/").and_then(|rest| Some(std::env::home_dir()?.join(rest)));
    let path = home.unwrap_or_else(|| PathBuf::from(path));
    calc_host_vba::macro_files::whole_name(std::path::absolute(&path).unwrap_or(path))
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
