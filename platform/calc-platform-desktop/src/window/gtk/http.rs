//! One GET over libsoup, which WebKitGTK brings along, with the system's certificates and proxy. As `winhttp.rs`: it
//! follows no redirect, decompresses nothing and carries no rules; those are the caller's.
use soup::{gio, prelude::*};
use std::time::{Duration, Instant};

/// The time one step (a connect or a wait for data) may take, in seconds, and the whole answer's.
const STEP: u32 = 6;
const WHOLE: Duration = Duration::from_secs(8);
/// The most body bytes read.
const MOST_BODY: usize = 64 * 1024 * 1024;

/// What one GET answered: the status, the `Location` header when there is one, and the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// One GET of `url`, or `None` when no whole answer came (connection, name resolution, TLS, timeout). It blocks.
pub fn get(url: &str) -> Option<Response> {
    download(url, MOST_BODY, WHOLE)
}

/// One GET of a larger file: at most `most` bytes, all within `whole`. As [`get`] in all else.
pub fn download(url: &str, most: usize, whole: Duration) -> Option<Response> {
    if !["http://", "https://"].iter().any(|scheme| url.get(..scheme.len()).is_some_and(|at| at.eq_ignore_ascii_case(scheme))) {
        return None;
    }
    let started = Instant::now();
    let session = soup::Session::builder().timeout(STEP).user_agent("DNA Calc").build();
    session.remove_feature_by_type(soup::ContentDecoder::static_type());
    let message = soup::Message::new("GET", url).ok()?;
    message.set_flags(soup::MessageFlags::NO_REDIRECT);
    let stream = session.send(&message, gio::Cancellable::NONE).ok()?;
    let mut body = Vec::new();
    loop {
        let part = stream.read_bytes(64 * 1024, gio::Cancellable::NONE).ok()?;
        if part.is_empty() {
            break;
        }
        body.extend_from_slice(&part);
        if body.len() > most || started.elapsed() > whole {
            return None;
        }
    }
    let location = message.response_headers().and_then(|headers| headers.one("Location")).map(Into::into);
    Some(Response { status: message.status_code() as u16, location, body })
}
