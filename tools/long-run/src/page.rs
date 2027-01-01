//! DNA Calc's page over its DevTools port: what a person does with the mouse and the keys, and what the page counts.
use base64::Engine;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

/// The longest wait for one answer.
const ANSWER: Duration = Duration::from_secs(90);

pub struct Page {
    pub id: String,
    socket: WebSocket<TcpStream>,
    asked: u64,
}

fn connect(port: u16) -> Result<TcpStream, String> {
    let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|why| format!("the DevTools port: {why}"))?;
    stream.set_read_timeout(Some(ANSWER)).map_err(|why| why.to_string())?;
    stream.set_nodelay(true).map_err(|why| why.to_string())?;
    Ok(stream)
}

/// The pages of the program that show now: the id and the DevTools address of each.
pub fn list(port: u16) -> Result<Vec<(String, String)>, String> {
    let mut stream = connect(port)?;
    write!(stream, "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").map_err(|why| why.to_string())?;
    let mut answer = Vec::new();
    let mut part = [0; 16384];
    // The browser says the length and may leave the connection open.
    let body = loop {
        let text = String::from_utf8_lossy(&answer);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok())?
            });
            if length.is_some_and(|length| body.len() >= length) {
                break body.to_owned();
            }
        }
        match stream.read(&mut part).map_err(|why| why.to_string())? {
            0 => break text.split_once("\r\n\r\n").map(|(_, body)| body.to_owned()).unwrap_or_default(),
            read => answer.extend_from_slice(&part[..read]),
        }
    };
    let targets: Value = serde_json::from_str(&body).map_err(|why| format!("the list of pages: {why}"))?;
    Ok(targets.as_array().into_iter().flatten().filter(|one| one["type"] == "page")
        .filter_map(|one| Some((one["id"].as_str()?.to_owned(), one["webSocketDebuggerUrl"].as_str()?.to_owned()))).collect())
}

impl Page {
    pub fn open(port: u16, id: &str, address: &str) -> Result<Page, String> {
        let (socket, _) = tungstenite::client(address, connect(port)?).map_err(|why| format!("the page's DevTools: {why}"))?;
        let mut page = Page { id: id.to_owned(), socket, asked: 0 };
        page.ask("Performance.enable", json!({}))?;
        Ok(page)
    }

    pub fn ask(&mut self, method: &str, with: Value) -> Result<Value, String> {
        self.asked += 1;
        let id = self.asked;
        let fault = |why: tungstenite::Error| format!("{method}: {why}");
        self.socket.send(Message::text(json!({ "id": id, "method": method, "params": with }).to_string())).map_err(fault)?;
        let until = Instant::now() + ANSWER;
        while Instant::now() < until {
            let Message::Text(text) = self.socket.read().map_err(fault)? else { continue };
            let answer: Value = serde_json::from_str(&text).map_err(|why| format!("{method}: {why}"))?;
            if answer["id"] != id {
                continue;
            }
            return match answer.get("error") {
                Some(why) => Err(format!("{method}: {why}")),
                None => Ok(answer["result"].clone()),
            };
        }
        Err(format!("{method}: no answer"))
    }

    /// The value of an expression, or of the promise it gives.
    pub fn script(&mut self, expression: &str) -> Result<Value, String> {
        let answer = self.ask("Runtime.evaluate", json!({ "expression": expression, "awaitPromise": true, "returnByValue": true }))?;
        match answer.get("exceptionDetails") {
            Some(why) => Err(format!("the page's script failed: {}", why["exception"]["description"].as_str().unwrap_or("no reason"))),
            None => Ok(answer["result"]["value"].clone()),
        }
    }

    /// Waits until the expression is true, and says `what` was missing when it never was.
    pub fn until(&mut self, what: &str, condition: &str, seconds: u64) -> Result<(), String> {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            if self.script(&format!("!!({condition})"))? == true {
                return Ok(());
            }
            if Instant::now() > end {
                return Err(format!("the page never showed {what}"));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// Two frames of the page, so that what was asked is drawn.
    pub fn drawn(&mut self) -> Result<(), String> {
        let frames = "new Promise(done => { const end = setTimeout(() => done(false), 1000); requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(end); done(true); })); })";
        match self.script(frames)? == true {
            true => Ok(()),
            false => Err("the page draws no frames".into()),
        }
    }

    pub fn press_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
            let button = if kind == "mouseMoved" { "none" } else { "left" };
            self.ask("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": 1 }))?;
        }
        Ok(())
    }

    /// Presses the middle of what the selector finds first among what shows.
    pub fn press(&mut self, selector: &str) -> Result<(), String> {
        self.press_what(selector, &format!("[...document.querySelectorAll({})].find(e => e.getClientRects().length)", json!(selector)))
    }

    /// As [`Self::press`], for what an expression gives.
    pub fn press_what(&mut self, name: &str, expression: &str) -> Result<(), String> {
        let place = format!("(() => {{ const e = {expression}; if (!e) return null; const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }})()");
        self.until(name, &place, 20)?;
        let at = self.script(&place)?;
        let (Some(x), Some(y)) = (at[0].as_f64(), at[1].as_f64()) else { return Err(format!("{name} went away")) };
        self.press_at(x, y)
    }

    /// One key by its DevTools names, with `modifiers` (1 Alt, 2 Ctrl, 8 Shift).
    pub fn key(&mut self, key: &str, code: &str, number: u32, modifiers: u32) -> Result<(), String> {
        let text = match key {
            "Enter" => "\r",
            _ if key.len() == 1 && modifiers & 3 == 0 => key,
            _ => "",
        };
        let what = |kind: &str, text: &str| {
            json!({ "type": kind, "key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers, "text": text })
        };
        self.ask("Input.dispatchKeyEvent", what(if text.is_empty() { "rawKeyDown" } else { "keyDown" }, text))?;
        self.ask("Input.dispatchKeyEvent", what("keyUp", "")).map(drop)
    }

    pub fn write(&mut self, text: &str) -> Result<(), String> {
        text.chars().try_for_each(|letter| {
            let code = match letter {
                '0'..='9' => format!("Digit{letter}"),
                'a'..='z' | 'A'..='Z' => format!("Key{}", letter.to_ascii_uppercase()),
                _ => String::new(),
            };
            self.key(&letter.to_string(), &code, u32::from(letter.to_ascii_uppercase()), 0)
        })
    }

    pub fn wheel(&mut self, x: f64, y: f64, down: f64, right: f64) -> Result<(), String> {
        self.ask("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": right, "deltaY": down })).map(drop)
    }

    /// What the page holds after it has thrown away what it can.
    pub fn counts(&mut self) -> Result<Vec<(&'static str, f64)>, String> {
        self.ask("HeapProfiler.collectGarbage", json!({}))?;
        let metrics = self.ask("Performance.getMetrics", json!({}))?;
        let find = |name: &str| {
            metrics["metrics"].as_array().into_iter().flatten().find(|one| one["name"] == name).and_then(|one| one["value"].as_f64())
        };
        Ok([("JSHeapUsedSize", "js_heap_kb"), ("Nodes", "nodes"), ("JSEventListeners", "listeners"), ("Documents", "documents"), ("LayoutObjects", "layout_objects")]
            .into_iter().filter_map(|(theirs, ours)| Some((ours, find(theirs)? / if ours.ends_with("_kb") { 1024.0 } else { 1.0 }))).collect())
    }

    /// A picture of the page, a PNG file.
    pub fn picture(&mut self) -> Result<Vec<u8>, String> {
        let answer = self.ask("Page.captureScreenshot", json!({ "format": "png" }))?;
        let text = answer["data"].as_str().ok_or("no picture came")?;
        base64::engine::general_purpose::STANDARD.decode(text).map_err(|why| why.to_string())
    }
}
