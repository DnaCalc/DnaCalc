//! Takes the reports people send from DNA Calc and adds each to a file for the day.
//!
//! `POST /feedback` with the report as `text/plain`. The answer is `received` once the report is on the disk.
//! What is kept is the text the person saw before they sent it and the time it came. The sender's network
//! address is used in memory, to stop one sender from flooding us, and is never written. No cookie is set.
//!
//! Caddy stands in front of it (deploy/caddy/sites.caddy) and gives the sender's address in `X-Forwarded-For`.
//!
//! ```text
//! dnacalc-feedback <folder> [<address:port>]      # 127.0.0.1:8791 unless told otherwise
//! ```

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The longest report, in bytes. The box in DNA Calc cannot make one as long: a note of 2,000 characters and the
/// names of at most 100 missing members (apps/dna-kit/src/report.rs).
const LONGEST: usize = 32 * 1024;
const LONGEST_HEAD: usize = 16 * 1024;
/// How long a sender may take over one request.
const PATIENCE: Duration = Duration::from_secs(10);
const HOUR: Duration = Duration::from_secs(3600);
/// Reports in an hour, from one sender and from everybody.
const FROM_ONE: usize = 10;
const FROM_ALL: usize = 300;
/// All kept reports together, in bytes. Beyond it nothing is taken, so a flood cannot fill the host's disk.
const ROOM: u64 = 200 * 1024 * 1024;
const AT_ONCE: usize = 32;

/// When reports came in during the last hour, by sender. It lives in memory only.
#[derive(Default)]
struct Recent(HashMap<String, Vec<Instant>>);

impl Recent {
    fn admits(&mut self, sender: &str, now: Instant) -> bool {
        self.0.retain(|_, times| {
            times.retain(|time| now.duration_since(*time) < HOUR);
            !times.is_empty()
        });
        let all: usize = self.0.values().map(Vec::len).sum();
        let one = self.0.get(sender).map_or(0, Vec::len);
        if all >= FROM_ALL || one >= FROM_ONE {
            return false;
        }
        self.0.entry(sender.to_owned()).or_default().push(now);
        true
    }
}

struct Reports {
    folder: PathBuf,
    recent: Mutex<Recent>,
    /// Held while a report is written, so that two never share a line.
    writing: Mutex<()>,
}

/// A request, as far as it matters here.
#[derive(Debug, PartialEq)]
struct Request {
    method: String,
    path: String,
    kind: String,
    sender: String,
    body: Vec<u8>,
}

/// The answer: a status line and a sentence.
type Answer = (&'static str, &'static str);

const RECEIVED: Answer = ("200 OK", "received");
const TOO_LONG: Answer = ("413 Content Too Large", "The report is too long.");
const UNCLEAR: Answer = (
    "400 Bad Request",
    "This address takes a report as plain text.",
);

impl Reports {
    fn answer(&self, request: &Request) -> Answer {
        if request.path != "/feedback" {
            return ("404 Not Found", "Reports go to /feedback.");
        }
        if request.method != "POST" {
            return ("405 Method Not Allowed", "Send the report with POST.");
        }
        if request.kind != "text/plain" {
            return ("415 Unsupported Media Type", UNCLEAR.1);
        }
        let Ok(text) = std::str::from_utf8(&request.body) else {
            return UNCLEAR;
        };
        if text.trim().is_empty() {
            return ("400 Bad Request", "The report is empty.");
        }
        let admitted = self
            .recent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .admits(&request.sender, Instant::now());
        if !admitted {
            return (
                "429 Too Many Requests",
                "Too many reports in the last hour. Please try again later.",
            );
        }
        match self.keep(text) {
            Ok(true) => RECEIVED,
            Ok(false) => {
                eprintln!("the folder for reports is full");
                (
                    "507 Insufficient Storage",
                    "There is no room for the report.",
                )
            }
            Err(why) => {
                eprintln!("a report could not be written: {why}");
                ("500 Internal Server Error", "The report could not be kept.")
            }
        }
    }

    /// Adds the report to the day's file. `false` when there is no room.
    fn keep(&self, text: &str) -> io::Result<bool> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let line = format!(
            "{{\"received\":\"{}\",\"text\":{}}}\n",
            stamp(seconds_now()),
            json(text)
        );
        if size(&self.folder)? + line.len() as u64 > ROOM {
            return Ok(false);
        }
        let day = &stamp(seconds_now())[..10];
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join(format!("{day}.jsonl")))?;
        file.write_all(line.as_bytes())?;
        file.sync_data()?;
        Ok(true)
    }
}

fn size(folder: &Path) -> io::Result<u64> {
    let mut all = 0;
    for entry in fs::read_dir(folder)? {
        all += entry?.metadata()?.len();
    }
    Ok(all)
}

fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// `2026-12-25T09:30:00Z`, from seconds since 1970 (Howard Hinnant's `civil_from_days`).
fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

/// The text as a JSON string on one line.
fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            // Line ends some readers know, and the controls a terminal obeys.
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Reads one request. The error is the answer to give.
fn read(stream: &mut impl Read, until: Instant) -> Result<Request, Answer> {
    let mut bytes = Vec::new();
    let mut part = [0; 4096];
    let mut more = |bytes: &mut Vec<u8>| -> Result<(), Answer> {
        if Instant::now() > until {
            return Err(("408 Request Timeout", "The report took too long to arrive."));
        }
        match stream.read(&mut part) {
            Ok(0) | Err(_) => Err(UNCLEAR),
            Ok(count) => {
                bytes.extend_from_slice(&part[..count]);
                Ok(())
            }
        }
    };
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|four| four == b"\r\n\r\n") {
            break at;
        }
        if bytes.len() > LONGEST_HEAD {
            return Err(("431 Request Header Fields Too Large", UNCLEAR.1));
        }
        more(&mut bytes)?;
    };
    let head = std::str::from_utf8(&bytes[..end])
        .map_err(|_| UNCLEAR)?
        .to_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let method = first.next().unwrap_or_default().to_owned();
    let path = first.next().unwrap_or_default().to_owned();
    let (mut kind, mut sender, mut length) = (String::new(), String::new(), 0_usize);
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(UNCLEAR)?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-type" => {
                kind = value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
            }
            "content-length" => length = value.parse().map_err(|_| UNCLEAR)?,
            "transfer-encoding" => return Err(("411 Length Required", UNCLEAR.1)),
            // The last address is the one Caddy itself saw.
            "x-forwarded-for" => {
                sender = value
                    .rsplit(',')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
            }
            _ => {}
        }
    }
    if length > LONGEST {
        return Err(TOO_LONG);
    }
    let mut body = bytes.split_off(end + 4);
    while body.len() < length {
        more(&mut body)?;
    }
    body.truncate(length);
    Ok(Request {
        method,
        path,
        kind,
        sender,
        body,
    })
}

fn serve(mut stream: TcpStream, reports: &Reports) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let (status, says) = match read(&mut stream, Instant::now() + PATIENCE) {
        Ok(request) => reports.answer(&request),
        Err(answer) => answer,
    };
    // The desktop app's page has another origin than dnacalc.com, and it may read the answer.
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{says}",
        says.len()
    )?;
    stream.flush()
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(
        args.next()
            .ok_or("usage: dnacalc-feedback <folder> [<address:port>]")?,
    );
    let address = args.next().unwrap_or_else(|| "127.0.0.1:8791".into());
    fs::create_dir_all(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let listener = TcpListener::bind(&address).map_err(|why| format!("{address}: {why}"))?;
    println!(
        "taking reports on http://{address}/feedback into {}",
        folder.display()
    );
    let reports = Arc::new(Reports {
        folder,
        recent: Mutex::default(),
        writing: Mutex::default(),
    });
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if open.fetch_add(1, Ordering::Relaxed) >= AT_ONCE {
            open.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let (reports, open) = (Arc::clone(&reports), Arc::clone(&open));
        std::thread::spawn(move || {
            // A sender who goes away affects only their own report.
            let _ = serve(stream, &reports);
            open.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(text: &str) -> Result<Request, Answer> {
        read(&mut text.as_bytes(), Instant::now() + PATIENCE)
    }

    fn reports(name: &str) -> Reports {
        let folder =
            std::env::temp_dir().join(format!("dnacalc-feedback-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Reports {
            folder,
            recent: Mutex::default(),
            writing: Mutex::default(),
        }
    }

    fn post(body: &str, sender: &str) -> Request {
        asked(&format!(
            "POST /feedback HTTP/1.1\r\nHost: dnacalc.com\r\nContent-Type: text/plain;charset=UTF-8\r\n\
             X-Forwarded-For: 10.0.0.1, {sender}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ))
        .unwrap()
    }

    #[test]
    fn keeps_the_text_and_the_time_and_nothing_about_the_sender() {
        let reports = reports("keeps");
        let text = "Missing: \"Workbook.CustomXMLParts\"\nNote: caf\u{e9} \\ \u{1b}[31m";
        assert_eq!(reports.answer(&post(text, "203.0.113.9")), RECEIVED);
        let day = fs::read_dir(&reports.folder)
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let kept = fs::read_to_string(day.path()).unwrap();
        assert_eq!(kept.lines().count(), 1);
        assert!(kept.contains(
            r#""text":"Missing: \"Workbook.CustomXMLParts\"\nNote: café \\ \u001b[31m"}"#
        ));
        assert!(!kept.contains("203.0.113.9"));
        fs::remove_dir_all(&reports.folder).unwrap();
    }

    #[test]
    fn one_sender_cannot_flood_and_another_still_gets_through() {
        let reports = reports("flood");
        for _ in 0..FROM_ONE {
            assert_eq!(reports.answer(&post("a", "203.0.113.9")), RECEIVED);
        }
        assert!(
            reports
                .answer(&post("a", "203.0.113.9"))
                .0
                .starts_with("429")
        );
        assert_eq!(reports.answer(&post("a", "203.0.113.10")), RECEIVED);
        let mut recent = Recent::default();
        let start = Instant::now();
        assert!((0..FROM_ONE).all(|_| recent.admits("a", start)));
        assert!(!recent.admits("a", start));
        assert!(recent.admits("a", start + HOUR));
        fs::remove_dir_all(&reports.folder).unwrap();
    }

    #[test]
    fn refuses_what_is_not_a_report() {
        let reports = reports("refuses");
        assert!(reports.answer(&post(" \n", "a")).0.starts_with("400"));
        let mut other = post("a", "a");
        other.method = "GET".into();
        assert!(reports.answer(&other).0.starts_with("405"));
        other = post("a", "a");
        other.kind = "application/json".into();
        assert!(reports.answer(&other).0.starts_with("415"));
        let long = format!(
            "POST /feedback HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            LONGEST + 1
        );
        assert_eq!(asked(&long), Err(TOO_LONG));
        assert_eq!(
            asked("POST /feedback HTTP/1.1\r\nContent-Length: 9\r\n\r\nshort"),
            Err(UNCLEAR)
        );
        assert_eq!(fs::read_dir(&reports.folder).unwrap().count(), 0);
        fs::remove_dir_all(&reports.folder).unwrap();
    }

    #[test]
    fn writes_the_time_as_a_date() {
        assert_eq!(stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(stamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(stamp(1_798_191_000), "2026-12-25T09:30:00Z");
    }
}
