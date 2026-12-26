//! Requests of other programs on this computer, over HTTP on the loopback address: each comes by an unguessable
//! address, carries one JSON body and gets one JSON answer. Nothing here knows what the messages mean.
//! `dnacalc serve` answers them beside its page ([`answer_post`]); the Windows app, which has no server of its own,
//! listens only while a [`LoopbackDoor`] exists.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The longest request header.
const MAX_HEADER: usize = 16 * 1024;
/// The longest body.
const MAX_BODY: usize = 1024 * 1024;
/// How often a request that waits is asked about again.
const AGAIN: Duration = Duration::from_millis(100);
/// The most requests a [`LoopbackDoor`] answers at one time.
const MOST_AT_ONCE: usize = 32;

/// 256 random bits in hexadecimal, for an address nobody can guess.
pub fn secret() -> Result<String, String> {
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| "the operating system could not supply a random URL")?;
    Ok(secret.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Sets a connection's time limits and reads its request header, and no byte after it.
pub fn read_header(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(|error| error.to_string())?;
    stream.set_write_timeout(Some(Duration::from_secs(30))).map_err(|error| error.to_string())?;
    stream.set_nodelay(true).map_err(|error| error.to_string())?;
    let mut header = Vec::new();
    let started = Instant::now();
    while !header.ends_with(b"\r\n\r\n") && header.len() < MAX_HEADER {
        // The read's own limit starts again with every byte.
        if started.elapsed() > Duration::from_secs(20) {
            return Err("the HTTP header takes too long".into());
        }
        let mut byte = [0];
        stream.read_exact(&mut byte).map_err(|_| "incomplete HTTP header")?;
        header.push(byte[0]);
    }
    Ok(header)
}

/// One request that was let in.
#[derive(Clone, Debug, Default)]
pub struct Post {
    /// The path of the address it came by, with its leading `/`.
    pub path: String,
    pub body: String,
    headers: Vec<(String, String)>,
}

impl Post {
    /// The value of a header that was sent exactly once.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut values = self.headers.iter().filter(|(header, _)| header.eq_ignore_ascii_case(name));
        let value = values.next().map(|(_, value)| value.as_str());
        values.next().is_none().then_some(value).flatten()
    }
}

/// What the program says to a [`Post`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Posted {
    /// An HTTP status and a JSON body.
    Answer(u16, String),
    /// Taken in, with nothing to answer.
    Accepted,
    /// Nothing yet: ask again, for at most this many seconds from the request's arrival.
    Later { seconds: u64 },
    /// Nothing is at this address.
    Refused,
}

/// What a program is asked about a [`Post`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// To answer it, or say [`Posted::Later`].
    Now,
    /// To answer it: the time it may wait is over.
    Last,
    /// Nothing: whoever sent it hung up. The answer is not used.
    Gone,
}

/// Answers one request whose header was read. `ask` runs on this thread, again and again while the answer is
/// [`Posted::Later`]. A request that names another host, or that a page in a browser sent, is refused.
pub fn answer_post(
    mut stream: TcpStream, request: &httparse::Request<'_, '_>, complete: bool, authority: &str,
    mut ask: impl FnMut(&Post, Asked) -> Result<Posted, String>,
) -> Result<(), String> {
    let mut post = Post {
        path: request.path.unwrap_or_default().to_owned(),
        body: String::new(),
        headers: request.headers.iter()
            .map(|header| (header.name.to_owned(), std::str::from_utf8(header.value).unwrap_or("\0").to_owned())).collect(),
    };
    let sent = |name: &str| post.headers.iter().any(|(header, _)| header.eq_ignore_ascii_case(name));
    let length = post.header("content-length").and_then(|length| length.parse::<usize>().ok());
    let refuse = |stream: &mut TcpStream, status: &str| {
        // What was sent is read first: a connection closed on unread bytes loses the answer.
        let _ = std::io::copy(&mut Read::by_ref(stream).take(length.unwrap_or(0).min(MAX_BODY) as u64), &mut std::io::sink());
        reply(stream, status, "")
    };
    // A page in a browser always says where it comes from. No page has business here.
    if !complete || post.header("host") != Some(authority) || sent("origin") || sent("sec-fetch-site") {
        return refuse(&mut stream, "403 Forbidden");
    }
    if request.method != Some("POST") {
        return refuse(&mut stream, "405 Method Not Allowed");
    }
    let json = post.header("content-type")
        .is_some_and(|kind| kind.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/json"));
    let Some(length) = length.filter(|_| json && !sent("transfer-encoding")) else {
        return refuse(&mut stream, "400 Bad Request");
    };
    if length > MAX_BODY {
        return reply(&mut stream, "413 Content Too Large", "");
    }
    if post.header("expect").is_some_and(|expect| expect.eq_ignore_ascii_case("100-continue")) {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|error| error.to_string())?;
    }
    let mut body = vec![0; length];
    let (started, mut read) = (Instant::now(), 0);
    while read < length {
        // The read's own limit starts again with every byte.
        if started.elapsed() > Duration::from_secs(60) {
            return Err("the request takes too long".into());
        }
        match stream.read(&mut body[read..]).map_err(|_| "incomplete request")? {
            0 => return Err("incomplete request".into()),
            more => read += more,
        }
    }
    let Ok(body) = String::from_utf8(body) else { return reply(&mut stream, "400 Bad Request", "") };
    post.body = body;

    let arrived = Instant::now();
    let mut asked = Asked::Now;
    loop {
        match ask(&post, asked)? {
            Posted::Answer(status, body) => {
                let status = match status { 200 => "200 OK", 404 => "404 Not Found", _ => "400 Bad Request" };
                return reply(&mut stream, status, &body);
            }
            Posted::Accepted => return reply(&mut stream, "202 Accepted", ""),
            Posted::Refused => return reply(&mut stream, "404 Not Found", ""),
            Posted::Later { seconds } => {
                if gone(&stream) {
                    ask(&post, Asked::Gone)?;
                    return Ok(());
                }
                if arrived.elapsed() >= Duration::from_secs(seconds) {
                    asked = Asked::Last;
                }
                std::thread::sleep(AGAIN);
            }
        }
    }
}

/// Whether the sender hung up.
fn gone(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let gone = match stream.peek(&mut [0]) {
        Ok(count) => count == 0,
        Err(error) => error.kind() != std::io::ErrorKind::WouldBlock,
    };
    stream.set_nonblocking(false).is_err() || gone
}

fn reply(stream: &mut TcpStream, status: &str, body: &str) -> Result<(), String> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\r\n{body}",
        body.len()
    ).map_err(|error| error.to_string())
}

/// A listener on a free loopback port, for a program without a server. It stops when this is dropped.
#[derive(Debug)]
pub struct LoopbackDoor {
    at: SocketAddr,
    shut: Arc<AtomicBool>,
}

impl LoopbackDoor {
    /// Listens, and gives each request to `ask`, on a thread of the request's own.
    pub fn open(ask: impl Fn(&Post, Asked) -> Result<Posted, String> + Send + Sync + 'static) -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
        let at = listener.local_addr().map_err(|error| error.to_string())?;
        let (shut, ask) = (Arc::new(AtomicBool::new(false)), Arc::new(ask));
        let told = shut.clone();
        std::thread::Builder::new().name("dnacalc-door".into()).spawn(move || {
            for stream in listener.incoming() {
                if told.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else {
                    std::thread::sleep(AGAIN);
                    continue;
                };
                // Each request holds one of these while it is answered. One too many is hung up on.
                if Arc::strong_count(&ask) > MOST_AT_ONCE {
                    continue;
                }
                let ask = ask.clone();
                let _ = std::thread::Builder::new().name("dnacalc-door-request".into()).spawn(move || {
                    let _ = answer(stream, &at.to_string(), &*ask);
                });
            }
        }).map_err(|error| error.to_string())?;
        Ok(Self { at, shut })
    }

    /// Where it listens, such as `http://127.0.0.1:49152`.
    pub fn origin(&self) -> String {
        format!("http://{}", self.at)
    }
}

impl Drop for LoopbackDoor {
    fn drop(&mut self) {
        self.shut.store(true, Ordering::SeqCst);
        // The listener waits for a connection: this one wakes it, and it goes.
        let _ = TcpStream::connect_timeout(&self.at, Duration::from_secs(1));
    }
}

fn answer(mut stream: TcpStream, authority: &str, ask: &(dyn Fn(&Post, Asked) -> Result<Posted, String> + Send + Sync)) -> Result<(), String> {
    let header = read_header(&mut stream)?;
    let mut slots = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut slots);
    let complete = request.parse(&header).is_ok_and(|status| status.is_complete());
    answer_post(stream, &request, complete, authority, ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(at: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(at).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Native-only: real connections to a listener of this process.
    #[test]
    fn dc_h4a7g__a_door_answers_programs_and_no_page_and_is_gone_when_dropped() {
        let door = LoopbackDoor::open(|post, asked| Ok(match (post.path.as_str(), asked) {
            ("/a", _) => Posted::Answer(200, format!("{}{}", post.body, post.header("X-One").unwrap_or("none"))),
            ("/wait", Asked::Now) => Posted::Later { seconds: 0 },
            ("/wait", _) => Posted::Accepted,
            _ => Posted::Refused,
        })).unwrap();
        let (at, host) = (door.at, door.at.to_string());
        assert_eq!(door.origin(), format!("http://{host}"));
        assert!(at.ip().is_loopback());
        let post = |host: &str, path: &str, extra: &str| {
            format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n{extra}\r\n{{}}")
        };
        assert!(sent(at, &post(&host, "/a", "x-one: 1\r\n")).ends_with("\r\n\r\n{}1"));
        assert!(sent(at, &post(&host, "/a", "x-one: 1\r\nx-one: 2\r\n")).ends_with("{}none"));
        for (request, status) in [
            (post(&host, "/wait", ""), "202"),
            (post(&host, "/b", ""), "404"),
            (post("attacker.example", "/a", ""), "403"),
            (post(&host, "/a", "Origin: https://attacker.example\r\n"), "403"),
            (post(&host, "/a", "Origin: null\r\n"), "403"),
            (post(&host, "/a", "Sec-Fetch-Site: none\r\n"), "403"),
            (post(&host, "/a", "").replace("application/json", "text/plain"), "400"),
            (post(&host, "/a", "Transfer-Encoding: chunked\r\n"), "400"),
            (format!("POST /a HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: 2000000\r\n\r\n"), "413"),
            (format!("GET /a HTTP/1.1\r\nHost: {host}\r\n\r\n"), "405"),
        ] {
            let answer = sent(at, &request);
            assert!(answer.starts_with(&format!("HTTP/1.1 {status}")), "{status}: {answer}");
        }
        drop(door);
        let closed = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            TcpStream::connect(at).is_err()
        });
        assert!(closed, "nothing listens any more");
    }

    #[test]
    fn dc_h4a7g__two_secrets_differ() {
        let (one, two) = (secret().unwrap(), secret().unwrap());
        assert!(one != two && one.len() == 64 && one.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
}
