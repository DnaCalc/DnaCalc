//! Where the programs of this computer find the doors that a person opened for their agent (dc-uzzx8). DNA Calc writes
//! the address of each into one small file among the person's settings, which only that person can read, and
//! `dnacalc mcp` looks there. Nothing listens because of it: a door is open only after the person opened it, and an
//! address whose door was shut answers nothing.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Doors remembered, the last one opened first.
const MOST: usize = 8;

/// The file with the addresses.
pub fn place() -> PathBuf {
    crate::folders::settings().join("agent-doors")
}

/// The addresses in this file, the last one opened first. Only those on the loopback address count.
pub fn open_at(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file).unwrap_or_default().lines().filter(|line| at(line).is_some()).map(str::to_owned).collect()
}

/// Puts an address first in this file.
pub fn announce(file: &Path, address: &str) -> Result<(), String> {
    let mut all = open_at(file);
    all.retain(|known| known != address);
    all.insert(0, address.to_owned());
    all.truncate(MOST);
    write(file, &all)
}

/// Takes an address out of this file: its door is shut.
pub fn withdraw(file: &Path, address: &str) {
    let mut all = open_at(file);
    if all.iter().any(|known| known == address) {
        all.retain(|known| known != address);
        let _ = write(file, &all);
    }
}

fn write(file: &Path, all: &[String]) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", file.display());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let next = file.with_extension(format!("{}.new", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut open = options.open(&next).map_err(failed)?;
    open.write_all(all.iter().map(|line| format!("{line}\n")).collect::<String>().as_bytes()).map_err(failed)?;
    drop(open);
    std::fs::rename(&next, file).map_err(failed)
}

/// The host and the path of a door's address.
fn at(address: &str) -> Option<(SocketAddr, &str)> {
    let (host, path) = address.strip_prefix("http://")?.split_once('/')?;
    let host: SocketAddr = host.parse().ok()?;
    host.ip().is_loopback().then_some((host, path))
}

/// Connects to a door to send one message. Keep a copy of the connection to hang up before the answer is there.
pub fn knock(address: &str) -> Option<TcpStream> {
    TcpStream::connect_timeout(&at(address)?.0, Duration::from_secs(2)).ok()
}

/// Sends one message over this connection and waits for the answer, however long it takes: its HTTP status and its body.
pub fn send(mut stream: TcpStream, address: &str, headers: &[(&str, String)], body: &str) -> Option<(u16, String)> {
    let (host, path) = at(address)?;
    let headers: String = headers.iter().filter(|(_, value)| !value.contains(['\r', '\n'])).map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    write!(stream, "POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{headers}\r\n{body}", body.len()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    let (header, body) = answer.split_once("\r\n\r\n")?;
    Some((header.strip_prefix("HTTP/1.1 ")?.get(..3)?.parse().ok()?, body.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loopback::{LoopbackDoor, Posted};

    /// Native-only: a file of this computer and a real connection.
    #[test]
    fn dc_uzzx8__a_door_is_found_by_the_file_and_only_on_this_computer() {
        let folder = std::env::temp_dir().join(format!("dnacalc-doors-{}", std::process::id()));
        let file = folder.join("agent-doors");
        assert!(open_at(&file).is_empty());
        let door = LoopbackDoor::open(|post, _| Ok(Posted::Answer(200, format!("{}{}", post.body, post.header("x-one").unwrap_or("none"))))).unwrap();
        let address = format!("{}/agent/a", door.origin());
        announce(&file, "http://192.0.2.1:80/agent/a").unwrap();
        announce(&file, "http://127.0.0.1:1/agent/b").unwrap();
        announce(&file, &address).unwrap();
        assert_eq!(open_at(&file), [address.as_str(), "http://127.0.0.1:1/agent/b"]);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600);
        let answer = send(knock(&address).unwrap(), &address, &[("X-One", "1".into()), ("X-Two", "2\r\nX-One: 3".into())], "{}");
        assert_eq!(answer, Some((200, "{}1".into())));
        withdraw(&file, &address);
        assert_eq!(open_at(&file), ["http://127.0.0.1:1/agent/b"]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
