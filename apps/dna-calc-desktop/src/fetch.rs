//! The desktop's fetch route for WEBSERVICE and IMAGE. `calc_func::fetch_following` holds every
//! rule (redirects, statuses, bodies); `calc_platform_desktop::http` makes the one GET and
//! `Background` runs it on a thread of its own and tells the UI thread, which hands the reply to
//! the server. There is no cross-origin restriction.
use calc_func::{FetchKind, FetchReply, FetchRequest, FetchRoute, RawResponse, fetch_following};
use calc_platform_desktop::{Background, http};
use std::{cell::Cell, fmt};

/// A route whose replies are announced to the thread that made it, by `ThreadMessage::Background`.
pub struct ThreadedFetch {
    next: Cell<u64>,
    jobs: Background<(u64, FetchKind, FetchReply)>,
}

impl fmt::Debug for ThreadedFetch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ThreadedFetch").finish_non_exhaustive()
    }
}

impl ThreadedFetch {
    /// A route whose replies are announced to the calling thread.
    pub fn new() -> Self {
        Self {
            next: Cell::new(0),
            jobs: Background::new(),
        }
    }

    /// The finished fetches, oldest first.
    pub fn take(&self) -> Vec<(u64, FetchKind, FetchReply)> {
        self.jobs.take()
    }
}

impl FetchRoute for ThreadedFetch {
    fn begin(&self, request: FetchRequest) -> u64 {
        let id = self.next.get() + 1;
        self.next.set(id);
        self.jobs.spawn(move || {
            let reply = fetch_following(request.kind, &request.url, &mut |url| {
                http::get(url).map(|r| RawResponse {
                    status: r.status,
                    location: r.location,
                    body: r.body,
                })
            });
            (id, request.kind, reply)
        });
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        rc::Rc,
        time::{Duration, Instant},
    };

    /// A local server: `/text`, `/redir` (to `/text`), `/gone` (404) and `/slow-empty` (204).
    fn serve() -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut head = [0u8; 2048];
                let read = stream.read(&mut head).unwrap_or(0);
                let head = String::from_utf8_lossy(&head[..read]).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let (status, extra, body) = match path.as_str() {
                    "/text" => ("200 OK", "", "caf\u{e9} ok"),
                    "/redir" => ("302 Found", "Location: /text\r\n", ""),
                    "/gone" => ("404 Not Found", "", "no"),
                    _ => ("204 No Content", "", ""),
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        port
    }

    fn text_of(session: &calc_host::HostSession, at: calc_value::CellKey) -> String {
        let page = calc_host::project(
            session.host(),
            &calc_host::ProjectionRequest { cells: vec![at] },
        )
        .unwrap();
        match page.cells()[0].value() {
            calc_host::ProjectedValue::Calculated { value, .. } => {
                calc_addin_host::value_json(value).to_string()
            }
            other => format!("{other:?}"),
        }
    }

    /// Native-only: a real GET over the system's HTTP to a local server, through the shared redirect rules
    /// and the workbook's async path, with no cross-origin policy in between (dc-fetch-f0tp).
    #[test]
    fn webservice_fetches_natively_and_follows_redirects() {
        let port = serve();
        let mut session = calc_host::HostSession::open(
            std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
            &calc_host::OpenPolicy::default(),
            calc_host::HostOptions::default(),
        )
        .unwrap();
        let route = Rc::new(ThreadedFetch::new());
        session.set_fetch_route(route.clone());
        // The formulas reach outside only at a level that lets the workbook's code reach outside (dc-psyfa).
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(
            calc_macro_security::MacroSecurity::Unguarded,
        ));
        let sheet = session.host().sheets()[0].id();
        let cells: Vec<_> = (1..=4)
            .map(|row| calc_value::CellKey::new(sheet, row, 2).unwrap())
            .collect();
        let urls = ["text", "redir", "gone", "nowhere-204"];
        for (cell, url) in cells.iter().zip(urls) {
            let receipt = session.dispatch(calc_host::SkinIntent::EnterCell {
                at: *cell,
                text: format!("=WEBSERVICE(\"http://127.0.0.1:{port}/{url}\")"),
            });
            assert!(receipt.accepted(), "{receipt:?}");
        }
        // Run until every cell has settled: nothing calculating, nothing awaiting a reply. WEBSERVICE
        // is volatile, so a reply can start the next round.
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut answered = 0;
        let mut quiet = 0;
        while quiet < 20 && Instant::now() < deadline {
            let mut busy = false;
            while session.has_pending_calculation() {
                session.advance_calculation();
                busy = true;
            }
            for (request, kind, reply) in route.take() {
                answered += 1;
                let token = session.host().pending_async().into_iter().find(|token| token.request == request);
                if let Some(token) = token {
                    session.complete_async(&token, reply.into_value(kind));
                }
                busy = true;
            }
            busy |= !session.host().pending_async().is_empty();
            quiet = if busy { 0 } else { quiet + 1 };
            std::thread::sleep(Duration::from_millis(10));
        }
        let shown: Vec<_> = cells.iter().map(|cell| text_of(&session, *cell)).collect();
        assert!(answered >= 4, "{answered} fetches replied: {shown:?}");
        assert_eq!(text_of(&session, cells[0]), "\"caf\u{e9} ok\"");
        assert_eq!(
            text_of(&session, cells[1]),
            "\"caf\u{e9} ok\"",
            "a 302 is followed"
        );
        assert_eq!(
            text_of(&session, cells[2]),
            "{\"error\":\"#VALUE!\"}",
            "status 404 is #VALUE!"
        );
        assert_eq!(
            text_of(&session, cells[3]),
            "\"\"",
            "status 204 is empty text"
        );
    }
}
