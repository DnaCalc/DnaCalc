//! Loopback browser carrier for the application's native workbook Server (dc-icq4.4).
//! The URL is a per-run capability: never include request paths in diagnostics.
use crate::application_addins::{ApplicationAddins, VbaAddins, vba_path};
use crate::office_connection::OfficeConnection;
use crate::office_page::{self, OfficePage};
use base64::{Engine, engine::general_purpose::STANDARD};
use calc_addin_host::Document;
use calc_macro_security::{MacroPolicy, MacroSecurity, SERVE_MACRO_LEVEL_FLAG};
use calc_platform_desktop::assets::{self, Assets};
use dna_calc_protocol::{self as wire, Event, FromServer};
use dna_calc_worker::message::{self, AddinCommand, DesktopCommand, PageMessage};
use dna_calc_worker::server::Server;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};
use tungstenite::{Message, WebSocket, protocol::Role};

mod userforms;

const BRIDGE: &str = include_str!("../../dna-calc-preview/web/desktop-bridge.js");
/// Draws a macro's UserForm in the page and sends the person's input back (dc-3ir9d).
const USERFORM_SCRIPT: &str = include_str!("../../dna-calc-preview/web/userform.js");
/// The mark of a UserForm message on the socket, both ways.
const FORM_MARK: &str = "@form\u{2}";
const MSGBOX_HELLO: &str = "hello:vba-msgbox";
const VBA_DIALOGS_HELLO: &str = "hello:vba-dialogs";
const PAGE_HELLO: &str = "hello:vba-autofit";
static NEXT_VBA_DIALOG: AtomicU64 = AtomicU64::new(1);
const MAX_HEADER: usize = 16 * 1024;
static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);
const STACK: usize = 256 * 1024 * 1024;
const NO_DOCUMENT: Document<'static> = Document {
    workbook: "",
    active_sheet: None,
    sheets: &[],
};

#[cfg(embedded_page)]
const PAGE: &[u8] = include_bytes!(env!("CALC_PAGE_BLOCK"));
#[cfg(not(embedded_page))]
const PAGE: &[u8] = &[];

pub fn run(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let mut port = 0;
    let mut directory = None;
    let mut addins = Vec::new();
    let mut level = MacroSecurity::Off;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                port = args
                    .next()
                    .ok_or("--port needs a number")?
                    .parse::<u16>()
                    .map_err(|_| "--port needs a number from 0 to 65535")?;
            }
            "--assets" => directory = Some(args.next().ok_or("--assets needs a directory")?),
            "--addin" => addins.push(args.next().ok_or("--addin needs a file")?.clone()),
            SERVE_MACRO_LEVEL_FLAG => {
                let value = args.next().ok_or("--macro-level needs off, guarded or unguarded")?;
                level = MacroSecurity::parse(value)
                    .ok_or_else(|| format!("--macro-level {value:?}: expected off, guarded or unguarded"))?;
            }
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    ApplicationAddins::admit(&addins, level)?;
    let page = match directory {
        Some(dir) => read_page(Path::new(dir))?,
        None if !PAGE.is_empty() => Assets::parse(PAGE)?,
        None => {
            return Err(concat!(
                "this build carries no page; give --assets DIR (cargo xtask app bundle classic-preview), ",
                "or build with DNACALC_CALC_PAGE naming a packed page"
            )
            .into());
        }
    };
    let runner = Runner::bind_with_addins(page, port, addins, level)?;
    writeln!(
        out,
        "Open {} in your browser; Ctrl+C stops the server.",
        runner.url()
    )
    .map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    runner.run()
}

fn read_page(dir: &Path) -> Result<Assets, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("cannot read page directory: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_file() {
            let name = entry
                .file_name()
                .to_str()
                .ok_or("page name is not UTF-8")?
                .to_owned();
            files.push((
                name,
                std::fs::read(entry.path()).map_err(|e| e.to_string())?,
            ));
        }
    }
    Assets::parse(&assets::pack(&files))
}

/// One listener; every WebSocket relays to the one owner thread's runtime and its channels are released on disconnect.
pub struct Runner {
    listener: TcpListener,
    policy: Arc<Policy>,
}

struct Policy {
    authority: String,
    origin: String,
    prefix: String,
    page: Assets,
    office: OfficePage,
    /// Sender to the owner thread that holds the one runtime.
    owner: Mutex<mpsc::Sender<ToOwner>>,
    /// Input to a UserForm: it bypasses the owner's inbox, which a modal form's macro holds.
    forms: Mutex<mpsc::Sender<String>>,
}

impl Runner {
    pub fn bind(page: Assets, port: u16) -> Result<Self, String> {
        Self::bind_with_addins(page, port, Vec::new(), MacroSecurity::Off)
    }

    fn bind_with_addins(
        page: Assets,
        port: u16,
        paths: Vec<String>,
        level: MacroSecurity,
    ) -> Result<Self, String> {
        if page.get("index.html").is_none() {
            return Err("the page has no index.html".into());
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| e.to_string())?;
        let authority = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret)
            .map_err(|_| "the operating system could not supply a random URL")?;
        let token = secret
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let (owner, inbox) = mpsc::channel();
        let (forms, form_inputs) = mpsc::channel();
        let (ready, startup) = mpsc::sync_channel(0);
        std::thread::Builder::new()
            .name("dnacalc-runtime".into())
            .stack_size(STACK)
            .spawn(move || {
                calc_host::use_deep_stack_evaluation();
                let startup = (|| {
                    let runtime = calc_host::automation::HostRuntime::new();
                    // The add-ins load before the first workbook.
                    runtime.set_regional_options(&dna_calc_worker::workbook::host_options());
                    runtime.set_scheduled_macro_clock(calc_host_vba::files::native_vba_clock());
                    let addins = ApplicationAddins::load(&paths, level, &NO_DOCUMENT)?;
                    let mut vba = VbaAddins::default();
                    for path in paths.iter().filter(|path| vba_path(path)) {
                        vba.load(path, &calc_host_vba::Placement::new_book_in(&runtime), level, addins.functions(), false, crate::session::MAX_VBA_STEPS)?;
                    }
                    let office = OfficePage::new(&addins.office.loaded)?;
                    Ok::<_, String>((runtime, addins, vba, office))
                })();
                match startup {
                    Ok((runtime, addins, vba, office)) => {
                        if ready.send(Ok(office)).is_ok() {
                            Owner::run(inbox, runtime, addins, vba, level, form_inputs);
                        }
                    }
                    Err(reason) => {
                        let _ = ready.send(Err(reason));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let office = startup.recv().map_err(|_| "the workbook owner did not start")??;
        Ok(Self {
            listener,
            policy: Arc::new(Policy {
                origin: format!("http://{authority}"),
                authority,
                prefix: format!("/{token}/"),
                page,
                office,
                owner: Mutex::new(owner),
                forms: Mutex::new(forms),
            }),
        })
    }

    /// The per-run browser capability. The caller displays it to the local user only.
    pub fn url(&self) -> String {
        format!("{}{}", self.policy.origin, self.policy.prefix)
    }

    pub fn run(self) -> Result<(), String> {
        for stream in self.listener.incoming() {
            let stream = stream.map_err(|e| e.to_string())?;
            let policy = self.policy.clone();
            std::thread::Builder::new()
                .name("dnacalc-browser".into())
                .stack_size(STACK)
                .spawn(move || {
                    // A disconnected or malformed client affects only its own session.
                    let _ = connection(stream, &policy);
                })
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

fn response(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    body: &[u8],
    policy: &Policy,
) -> std::io::Result<()> {
    let csp = format!(
        concat!(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; ",
            "img-src 'self' data:; connect-src 'self' ws://{}/; worker-src 'self'; ",
            "object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        ),
        policy.authority
    );
    write_response(stream, status, kind, body, &csp, "same-origin")
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    body: &[u8],
    csp: &str,
    resource_policy: &str,
) -> std::io::Result<()> {
    let cors = if resource_policy == "cross-origin" {
        "Access-Control-Allow-Origin: null\r\n"
    } else {
        ""
    };
    write!(
        stream,
        concat!(
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n",
            "Connection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n",
            "X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: {resource_policy}\r\n",
            "Content-Security-Policy: {csp}\r\n{cors}\r\n"
        ),
        status = status,
        kind = kind,
        length = body.len(),
        resource_policy = resource_policy,
        csp = csp,
        cors = cors
    )?;
    stream.write_all(body)
}

fn connection(mut stream: TcpStream, policy: &Policy) -> Result<(), String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    stream.set_nodelay(true).map_err(|e| e.to_string())?;
    // Read only the HTTP header: the WebSocket decoder must see all subsequent frame bytes.
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") && header.len() < MAX_HEADER {
        let mut byte = [0];
        stream
            .read_exact(&mut byte)
            .map_err(|_| "incomplete HTTP header")?;
        header.push(byte[0]);
    }
    let mut slots = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut slots);
    let complete = request
        .parse(&header)
        .is_ok_and(|status| status.is_complete());
    let get = |name: &str| {
        let mut values = request
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name));
        let value = values
            .next()
            .and_then(|h| std::str::from_utf8(h.value).ok());
        if values.next().is_some() { None } else { value }
    };
    let path = request.path.unwrap_or("");
    let local_get = complete && request.method == Some("GET")
        && request.version == Some(1) && get("host") == Some(policy.authority.as_str());
    if local_get && path.starts_with(office_page::PATH)
        && let Some(asset) = policy.office.asset(path, &policy.origin)
    {
        return write_response(&mut stream, "200 OK", asset.kind, &asset.body, &asset.policy, "cross-origin")
            .map_err(|error| error.to_string());
    }
    let name = path.strip_prefix(&policy.prefix);
    let origin_count = request
        .headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("origin"))
        .count();
    let allowed = local_get
        && name.is_some()
        && (origin_count == 0 || get("origin") == Some(policy.origin.as_str()))
        && !matches!(get("sec-fetch-site"), Some("cross-site"));
    if !allowed {
        return response(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            b"Forbidden",
            policy,
        )
        .map_err(|e| e.to_string());
    }
    let name = name.unwrap().split('?').next().unwrap_or("");
    if name == "socket" {
        if get("origin") != Some(policy.origin.as_str()) {
            return response(
                &mut stream,
                "403 Forbidden",
                "text/plain",
                b"Forbidden",
                policy,
            )
            .map_err(|e| e.to_string());
        }
        let mut upgrade = tungstenite::http::Request::builder()
            .method("GET")
            .uri(path);
        for h in request.headers.iter() {
            upgrade = upgrade.header(h.name, h.value);
        }
        let upgrade = upgrade.body(()).map_err(|_| "invalid WebSocket header")?;
        let Ok(accepted) = tungstenite::handshake::server::create_response(&upgrade) else {
            return response(
                &mut stream,
                "400 Bad Request",
                "text/plain",
                b"Invalid WebSocket handshake",
                policy,
            )
            .map_err(|e| e.to_string());
        };
        tungstenite::handshake::server::write_response(&mut stream, &accepted)
            .map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_millis(2)))
            .map_err(|e| e.to_string())?;
        // Workbook bytes have the application's own admission rules; the carrier must not
        // impose a smaller file limit merely because base64 expands a WebSocket frame.
        let config = tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let socket = WebSocket::from_raw_socket(stream, Role::Server, Some(config));
        return worker(socket, policy);
    }
    let name = if name.is_empty() { "index.html" } else { name };
    let injected;
    let body =
        if name == "desktop-bridge.js" {
            BRIDGE.as_bytes()
        } else if name == "userform.js" {
            USERFORM_SCRIPT.as_bytes()
        } else if name == "office-addins.json" {
            &policy.office.index
        } else if name == "office-host.js" && policy.office.has_frames() {
            office_page::HOST_SCRIPT.as_bytes()
        } else if name == "office-host.css" && policy.office.has_frames() {
            office_page::HOST_STYLE.as_bytes()
        } else if let Some(body) = policy.page.get(name) {
            if name == "index.html" {
                let html = std::str::from_utf8(body).map_err(|_| "index.html is not UTF-8")?;
                let office = if policy.office.has_frames() {
                    "<link rel=\"stylesheet\" href=\"office-host.css\">\n<script src=\"office-host.js\"></script>\n"
                } else {
                    ""
                };
                let bridge = format!(concat!(
                    "<script src=\"desktop-bridge.js\" data-dnacalc-socket=\"socket\"></script>\n",
                    "<script src=\"userform.js\"></script>\n",
                    "{office}<script type=\"module\""
                ), office = office);
                injected = html.replacen("<script type=\"module\"", &bridge, 1);
                injected.as_bytes()
            } else {
                body
            }
        } else {
            return response(
                &mut stream,
                "404 Not Found",
                "text/plain",
                b"Not found",
                policy,
            )
            .map_err(|e| e.to_string());
        };
    response(
        &mut stream,
        "200 OK",
        assets::content_type(name),
        body,
        policy,
    )
    .map_err(|e| e.to_string())
}

fn post(
    socket: &mut WebSocket<TcpStream>,
    channel: u32,
    text: &str,
    bytes: Option<&[u8]>,
) -> Result<(), String> {
    let prefix = if channel == 0 {
        String::new()
    } else {
        format!("@{channel}\u{2}")
    };
    let message = match bytes {
        Some(bytes) => format!("{prefix}{text}\u{1}{}", STANDARD.encode(bytes)),
        None => format!("{prefix}{text}"),
    };
    socket
        .send(Message::Text(message.into()))
        .map_err(|_| "browser socket disconnected".into())
}

type Packets = Vec<(String, Option<Vec<u8>>)>;

fn server_packets(server: &mut Server, out: &mut Packets) -> Result<(), String> {
    for event in server.take_events() {
        match event {
            Event::Tiles(batch) => out.push((wire::TILE_TAG.to_owned(), Some(wire::encode_tiles(&batch)?))),
            event => out.push((wire::encode(&FromServer::Event(event)), None)),
        }
    }
    Ok(())
}

enum Entry {
    Legacy(Server),
    /// A skin channel and the runtime workbook it is attached to.
    Skin(calc_skin_host::WireSession, u64),
    Office(OfficeConnection),
}

impl Entry {
    fn workbook_incarnation(&self, runtime: &calc_host::automation::HostRuntime) -> Option<calc_skin::WorkbookId> {
        match self {
            Self::Legacy(server) => Some(server.book().host().skin_stamp().workbook),
            Self::Skin(_, book) => Some(runtime.session_of(*book)?.borrow().host().skin_stamp().workbook),
            Self::Office(_) => None,
        }
    }

    fn with_workbook<R>(
        &mut self,
        runtime: &Rc<calc_host::automation::HostRuntime>,
        call: impl FnOnce(&Rc<calc_host::automation::HostRuntime>, &mut calc_host::HostSession) -> R,
    ) -> Option<R> {
        match self {
            Self::Legacy(server) => {
                let runtime = server.runtime().clone();
                Some(server.book_mut().with_automation_session(|session| call(&runtime, session)))
            }
            Self::Skin(skin, _) => Some(skin.host().with_session(
                calc_skin::SelectionCause::Macro { procedure: "Office.js".into() },
                |session| call(runtime, session),
            )),
            Self::Office(_) => None,
        }
    }

    fn workbook_posts(&mut self, posts: &mut Packets) -> Result<(), String> {
        match self {
            Self::Legacy(server) => server_packets(server, posts),
            Self::Skin(skin, _) => {
                posts.extend(skin.drain_packets());
                Ok(())
            }
            Self::Office(_) => Ok(()),
        }
    }
}

#[derive(serde::Deserialize)]
struct OfficeOpen {
    workbook: u32,
    addin: String,
}

/// What an owner-thread step sends back to a connection thread.
enum Out {
    Post(u32, String, Option<Vec<u8>>),
    /// A UserForm message for the page (userform.js).
    Form(String),
    /// Nothing to send: whether the connection still listens.
    Probe,
    VbaDialog { event: Box<Event>, pending: PendingDialog },
    Fail(String),
}

// The workbook owns the running VBA invocation and the connection owns its pending answer.
struct PendingDialog {
    channel: u32,
    epoch: u64,
    id: u64,
    answer: BrowserAnswer,
}

enum BrowserAnswer {
    MsgBox { buttons: Vec<i32>, send: mpsc::Sender<i32> },
    InputBox(mpsc::Sender<String>),
    Print(mpsc::Sender<Result<(), String>>),
    AutoFit(mpsc::Sender<Result<Vec<(u32, u64)>, String>>),
}

fn next_vba_dialog() -> Option<u64> {
    NEXT_VBA_DIALOG
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .ok()
}

fn msgbox_handler(channel: u32, epoch: u64, out: mpsc::Sender<Out>) -> Arc<calc_host_vba::MsgBoxHandler> {
    Arc::new(move |prompt, buttons, default_button| {
        let id = next_vba_dialog()?;
        let (answer, replies) = mpsc::channel();
        out.send(Out::VbaDialog {
            event: Box::new(Event::VbaMsgBox(wire::VbaMsgBox {
                id,
                prompt: prompt.into(),
                buttons: buttons.to_vec(),
                default_button,
            })),
            pending: PendingDialog {
                channel,
                epoch,
                id,
                answer: BrowserAnswer::MsgBox { buttons: buttons.to_vec(), send: answer },
            },
        })
        .ok()?;
        replies.recv().ok()
    })
}

fn inputbox_handler(channel: u32, epoch: u64, out: mpsc::Sender<Out>) -> Arc<calc_host_vba::InputBoxHandler> {
    Arc::new(move |prompt, default_text| {
        let id = next_vba_dialog()?;
        let (answer, replies) = mpsc::channel();
        out.send(Out::VbaDialog {
            event: Box::new(Event::VbaInputBox(wire::VbaInputBox {
                id,
                prompt: prompt.into(),
                default_text: default_text.into(),
            })),
            pending: PendingDialog { channel, epoch, id, answer: BrowserAnswer::InputBox(answer) },
        }).ok()?;
        replies.recv().ok()
    })
}

fn present_print(
    channel: u32,
    epoch: u64,
    out: &mpsc::Sender<Out>,
    make_job: impl FnOnce(u64) -> wire::VbaPrint,
) -> Result<(), String> {
    let id = next_vba_dialog().ok_or("The VBA dialog identity budget was exhausted")?;
    let (answer, replies) = mpsc::channel();
    out.send(Out::VbaDialog {
        event: Box::new(Event::VbaPrint(Box::new(make_job(id)))),
        pending: PendingDialog { channel, epoch, id, answer: BrowserAnswer::Print(answer) },
    }).map_err(|_| "The browser disconnected while printing")?;
    replies.recv().map_err(|_| "The browser disconnected while printing")?
}

fn measure_autofit(
    channel: u32,
    epoch: u64,
    out: &mpsc::Sender<Out>,
    rows: bool,
    cells: Vec<wire::Cell>,
) -> Result<Vec<(u32, u64)>, String> {
    let id = next_vba_dialog().ok_or("The VBA dialog identity budget was exhausted")?;
    let (answer, replies) = mpsc::channel();
    out.send(Out::VbaDialog {
        event: Box::new(Event::VbaAutoFit(wire::VbaAutoFit { id, rows, cells })),
        pending: PendingDialog { channel, epoch, id, answer: BrowserAnswer::AutoFit(answer) },
    }).map_err(|_| "The browser disconnected while fitting contents")?;
    replies.recv_timeout(Duration::from_secs(10))
        .map_err(|_| "The browser did not return text measurements")?
}

fn supports_vba_dialogs(hello: &str) -> bool {
    matches!(hello, MSGBOX_HELLO | VBA_DIALOGS_HELLO | PAGE_HELLO)
}

fn channel_message(text: &str) -> Result<(u32, &str), String> {
    match text.strip_prefix('@') {
        Some(text) => {
            let (channel, text) = text.split_once('\u{2}').ok_or("invalid channel")?;
            Ok((channel.parse::<u32>().map_err(|_| "invalid channel")?, text))
        }
        None => Ok((0, text)),
    }
}

/// What a connection thread sends to the owner thread.
enum ToOwner {
    Join(u64, mpsc::Sender<Out>),
    Text(u64, String, Option<u64>),
    Leave(u64),
    #[cfg(test)]
    Books(mpsc::Sender<Vec<(u64, bool)>>),
    #[cfg(test)]
    StatusBar(String),
}

struct Conn {
    out: mpsc::Sender<Out>,
    channels: BTreeMap<u32, Entry>,
    /// Open workbooks a channel has put aside while presenting an installed add-in.
    parked: BTreeMap<u32, Vec<Server>>,
}

/// The one runtime of this `serve` process. `HostRuntime` is not `Send`, so it lives on one owner thread;
/// connection threads own only their sockets and exchange text frames and packets with it by channel
/// (HOST_LAYERS 4.9). Each skin channel is its own workbook in that runtime: tabs stay isolated (5.7).
struct Owner {
    runtime: Rc<calc_host::automation::HostRuntime>,
    conns: BTreeMap<u64, Conn>,
    addins: ApplicationAddins,
    vba: VbaAddins,
    level: MacroSecurity,
    /// The workbook channel the person last acted in: Excel's active workbook, where an add-in's
    /// macros write (dc-gn3uh).
    active: Option<(u64, u32)>,
    /// The channel whose sheets the add-ins' C API was last given.
    bound: Option<(u64, u32)>,
    /// The page that draws a macro's UserForms.
    forms: Rc<userforms::BrowserForms>,
}

impl Owner {
    fn run(
        rx: mpsc::Receiver<ToOwner>,
        runtime: Rc<calc_host::automation::HostRuntime>,
        addins: ApplicationAddins,
        vba: VbaAddins,
        level: MacroSecurity,
        form_inputs: mpsc::Receiver<String>,
    ) {
        let forms = userforms::BrowserForms::new(form_inputs);
        calc_host_vba::userforms::set_form_presenter(Some(Rc::new(userforms::Presenter(forms.clone()))));
        // The page worker samples its owner's clock on open and Calculate Now. Install the runner's
        // existing UTC clock on this thread, before constructing any channel's Server.
        dna_calc_worker::workbook::set_native_clock(|| Some(crate::session::clock_now()));
        let mut owner = Owner {
            runtime,
            conns: BTreeMap::new(),
            addins,
            vba,
            level,
            active: None,
            bound: None,
            forms,
        };
        let mut last_tick = std::time::Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(2)) {
                Ok(message) => owner.handle(message),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            // A modeless form takes the person's input while no macro runs.
            if let Err(reason) = calc_host_vba::userforms::pump_modeless() {
                log_form_failure(&reason);
            }
            let elapsed = last_tick.elapsed();
            if elapsed >= Duration::from_millis(2) {
                last_tick = std::time::Instant::now();
                owner.tick(elapsed);
            }
        }
    }

    fn handle(&mut self, message: ToOwner) {
        match message {
            ToOwner::Join(id, out) => {
                self.conns.insert(id, Conn { out, channels: BTreeMap::new(), parked: BTreeMap::new() });
            }
            ToOwner::Leave(id) => {
                if let Some(conn) = self.conns.remove(&id) {
                    for entry in conn.channels.into_values() {
                        self.release(entry);
                    }
                    for server in conn.parked.into_values().flatten() {
                        self.runtime.detach_workbook(server.workbook_id());
                    }
                }
            }
            ToOwner::Text(id, text, modal_epoch) => {
                if let Err(reason) = self.text(id, &text, modal_epoch)
                    && let Some(conn) = self.conns.get(&id)
                {
                    let _ = conn.out.send(Out::Fail(reason));
                }
            }
            #[cfg(test)]
            ToOwner::StatusBar(text) => {
                use calc_host::automation::{Actor, AppCommand};
                self.runtime.execute_app(Actor::Face, AppCommand::SetStatusBar(Some(text))).unwrap();
            }
            #[cfg(test)]
            ToOwner::Books(reply) => {
                let mut books = Vec::new();
                for conn in self.conns.values() {
                    for entry in conn.channels.values() {
                        if let Entry::Skin(_, book) = entry {
                            books.push((*book, self.runtime.session_of(*book).is_some()));
                        }
                    }
                }
                let _ = reply.send(books);
            }
        }
    }

    fn release(&self, entry: Entry) {
        match entry {
            Entry::Skin(_, book) => self.runtime.detach_workbook(book),
            Entry::Legacy(server) if !server.attached_addin() => self.runtime.detach_workbook(server.workbook_id()),
            Entry::Legacy(_) | Entry::Office(_) => {}
        }
    }

    fn sync_presented_addins(&mut self) {
        if self.vba.is_empty() && self.conns.values().all(|conn| conn.parked.is_empty()) {
            return;
        }
        let active = self.runtime.active_workbook();
        for (&id, conn) in &mut self.conns {
            for (&channel, entry) in &mut conn.channels {
                let Entry::Legacy(server) = entry else { continue };
                let previously_shown = server.workbook_id();
                let focused = self.active == Some((id, channel));
                let keep_attached = if focused {
                    active == Some(previously_shown)
                } else {
                    !self.runtime.is_addin(previously_shown)
                        && self.runtime.session_of(previously_shown).is_some()
                };
                if server.attached_addin() && keep_attached {
                    continue;
                }
                if let Some(parked) = conn.parked.get_mut(&channel) {
                    let selected = if focused {
                        parked.iter().position(|book| Some(book.workbook_id()) == active)
                    } else {
                        None
                    };
                    let restore = if server.attached_addin() {
                        selected.or_else(|| parked.len().checked_sub(1))
                    } else {
                        selected
                    };
                    if let Some(index) = restore {
                        server.retire_presentation();
                        let outgoing = std::mem::replace(server, parked.remove(index));
                        if !outgoing.attached_addin() {
                            parked.push(outgoing);
                        }
                    }
                }
                if focused
                    && let Some(workbook) = active
                    && let Some((project, level)) = self.vba.editing_project(workbook)
                    && let Some(session) = self.runtime.session_of(workbook)
                {
                    let view = server.present_addin(workbook, session, project, level);
                    server.retire_presentation();
                    conn.parked.entry(channel).or_default().push(std::mem::replace(server, view));
                }
                if server.workbook_id() != previously_shown {
                    self.bound = None;
                    let event = server.workbook_presented();
                    let _ = conn.out.send(Out::Post(channel, wire::encode(&FromServer::Event(event)), None));
                }
            }
            conn.parked.retain(|_, books| !books.is_empty());
        }
    }

    fn open_skin(&mut self) -> Result<Entry, String> {
        // As the old page's channels and the program's Classic: en-US regional settings, and the
        // runner's clock for NOW and TODAY (dc-56dmz).
        let (skin, book) = calc_skin_host::WireSession::open_blank_in_with(
            self.runtime.clone(),
            dna_calc_worker::workbook::host_options(),
        )
        .map_err(|err| format!("{err:?}"))?;
        skin.host().set_wall_clock(|| Some(crate::session::clock_now()));
        let functions = self.vba.functions(self.addins.functions())?;
        if functions.names().next().is_some() {
            skin.host().set_external_functions(functions)?;
        }
        if let Some(rtd) = self.addins.rtd_connector() {
            skin.host().set_rtd_connector(rtd);
        }
        Ok(Entry::Skin(skin, book))
    }

    fn text(&mut self, id: u64, text: &str, modal_epoch: Option<u64>) -> Result<(), String> {
        let (channel, text) = channel_message(text)?;
        let measure = self.conns.get(&id).and_then(|conn| conn.channels.get(&channel))
            .and_then(|entry| match entry {
                Entry::Legacy(server) => server.autofit_measurement(),
                _ => None,
            });
        if let Some(measure) = measure {
            calc_host::automation::with_autofit_measurement(
                &measure, || self.channel_text(id, channel, text, modal_epoch),
            )
        } else {
            self.channel_text(id, channel, text, modal_epoch)
        }
    }

    fn channel_text(&mut self, id: u64, channel: u32, text: &str, modal_epoch: Option<u64>) -> Result<(), String> {
        if matches!(self.conns.get(&id).and_then(|conn| conn.channels.get(&channel)), Some(Entry::Office(_))) {
            return self.office_text(id, channel, text);
        }
        if let Some(payload) = text.strip_prefix("hello:office:") {
            let result = self.open_office(id, channel, payload);
            let reply = match result {
                Ok(()) => serde_json::json!({"OfficeOpened": true}).to_string(),
                Err(message) => serde_json::to_string(&calc_office_js::wire::FromServer::Failed {
                    id: None,
                    message,
                }).expect("Office replies serialize"),
            };
            self.send(id, channel, vec![(reply, None)]);
            return Ok(());
        }
        let mut posts = Packets::new();
        let mut replaced = None;
        if text == calc_skin_host::SKIN_HANDSHAKE {
            let skin = self.open_skin()?;
            replaced = self.conns.get_mut(&id).and_then(|c| c.channels.insert(channel, skin));
        } else if text == "hello" || supports_vba_dialogs(text) {
            let mut server = Server::new_in_runtime(self.runtime.clone());
            if let (Some(epoch), Some(conn)) = (modal_epoch, self.conns.get(&id)) {
                server.set_msgbox_handler(msgbox_handler(channel, epoch, conn.out.clone()));
                if matches!(text, VBA_DIALOGS_HELLO | PAGE_HELLO) {
                    server.set_inputbox_handler(inputbox_handler(channel, epoch, conn.out.clone()));
                    let out = conn.out.clone();
                    server.set_print_output(move |document, preview| {
                        present_print(channel, epoch, &out, |id| wire::VbaPrint { id, document, preview })
                    });
                }
                if text == PAGE_HELLO {
                    let out = conn.out.clone();
                    server.set_autofit_measurement(move |rows, cells| {
                        measure_autofit(channel, epoch, &out, rows, cells)
                    });
                }
            }
            server.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
            let policy = if self.addins.native_enabled() || !self.addins.office.loaded.is_empty() {
                MacroPolicy::pinned_for_serve(self.level)
            } else {
                MacroPolicy::stored(self.level)
            };
            server.set_macro_policy(policy);
            let functions = self.vba.functions(self.addins.functions())?;
            if functions.names().next().is_some() {
                server.set_user_functions(functions);
            }
            if !self.vba.is_empty() {
                server.focus_for_addins(crate::session::MAX_VBA_STEPS)?;
                self.active = Some((id, channel));
            }
            if let Some(rtd) = self.addins.rtd_connector() {
                server.set_rtd_connector(rtd);
            }
            replaced = self.conns.get_mut(&id).and_then(|c| c.channels.insert(channel, Entry::Legacy(server)));
            posts.push((wire::encode(&FromServer::Started), None));
        } else if text == "bye" {
            replaced = self.conns.get_mut(&id).and_then(|c| c.channels.remove(&channel));
        } else {
            let (control, bytes) = match text.split_once('\u{1}') {
                Some((text, bytes)) => (
                    text,
                    Some(STANDARD.decode(bytes).map_err(|_| "invalid binary frame")?),
                ),
                None => (text, None),
            };
            let is_skin = matches!(self.conns.get(&id).and_then(|c| c.channels.get(&channel)), Some(Entry::Skin(..)));
            if !is_skin && calc_skin_host::is_skin_control(control) {
                let skin = self.open_skin()?;
                replaced = self.conns.get_mut(&id).and_then(|c| c.channels.insert(channel, skin));
            }
            let connection = self.conns.get_mut(&id);
            let outlet = connection.as_ref().map(|conn| conn.out.clone());
            match connection.and_then(|conn| conn.channels.get_mut(&channel)) {
                Some(Entry::Skin(skin, _)) => {
                    self.active = Some((id, channel));
                    if let Some(outlet) = outlet {
                        self.forms.set_outlet(outlet);
                    }
                    posts.extend(skin.handle_text(control, bytes));
                }
                Some(Entry::Legacy(server)) => {
                    let message = PageMessage::decode(control, bytes);
                    if message.as_ref().is_ok_and(PageMessage::reports_window_visible_range) {
                        let (reply, bytes) = message::answer(server, message);
                        self.send(id, channel, vec![(reply, bytes)]);
                        return Ok(());
                    }
                    self.active = Some((id, channel));
                    if let Some(outlet) = outlet {
                        self.forms.set_outlet(outlet);
                    }
                    if let Ok(page) = &message
                        && let Some(DesktopCommand::Addin(command)) = page.desktop_command(false)
                    {
                        let reply = page.addins(self.addin_command(id, channel, command));
                        self.send(id, channel, vec![(reply, None)]);
                        self.sync_presented_addins();
                        return Ok(());
                    }
                    if !self.vba.is_empty() {
                        server.focus_for_addins(crate::session::MAX_VBA_STEPS)?;
                    }
                    let workbook = server.workbook_id();
                    let (reply, bytes) = message::answer(server, message);
                    if !self.vba.is_empty() && server.workbook_id() != workbook {
                        server.focus_for_addins(crate::session::MAX_VBA_STEPS)?;
                    }
                    server_packets(server, &mut posts)?;
                    posts.push((reply, bytes));
                }
                Some(Entry::Office(_)) | None => {}
            }
        }
        if let Some(entry) = replaced {
            self.release(entry);
            if let Some(parked) = self.conns.get_mut(&id).and_then(|conn| conn.parked.remove(&channel)) {
                for server in parked {
                    self.runtime.detach_workbook(server.workbook_id());
                }
            }
        }
        self.send(id, channel, posts);
        self.sync_presented_addins();
        Ok(())
    }

    fn addin_command(
        &mut self,
        id: u64,
        channel: u32,
        command: AddinCommand<'_>,
    ) -> Result<wire::AddinList, String> {
        let answers = match self.conns.get(&id).and_then(|conn| conn.channels.get(&channel)) {
            Some(Entry::Legacy(server)) => server.addin_dialogs(),
            _ => Default::default(),
        };
        answers.capture(|| self.update_addins(id, channel, command)).0
    }

    fn update_addins(
        &mut self,
        id: u64,
        channel: u32,
        command: AddinCommand<'_>,
    ) -> Result<wire::AddinList, String> {
        match command {
            AddinCommand::List => {
                if !self.vba.is_empty() {
                    self.focus_addin_workbook(id, channel)?;
                }
            }
            AddinCommand::Choose => return Err("Enter the add-in's path on the server".into()),
            AddinCommand::LoadVba(path, level) => {
                if !vba_path(path) {
                    return Err("Choose an Excel VBA add-in (.xla or .xlam)".into());
                }
                self.load_vba_addin(id, channel, path, level)?;
            }
            AddinCommand::Load(path) if vba_path(path) => {
                self.load_vba_addin(id, channel, path, self.level)?;
            }
            AddinCommand::Load(path) => {
                self.addins.load_native(Path::new(path), &NO_DOCUMENT)
                    .map_err(|why| self.addins.native_load_note().unwrap_or(why))?;
                if let Err(why) = self.publish_addin_functions() {
                    self.addins.unload_native(Path::new(path))?;
                    return Err(why);
                }
            }
            AddinCommand::RibbonAction(path, control, action) => {
                self.focus_addin_workbook(id, channel)?;
                let in_table = match self.conns.get(&id).and_then(|conn| conn.channels.get(&channel)) {
                    Some(Entry::Legacy(server)) => {
                        let session = server.book().session();
                        session.active_chart().is_none() && session.selection().active.is_some_and(|at| {
                            session.host().model().definitions().tables().iter().any(|table| table.area.contains(at))
                        })
                    }
                    _ => false,
                };
                if let Err(why) = self.vba.ribbon_action(path, control, action, in_table) {
                    self.post_addin_workbook_changes();
                    return Err(why);
                }
            }
            AddinCommand::LegacyMenuAction(token, opening) => {
                self.focus_addin_workbook(id, channel)?;
                if let Err(why) = self.runtime.press_command_bar_button(token, opening) {
                    self.post_addin_workbook_changes();
                    return Err(why.description());
                }
            }
            AddinCommand::DismissCommandBarPopup(token) => self.runtime.dismiss_command_bar_popup(token),
            AddinCommand::Unload(path) if vba_path(path) => {
                self.focus_addin_workbook(id, channel)?;
                self.vba.unload(path)?;
                self.publish_addin_functions()?;
            }
            AddinCommand::Unload(path) => {
                let result = self.addins.unload_native(Path::new(path));
                // A close routine can report an error after its registrations were removed.
                self.publish_addin_functions()?;
                result?;
            }
        }
        let mut list = self.addins.list();
        list.vba_levels.push(MacroSecurity::Guarded);
        if self.level == MacroSecurity::Unguarded {
            list.vba_levels.push(MacroSecurity::Unguarded);
        }
        self.vba.describe(&mut list);
        list.command_bar_popup = self.runtime.command_bar_popup().map(crate::addin_ribbon::command_bar_popup);
        if let Some(tab) = crate::addin_ribbon::command_bars(&self.runtime) {
            crate::application_addins::merge_ribbon_tab(&mut list.ribbon, tab);
        }
        self.post_addin_workbook_changes();
        Ok(list)
    }

    fn focus_addin_workbook(&mut self, id: u64, channel: u32) -> Result<(), String> {
        let Some(Entry::Legacy(server)) = self.conns.get_mut(&id)
            .and_then(|conn| conn.channels.get_mut(&channel))
        else {
            return Err("Open a workbook before using the add-in panel".into());
        };
        server.focus_for_addins(crate::session::MAX_VBA_STEPS)
    }

    fn load_vba_addin(
        &mut self,
        id: u64,
        channel: u32,
        path: &str,
        level: MacroSecurity,
    ) -> Result<(), String> {
        if level == MacroSecurity::Unguarded && self.level != MacroSecurity::Unguarded {
            return Err("Start dnacalc serve with --macro-level unguarded to allow an Unguarded add-in".into());
        }
        self.focus_addin_workbook(id, channel)?;
        self.vba.load(
            path, &calc_host_vba::Placement::new_book_in(&self.runtime), level, self.addins.functions(), true, crate::session::MAX_VBA_STEPS,
        )?;
        self.publish_addin_functions()
    }

    fn publish_addin_functions(&mut self) -> Result<(), String> {
        let functions = self.vba.functions(self.addins.functions())?;
        let rtd = self.addins.rtd_connector();
        for connection in self.conns.values_mut() {
            for server in connection.parked.values_mut().flatten() {
                server.set_user_functions(functions.clone());
                if let Some(rtd) = &rtd {
                    server.set_rtd_connector(rtd.clone());
                }
            }
            for entry in connection.channels.values_mut() {
                match entry {
                    Entry::Legacy(server) => {
                        server.set_user_functions(functions.clone());
                        if let Some(rtd) = &rtd {
                            server.set_rtd_connector(rtd.clone());
                        }
                    }
                    Entry::Skin(skin, _) => {
                        skin.host().set_external_functions(functions.clone())?;
                        if let Some(rtd) = &rtd {
                            skin.host().set_rtd_connector(rtd.clone());
                        }
                    }
                    Entry::Office(_) => continue,
                }
            }
        }
        self.post_addin_workbook_changes();
        Ok(())
    }

    fn post_addin_workbook_changes(&mut self) {
        for connection in self.conns.values_mut() {
            for (&channel, entry) in &mut connection.channels {
                let mut posts = Packets::new();
                if let Err(reason) = entry.workbook_posts(&mut posts) {
                    let _ = connection.out.send(Out::Fail(reason));
                    continue;
                }
                for (control, bytes) in posts {
                    let _ = connection.out.send(Out::Post(channel, control, bytes));
                }
            }
        }
    }

    fn open_office(&mut self, id: u64, channel: u32, payload: &str) -> Result<(), String> {
        let open: OfficeOpen = serde_json::from_str(payload).map_err(|error| error.to_string())?;
        if self.level == MacroSecurity::Off || !self.addins.office.holds_manifest(&open.addin) {
            return Err("The Office add-in is not loaded".into());
        }
        let conn = self.conns.get_mut(&id).ok_or("The page connection closed")?;
        if conn.channels.contains_key(&channel) {
            return Err("The channel is in use".into());
        }
        let office = conn.channels.get_mut(&open.workbook)
            .and_then(|entry| entry.with_workbook(&self.runtime, |runtime, session| {
                OfficeConnection::new(open.workbook, runtime, session, self.level)
            }))
            .ok_or("The page has no workbook on that channel")?;
        conn.channels.insert(channel, Entry::Office(office));
        Ok(())
    }

    fn office_text(&mut self, id: u64, channel: u32, text: &str) -> Result<(), String> {
        let conn = self.conns.get_mut(&id).ok_or("The page connection closed")?;
        let Some(Entry::Office(office)) = conn.channels.remove(&channel) else {
            return Err("The Office connection closed".into());
        };
        if text == "bye" {
            if let Some(parent) = conn.channels.get_mut(&office.parent) {
                parent.with_workbook(&self.runtime, |_, session| office.detach(session));
            }
            return Ok(());
        }
        let parent = office.parent;
        let mut posts = Packets::new();
        let reply = if let Some(entry) = conn.channels.get_mut(&parent) {
            let reply = entry.with_workbook(&self.runtime, |_, session| office.answer(text, Some(session)));
            entry.workbook_posts(&mut posts)?;
            reply.unwrap_or_else(|| office.answer(text, None))
        } else {
            office.answer(text, None)
        };
        conn.channels.insert(channel, Entry::Office(office));
        self.send(id, channel, vec![(reply, None)]);
        self.send(id, parent, posts);
        Ok(())
    }

    fn send(&self, id: u64, channel: u32, posts: Packets) {
        if let Some(conn) = self.conns.get(&id) {
            for (control, bytes) in posts {
                let _ = conn.out.send(Out::Post(channel, control, bytes));
            }
        }
    }

    /// The native add-ins' asynchronous returns and RTD updates reach every workbook of this
    /// process: each takes the returns it is waiting for and the topics it reads (a workbook
    /// that does not hold a topic's lease ignores it), then calculates on its own tick.
    fn deliver_addin_results(&mut self) {
        let evaluating = self.conns.values().flat_map(|conn| conn.channels.values()).any(|entry| match entry {
            Entry::Legacy(server) => server.has_pending_calculation(),
            Entry::Skin(skin, _) => skin.host().has_pending_calculation(),
            Entry::Office(_) => false,
        });
        let polled = self.addins.poll(evaluating);
        if polled.is_empty() {
            return;
        }
        let failed = |value: Result<calc_host::value::CalcValue, String>| {
            value.unwrap_or_else(|_| calc_host::value::CalcValue::error(calc_host::value::WorksheetErrorCode::Value))
        };
        for conn in self.conns.values_mut() {
            for (&channel, entry) in &mut conn.channels {
                let mut posts = Packets::new();
                match entry {
                    Entry::Legacy(server) => {
                        for returned in &polled.returns {
                            if let Some(token) =
                                server.pending_async().into_iter().find(|token| token.request == returned.request)
                            {
                                server.complete_async(&token, failed(returned.value.clone()));
                            }
                        }
                        for input in &polled.rtd {
                            server.update_rtd(input.topic.clone(), input.lease, input.sequence, input.value.clone());
                        }
                        if let Err(reason) = server_packets(server, &mut posts) {
                            let _ = conn.out.send(Out::Fail(reason));
                        }
                    }
                    Entry::Skin(skin, _) => {
                        skin.host().with_session(calc_skin::SelectionCause::Open, |session| {
                            for returned in &polled.returns {
                                if let Some(token) = session
                                    .host()
                                    .pending_async()
                                    .into_iter()
                                    .find(|token| token.request == returned.request)
                                {
                                    session.complete_async(&token, failed(returned.value.clone()));
                                }
                            }
                            for input in &polled.rtd {
                                session.update_rtd(input.topic.clone(), input.lease, input.sequence, input.value.clone());
                            }
                        });
                        posts.extend(skin.drain_packets());
                    }
                    Entry::Office(_) => {}
                }
                for (control, bytes) in posts {
                    let _ = conn.out.send(Out::Post(channel, control, bytes));
                }
            }
        }
    }

    /// Runs the macros native add-ins queued (Excel runs them when it is idle) and enters the cells
    /// they set into the active workbook (dc-gn3uh). The active workbook's sheets are named to the
    /// add-ins' C API first.
    fn run_addin_macros(&mut self) {
        let Some((id, channel)) = self.active else {
            return;
        };
        if !self.addins.native_loaded() {
            return;
        }
        let rebind = self.bound != self.active;
        let runtime = self.runtime.clone();
        let Some(conn) = self.conns.get_mut(&id) else {
            return;
        };
        let Some(entry) = conn.channels.get_mut(&channel) else {
            return;
        };
        let calculating = match entry {
            Entry::Legacy(server) => server.has_pending_calculation(),
            Entry::Skin(skin, _) => skin.host().has_pending_calculation(),
            Entry::Office(_) => return,
        };
        if calculating {
            return;
        }
        if rebind {
            let sheets = entry
                .with_workbook(&runtime, |_, session| {
                    session
                        .host()
                        .sheets()
                        .iter()
                        .map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            self.addins.bind_sheets(&sheets);
            self.bound = self.active;
        }
        let sets = match self.addins.run_queued_macros() {
            Ok(sets) => sets,
            Err(reason) => {
                let _ = conn.out.send(Out::Fail(format!("an add-in macro failed: {reason}")));
                return;
            }
        };
        if sets.is_empty() {
            return;
        }
        let entered = entry.with_workbook(&runtime, |_, session| {
            for (destination, value) in &sets {
                for area in destination.areas() {
                    for row in area.first().row()..=area.last().row() {
                        for column in area.first().column()..=area.last().column() {
                            let Ok(at) = calc_host::value::CellKey::new(area.sheet(), row, column) else {
                                continue;
                            };
                            let text = match value.as_ref().map(|v| v.core_ref()) {
                                None | Some(calc_host::value::CoreRef::Empty) => String::new(),
                                Some(calc_host::value::CoreRef::Number(n)) => n.to_string(),
                                Some(calc_host::value::CoreRef::Logical(b)) => (if b { "TRUE" } else { "FALSE" }).into(),
                                Some(calc_host::value::CoreRef::Text(t)) => {
                                    format!("'{}", String::from_utf16_lossy(t.utf16_code_units()))
                                }
                                Some(other) => return Err(format!("xlSet of {other:?} is not entered yet")),
                            };
                            let receipt = session.dispatch(calc_host::SkinIntent::EnterCell { at, text });
                            if !receipt.accepted() {
                                return Err(format!("xlSet was refused: {:?}", receipt.error));
                            }
                        }
                    }
                }
            }
            Ok(())
        });
        if let Some(Err(reason)) = entered {
            let _ = conn.out.send(Out::Fail(reason));
        }
        let mut posts = Packets::new();
        if let Err(reason) = entry.workbook_posts(&mut posts) {
            let _ = conn.out.send(Out::Fail(reason));
        }
        for (control, bytes) in posts {
            let _ = conn.out.send(Out::Post(channel, control, bytes));
        }
    }

    fn run_due_vba_macro(&mut self) {
        let Some((id, channel)) = self.active else {
            let _ = self.runtime.run_due_scheduled_macro(false);
            return;
        };
        let entry = self.conns.get(&id).and_then(|conn| conn.channels.get(&channel));
        let ready = match entry {
            Some(Entry::Legacy(server)) => !server.has_pending_calculation(),
            Some(Entry::Skin(skin, _)) => !skin.host().has_pending_calculation(),
            _ => false,
        };
        let run = || self.runtime.run_due_scheduled_macro(ready);
        let result = match entry {
            Some(Entry::Legacy(server)) => match server.autofit_measurement() {
                Some(measure) => calc_host::automation::with_autofit_measurement(&measure, run),
                None => run(),
            },
            _ => run(),
        };
        if let Some(result) = result {
            if let Err(error) = result
                && let Some(entry) = self.conns.get_mut(&id).and_then(|conn| conn.channels.get_mut(&channel))
            {
                entry.with_workbook(&self.runtime, |_, session| {
                    session.record_scheduled_macro_failure(error.description());
                });
            }
            self.post_addin_workbook_changes();
        }
    }

    fn tick(&mut self, elapsed: Duration) {
        self.deliver_addin_results();
        self.run_due_vba_macro();
        self.sync_presented_addins();
        self.run_addin_macros();
        for conn in self.conns.values_mut() {
            for (&channel, entry) in &mut conn.channels {
                let mut posts = Packets::new();
                match entry {
                    Entry::Legacy(server) => {
                        let calculating = server.has_pending_calculation();
                        if calculating {
                            server.advance_calculation();
                        }
                        if (calculating || server.has_application_updates())
                            && let Err(reason) = server_packets(server, &mut posts)
                        {
                            let _ = conn.out.send(Out::Fail(reason));
                        }
                    }
                    Entry::Skin(skin, _) => posts = skin.tick(elapsed),
                    Entry::Office(_) => {}
                }
                for (control, bytes) in posts {
                    let _ = conn.out.send(Out::Post(channel, control, bytes));
                }
            }
            for (&channel, entry) in &conn.channels {
                if let Entry::Office(office) = entry {
                    let current = conn.channels.get(&office.parent)
                        .and_then(|entry| entry.workbook_incarnation(&self.runtime));
                    for event in office.drain_events(current) {
                        let _ = conn.out.send(Out::Post(channel, event, None));
                    }
                }
            }
        }
    }
}

fn worker(mut socket: WebSocket<TcpStream>, policy: &Policy) -> Result<(), String> {
    let id = NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed);
    let (out, replies) = mpsc::channel();
    let to_owner = policy.owner.lock().map_err(|_| "owner unavailable")?.clone();
    to_owner.send(ToOwner::Join(id, out)).map_err(|_| "owner unavailable")?;
    let forms = policy.forms.lock().map_err(|_| "owner unavailable")?.clone();
    let result = relay(&mut socket, id, &to_owner, &forms, &replies);
    let _ = to_owner.send(ToOwner::Leave(id));
    result
}

fn relay(
    socket: &mut WebSocket<TcpStream>,
    id: u64,
    to_owner: &mpsc::Sender<ToOwner>,
    forms: &mpsc::Sender<String>,
    replies: &mpsc::Receiver<Out>,
) -> Result<(), String> {
    let mut modal_channels = BTreeMap::new();
    let mut pending: Option<PendingDialog> = None;
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                if let Some(input) = text.as_str().strip_prefix(FORM_MARK) {
                    forms.send(input.to_owned()).map_err(|_| "owner unavailable")?;
                } else {
                    let (channel, control) = channel_message(text.as_str())?;
                    let mut modal_epoch = None;
                    if supports_vba_dialogs(control) || matches!(control, "bye" | "hello" | calc_skin_host::SKIN_HANDSHAKE) {
                        if supports_vba_dialogs(control) {
                            let epoch = next_vba_dialog().ok_or("The VBA channel identity budget was exhausted")?;
                            modal_channels.insert(channel, epoch);
                            modal_epoch = Some(epoch);
                        } else {
                            modal_channels.remove(&channel);
                        }
                        if pending.as_ref().is_some_and(|exchange| exchange.channel == channel) {
                            // Dropping the answer sender releases the waiting VBA invocation.
                            pending = None;
                        }
                    }
                    if !answer_vba_dialog(socket, channel, control, &mut pending)? {
                        to_owner.send(ToOwner::Text(id, text.as_str().to_owned(), modal_epoch)).map_err(|_| "owner unavailable")?;
                    }
                }
            }
            Ok(Message::Close(_)) | Err(tungstenite::Error::ConnectionClosed) => return Ok(()),
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {
                socket.flush().map_err(|_| "browser socket disconnected")?;
            }
            _ => return Err("invalid browser socket message".into()),
        }
        while let Ok(reply) = replies.try_recv() {
            match reply {
                Out::Post(channel, control, bytes) => post(socket, channel, &control, bytes.as_deref())?,
                Out::Form(text) => socket
                    .send(Message::Text(format!("{FORM_MARK}{text}").into()))
                    .map_err(|_| "browser socket disconnected")?,
                Out::Probe => {}
                Out::VbaDialog { event, pending: exchange }
                    if modal_channels.get(&exchange.channel) == Some(&exchange.epoch) => {
                    post(socket, exchange.channel, &wire::encode(&FromServer::Event(*event)), None)?;
                    pending = Some(exchange);
                }
                Out::VbaDialog { .. } => {}
                Out::Fail(reason) => return Err(reason),
            }
        }
    }
}

fn answer_vba_dialog(
    socket: &mut WebSocket<TcpStream>,
    channel: u32,
    control: &str,
    pending: &mut Option<PendingDialog>,
) -> Result<bool, String> {
    if !control.contains("\"AnswerVbaMsgBox\"")
        && !control.contains("\"AnswerVbaInputBox\"")
        && !control.contains("\"AnswerVbaPrint\"")
        && !control.contains("\"AnswerVbaAutoFit\"")
    {
        return Ok(false);
    }
    let Ok(wire::ToServer { id, request }) = wire::decode(control) else {
        return Ok(false);
    };
    let exchange = pending.as_ref().filter(|exchange| exchange.channel == channel);
    let (reply, failure) = match request {
        wire::Request::AnswerVbaMsgBox { id, button } => {
            let valid = exchange.is_some_and(|exchange| {
                exchange.id == id && matches!(&exchange.answer, BrowserAnswer::MsgBox { buttons, .. } if buttons.contains(&button))
            });
            let delivered = valid && matches!(pending.take(), Some(PendingDialog {
                answer: BrowserAnswer::MsgBox { send, .. }, ..
            }) if send.send(button).is_ok());
            (delivered.then_some(wire::Reply::VbaMsgBoxAnswered), "That VBA message box is not waiting for this button")
        }
        wire::Request::AnswerVbaInputBox { id, text } => {
            let valid = exchange.is_some_and(|exchange| {
                exchange.id == id && matches!(exchange.answer, BrowserAnswer::InputBox(_))
            });
            let delivered = valid && matches!(pending.take(), Some(PendingDialog {
                answer: BrowserAnswer::InputBox(send), ..
            }) if send.send(text.unwrap_or_default()).is_ok());
            (delivered.then_some(wire::Reply::VbaInputBoxAnswered), "That VBA input box is not waiting for this answer")
        }
        wire::Request::AnswerVbaPrint { id, result } => {
            let valid = exchange.is_some_and(|exchange| {
                exchange.id == id && matches!(exchange.answer, BrowserAnswer::Print(_))
            });
            let delivered = valid && matches!(pending.take(), Some(PendingDialog {
                answer: BrowserAnswer::Print(send), ..
            }) if send.send(result).is_ok());
            (delivered.then_some(wire::Reply::VbaPrintAnswered), "That VBA print request is not waiting for this answer")
        }
        wire::Request::AnswerVbaAutoFit { id, sizes } => {
            let valid = exchange.is_some_and(|exchange| {
                exchange.id == id && matches!(exchange.answer, BrowserAnswer::AutoFit(_))
            });
            let delivered = valid && matches!(pending.take(), Some(PendingDialog {
                answer: BrowserAnswer::AutoFit(send), ..
            }) if send.send(sizes).is_ok());
            (delivered.then_some(wire::Reply::VbaAutoFitAnswered), "That VBA AutoFit request is not waiting for this answer")
        }
        _ => return Ok(false),
    };
    let reply = match reply {
        Some(reply) => FromServer::Reply { id, reply },
        None => FromServer::Failed {
            id: Some(id),
            message: failure.into(),
        },
    };
    post(socket, channel, &wire::encode(&reply), None)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use crate::native_addin_fixture;
    use tungstenite::client::IntoClientRequest;

    fn runner() -> Runner {
        Runner::bind(
            Assets::parse(&assets::pack(&[
                (
                    "index.html".into(),
                    b"<script type=\"module\" src=\"boot.js\"></script>".to_vec(),
                ),
                ("boot.js".into(), b"// boot".to_vec()),
            ]))
            .unwrap(),
            0,
        )
        .unwrap()
    }

    fn start(runner: &Runner) -> std::thread::JoinHandle<()> {
        let listener = runner.listener.try_clone().unwrap();
        let policy = runner.policy.clone();
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let _ = connection(stream, &policy);
            })
            .unwrap()
    }

    fn http(runner: &Runner, path: &str, host: &str, extra: &str) -> String {
        let thread = start(runner);
        let mut stream = TcpStream::connect(runner.listener.local_addr().unwrap()).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{extra}\r\n").unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        thread.join().unwrap();
        response
    }

    /// Native-only: real loopback HTTP, including DNS rebinding and cross-origin refusals.
    #[test]
    fn http_requires_the_token_and_exact_host_and_origin_without_cors() {
        let runner = runner();
        assert!(runner.listener.local_addr().unwrap().ip().is_loopback());
        let p = &runner.policy;
        for (path, host, extra) in [
            ("/wrong/", p.authority.as_str(), "".to_owned()),
            (p.prefix.as_str(), "attacker.example", String::new()),
            (
                p.prefix.as_str(),
                p.authority.as_str(),
                "Origin: https://attacker.example\r\n".into(),
            ),
            (
                p.prefix.as_str(),
                p.authority.as_str(),
                "Origin: null\r\n".into(),
            ),
            (
                p.prefix.as_str(),
                p.authority.as_str(),
                "Sec-Fetch-Site: cross-site\r\n".into(),
            ),
            (
                p.prefix.as_str(),
                p.authority.as_str(),
                format!("Origin: {}\r\nOrigin: {}\r\n", p.origin, p.origin),
            ),
            (
                p.prefix.as_str(),
                p.authority.as_str(),
                format!("Host: {}\r\n", p.authority),
            ),
        ] {
            let response = http(&runner, path, host, &extra);
            assert!(response.starts_with("HTTP/1.1 403"));
            assert!(
                !response
                    .to_ascii_lowercase()
                    .contains("access-control-allow")
            );
        }
        let response = http(&runner, &p.prefix, &p.authority, "");
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("data-dnacalc-socket=\"socket\""));
        assert!(response.contains(&format!("connect-src 'self' ws://{}/", p.authority)));
        assert!(response.contains("Referrer-Policy: no-referrer"));
        assert!(
            !response
                .to_ascii_lowercase()
                .contains("access-control-allow")
        );
        let response = http(
            &runner,
            &format!("{}boot.js", p.prefix),
            &p.authority,
            &format!("Origin: {}\r\n", p.origin),
        );
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.ends_with("// boot"));
        assert!(
            http(
                &runner,
                &format!("{}../AGENTS.md", p.prefix),
                &p.authority,
                ""
            )
            .starts_with("HTTP/1.1 404")
        );
    }

    /// Native-only: WebSocket authentication uses the actual handshake, before any worker exists.
    #[test]
    fn websocket_refuses_wrong_token_and_cross_origin_and_missing_origin() {
        let runner = runner();
        for (path, origin) in [
            (
                "/wrong/socket".to_owned(),
                Some(runner.policy.origin.as_str()),
            ),
            (
                format!("{}socket", runner.policy.prefix),
                Some("https://attacker.example"),
            ),
            (format!("{}socket", runner.policy.prefix), None),
        ] {
            let thread = start(&runner);
            let mut request = format!("ws://{}{path}", runner.policy.authority)
                .into_client_request()
                .unwrap();
            if let Some(origin) = origin {
                request
                    .headers_mut()
                    .insert("Origin", origin.parse().unwrap());
            }
            let result = tungstenite::connect(request);
            assert!(
                matches!(result, Err(tungstenite::Error::Http(ref reply)) if reply.status() == 403)
            );
            thread.join().unwrap();
        }
    }

    fn receive(
        socket: &mut WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
        channel: u32,
        id: u64,
    ) -> FromServer {
        loop {
            let Message::Text(message) = socket.read().unwrap() else {
                continue;
            };
            let text = if channel == 0 {
                message.as_str()
            } else {
                message.strip_prefix(&format!("@{channel}\u{2}")).unwrap()
            };
            if let Ok(message) = wire::decode::<FromServer>(text) {
                if matches!(message, FromServer::Reply { id: found, .. } | FromServer::Failed { id: Some(found), .. } if found == id)
                {
                    return message;
                }
            }
        }
    }

    type TestSocket = WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>;

    fn send_vba_test(socket: &mut TestSocket, id: u64, request: wire::Request, bytes: Option<&[u8]>) {
        let text = wire::encode(&wire::ToServer { id, request });
        let text = bytes.map_or(text.clone(), |bytes| format!("{text}\u{1}{}", STANDARD.encode(bytes)));
        socket.send(Message::Text(text.into())).unwrap();
    }

    fn vba_test_command(summary: &wire::Summary, id: u64, request: wire::Request) -> wire::Request {
        wire::Request::Command(wire::CommandEnvelope {
            session: summary.session.clone(),
            id,
            workbook: summary.workbook,
            base_revision: summary.revision,
            source: "page".into(),
            undo_group: None,
            resolved_selection: None,
            request: Box::new(request),
        })
    }

    fn guarded_vba_socket(
        name: &str, workbook: &[u8], hello: &str,
    ) -> (TestSocket, std::thread::JoinHandle<()>, wire::Summary) {
        let runner = runner();
        let thread = start(&runner);
        let mut request = format!("ws://{}{}socket", runner.policy.authority, runner.policy.prefix)
            .into_client_request().unwrap();
        request.headers_mut().insert("Origin", runner.policy.origin.parse().unwrap());
        let (mut socket, _) = tungstenite::connect(request).unwrap();
        if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
            stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        }

        socket.send(Message::Text(hello.into())).unwrap();
        let Message::Text(started) = socket.read().unwrap() else { panic!("no worker start") };
        assert_eq!(wire::decode::<FromServer>(&started).unwrap(), FromServer::Started);
        let send = send_vba_test;
        let command = vba_test_command;
        send(&mut socket, 1, wire::Request::Summary, None);
        let FromServer::Reply { reply: wire::Reply::Summary(initial), .. } =
            receive(&mut socket, 0, 1) else { panic!("no summary") };
        send(&mut socket, 2, command(&initial, 1, wire::Request::SetMacroSecurity {
            level: MacroSecurity::Guarded,
        }), None);
        let FromServer::Reply { reply: wire::Reply::Done { outcome, .. }, .. } =
            receive(&mut socket, 0, 2) else { panic!("no macro policy reply") };
        send(&mut socket, 3, command(&outcome.summary, 2, wire::Request::Open {
            name: name.into(),
        }), Some(workbook));
        let FromServer::Reply { reply: wire::Reply::Done { outcome, .. }, .. } =
            receive(&mut socket, 0, 3) else { panic!("no opened workbook") };
        assert!(outcome.accepted);
        (socket, thread, outcome.summary)
    }

    /// Native-only: uses a real loopback socket and an authored macro workbook.
    #[test]
    fn serve_msgbox_uses_the_button_and_resumes_the_same_call() {
        let workbook = calc_doc::source_vba_package(&[calc_doc::SourceModule {
            name: "Probe",
            kind: calc_doc::SourceModuleKind::Standard,
            source: r#"
Public Function Ask() As Long
    With Range("A1")
        .Value2 = .Value2 + 1
        Ask = 100 * .Value2 + MsgBox("Record this answer?", vbYesNo)
    End With
End Function
"#,
        }]).unwrap();
        let (mut socket, thread, summary) = guarded_vba_socket("MsgBox.xlsm", &workbook, MSGBOX_HELLO);
        let send = send_vba_test;
        send(&mut socket, 4, vba_test_command(&summary, 3, wire::Request::RunVbaProcedure {
            procedure: "Probe.Ask".into(),
        }), None);
        let prompt = loop {
            let Message::Text(text) = socket.read().unwrap() else { continue };
            match wire::decode::<FromServer>(&text) {
                Ok(FromServer::Event(Event::VbaMsgBox(prompt))) => break prompt,
                Ok(FromServer::Reply { id: 4, reply }) => {
                    panic!("the invocation completed before the browser got its MsgBox: {reply:?}");
                }
                _ => {}
            }
        };
        assert_eq!(prompt.prompt, "Record this answer?");
        assert_eq!(prompt.buttons, [6, 7]);
        assert_eq!(prompt.default_button, Some(6));
        send(&mut socket, 5, wire::Request::AnswerVbaMsgBox { id: prompt.id, button: 2 }, None);
        assert!(matches!(receive(&mut socket, 0, 5), FromServer::Failed { .. }));
        send(&mut socket, 6, wire::Request::AnswerVbaMsgBox { id: prompt.id, button: 6 }, None);
        assert!(matches!(receive(&mut socket, 0, 6),
            FromServer::Reply { reply: wire::Reply::VbaMsgBoxAnswered, .. }));
        let FromServer::Reply { reply: wire::Reply::VbaRun(report), .. } =
            receive(&mut socket, 0, 4) else { panic!("the VBA call did not resume") };
        assert_eq!(report.outcome, wire::VbaOutcome::Success { value: Some("106".into()) });
        assert_eq!(report.dialogs[0].answer.as_deref(), Some("6"));

        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    /// Native-only: uses a real loopback socket and an authored macro workbook.
    #[test]
    fn serve_range_autofit_measures_the_named_columns_and_resumes_vba() {
        let workbook = calc_doc::source_vba_package(&[calc_doc::SourceModule {
            name: "Probe",
            kind: calc_doc::SourceModuleKind::Standard,
            source: r#"
Public Function Fit() As Double
    Range("B2").Value2 = "Column heading"
    Range("B3").Value2 = "Unselected row"
    Range("B2:C2").Columns.AutoFit
    Fit = Columns("B").ColumnWidth
End Function
"#,
        }]).unwrap();
        let (mut socket, thread, summary) = guarded_vba_socket("Fit.xlsm", &workbook, PAGE_HELLO);
        send_vba_test(&mut socket, 4, vba_test_command(&summary, 3, wire::Request::RunVbaProcedure {
            procedure: "Probe.Fit".into(),
        }), None);
        let job = loop {
            let Message::Text(text) = socket.read().unwrap() else { continue };
            match wire::decode::<FromServer>(&text) {
                Ok(FromServer::Event(Event::VbaAutoFit(job))) => break job,
                Ok(FromServer::Reply { id: 4, reply }) => {
                    panic!("AutoFit returned before browser measurement: {reply:?}");
                }
                _ => {}
            }
        };
        assert!(!job.rows);
        assert_eq!(job.cells.len(), 1);
        assert_eq!(job.cells[0].text, "Column heading");
        let sizes = vec![(2, 24.0_f64.to_bits())];
        send_vba_test(&mut socket, 5, wire::Request::AnswerVbaAutoFit {
            id: job.id + 1,
            sizes: Ok(sizes.clone()),
        }, None);
        assert!(matches!(receive(&mut socket, 0, 5), FromServer::Failed { .. }));
        send_vba_test(&mut socket, 6, wire::Request::AnswerVbaAutoFit {
            id: job.id,
            sizes: Ok(sizes),
        }, None);
        assert!(matches!(receive(&mut socket, 0, 6),
            FromServer::Reply { reply: wire::Reply::VbaAutoFitAnswered, .. }));
        let FromServer::Reply { reply: wire::Reply::VbaRun(report), .. } =
            receive(&mut socket, 0, 4) else { panic!("AutoFit did not return to VBA") };
        assert_eq!(report.outcome, wire::VbaOutcome::Success { value: Some("24".into()) });
        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    /// Native-only: uses a real loopback socket and an authored macro workbook.
    #[test]
    fn serve_shortcut_inputbox_accepts_text_and_cancel_in_the_same_call() {
        let workbook = calc_doc::source_vba_package(&[calc_doc::SourceModule {
            name: "Probe",
            kind: calc_doc::SourceModuleKind::Standard,
            source: r#"
Public Sub Auto_Open()
    Application.OnKey "^+u", "Ask"
End Sub

Public Sub Ask()
    Range("A1").Value2 = Range("A1").Value2 + 1
    Dim first As String, second As String
    first = InputBox("Name the color", , "Blue")
    second = InputBox("Name a second color", , "Green")
    Range("B1").Value2 = first & "|" & second
End Sub

Public Function ReadResult() As String
    ReadResult = CStr(Range("A1").Value2) & "|" & Range("B1").Value2
End Function
"#,
        }]).unwrap();
        let (mut socket, thread, summary) = guarded_vba_socket("InputBox.xlsm", &workbook, VBA_DIALOGS_HELLO);
        send_vba_test(&mut socket, 4, vba_test_command(&summary, 3, wire::Request::PressShortcut {
            key: "^+u".into(),
        }), None);

        for (request, expected_prompt, default, answer) in [
            (5, "Name the color", "Blue", Some("Purple\r\nOlive")),
            (7, "Name a second color", "Green", None),
        ] {
            let prompt = loop {
                let Message::Text(text) = socket.read().unwrap() else { continue };
                match wire::decode::<FromServer>(&text) {
                    Ok(FromServer::Event(Event::VbaInputBox(prompt))) => break prompt,
                    Ok(FromServer::Reply { id: 4, reply }) => {
                        panic!("the invocation completed before the browser got its InputBox: {reply:?}");
                    }
                    Ok(FromServer::Failed { id: Some(4), message }) => panic!("the shortcut failed: {message}"),
                    _ => {}
                }
            };
            assert_eq!(prompt.prompt, expected_prompt);
            assert_eq!(prompt.default_text, default);
            send_vba_test(&mut socket, request, wire::Request::AnswerVbaInputBox {
                id: prompt.id + 1,
                text: Some("wrong prompt".into()),
            }, None);
            assert!(matches!(receive(&mut socket, 0, request), FromServer::Failed { .. }));
            send_vba_test(&mut socket, request + 1, wire::Request::AnswerVbaInputBox {
                id: prompt.id,
                text: answer.map(String::from),
            }, None);
            assert!(matches!(receive(&mut socket, 0, request + 1),
                FromServer::Reply { reply: wire::Reply::VbaInputBoxAnswered, .. }));
        }
        assert!(matches!(receive(&mut socket, 0, 4),
            FromServer::Reply { reply: wire::Reply::ShortcutHandled(true), .. }));
        send_vba_test(&mut socket, 9, wire::Request::Summary, None);
        let FromServer::Reply { reply: wire::Reply::Summary(summary), .. } =
            receive(&mut socket, 0, 9) else { panic!("no updated workbook summary") };
        send_vba_test(&mut socket, 10, vba_test_command(&summary, 4, wire::Request::RunVbaProcedure {
            procedure: "Probe.ReadResult".into(),
        }), None);
        let FromServer::Reply { reply: wire::Reply::VbaRun(report), .. } =
            receive(&mut socket, 0, 10) else { panic!("no VBA readback") };
        assert_eq!(report.outcome, wire::VbaOutcome::Success { value: Some("1|Purple|".into()) });

        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    /// Native-only: the page and the native workbook owner exchange print requests over loopback.
    #[test]
    fn dc_eqdas_serve_offers_the_prepared_worksheet_before_the_macro_resumes() {
        use calc_doc::{SourceModule, SourceModuleKind};
        let workbook = calc_doc::source_vba_package_for_sheets(&["Active", "PrintMe"], &[
            SourceModule {
                name: "ThisWorkbook",
                kind: SourceModuleKind::Workbook,
                source: r#"
Private Sub Workbook_BeforePrint(Cancel As Boolean)
    With Me.Worksheets(2)
        .Range("A1").Value2 = .Range("A1").Value2 + 10
        Cancel = .Range("A2").Value2 = "cancel"
    End With
End Sub
"#,
            },
            SourceModule {
                name: "Probe",
                kind: SourceModuleKind::Standard,
                source: r#"
Public Function PrintSheet() As Long
    Dim sheet As Worksheet
    Set sheet = ThisWorkbook.Worksheets(2)
    sheet.Range("A1").Value2 = 1
    sheet.PrintOut
    PrintSheet = sheet.Range("A1").Value2
End Function
Public Function PreviewSheet() As Long
    Dim sheet As Worksheet
    Set sheet = ThisWorkbook.Worksheets(2)
    sheet.PrintPreview False
    PreviewSheet = sheet.Range("A1").Value2
End Function
Public Function CancelPrint() As Long
    Dim sheet As Worksheet
    Set sheet = ThisWorkbook.Worksheets(2)
    sheet.Range("A2").Value2 = "cancel"
    sheet.PrintOut
    CancelPrint = sheet.Range("A1").Value2
End Function
"#,
            },
        ]).unwrap();
        let (mut socket, thread, mut summary) = guarded_vba_socket("Print.xlsm", &workbook, VBA_DIALOGS_HELLO);
        for (command_id, procedure, expected, preview) in [
            (3, "Probe.PrintSheet", "11", Some(false)),
            (4, "Probe.PreviewSheet", "21", Some(true)),
            (5, "Probe.CancelPrint", "31", None),
        ] {
            let id = command_id * 10;
            send_vba_test(&mut socket, id, vba_test_command(&summary, command_id, wire::Request::RunVbaProcedure {
                procedure: procedure.into(),
            }), None);
            let report = loop {
                let Message::Text(text) = socket.read().unwrap() else { continue };
                match wire::decode::<FromServer>(&text).unwrap() {
                    FromServer::Event(Event::VbaPrint(job)) => {
                        assert_eq!(job.preview, preview.expect("the handler cancelled printing"));
                        assert_eq!(job.document.book_name, "Print.xlsm");
                        assert_eq!(job.document.sheet_name, "PrintMe");
                        assert!(job.document.revision > summary.revision);
                        assert_eq!(job.document.plan.pages.len(), 1);
                        let cells: Vec<_> = job.document.cells.iter().filter_map(|cell| cell.shown()).collect();
                        assert!(cells.iter().any(|cell| cell.at.row() == 1 && cell.at.column() == 1 && cell.text == expected));
                        send_vba_test(&mut socket, id + 1, wire::Request::AnswerVbaPrint {
                            id: job.id + 1, result: Ok(()),
                        }, None);
                        assert!(matches!(receive(&mut socket, 0, id + 1), FromServer::Failed { .. }));
                        send_vba_test(&mut socket, id + 2, wire::Request::AnswerVbaPrint {
                            id: job.id, result: Ok(()),
                        }, None);
                        assert!(matches!(receive(&mut socket, 0, id + 2),
                            FromServer::Reply { reply: wire::Reply::VbaPrintAnswered, .. }));
                        let FromServer::Reply { reply: wire::Reply::VbaRun(report), .. } =
                            receive(&mut socket, 0, id) else { panic!("print did not resume") };
                        assert_eq!(report.workbook.summary.revision, job.document.revision);
                        send_vba_test(&mut socket, id + 3, wire::Request::AnswerVbaPrint {
                            id: job.id, result: Ok(()),
                        }, None);
                        assert!(matches!(receive(&mut socket, 0, id + 3), FromServer::Failed { .. }));
                        break report;
                    }
                    FromServer::Reply { id: found, reply: wire::Reply::VbaRun(report) } if found == id => {
                        assert!(preview.is_none(), "VBA returned before presenting the worksheet: {report:?}");
                        break report;
                    }
                    _ => {}
                }
            };
            assert_eq!(report.outcome, wire::VbaOutcome::Success { value: Some(expected.into()) });
            summary = report.workbook.summary;
        }
        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    /// Native-only: the real socket carries channel framing, workbook bytes and native replies.
    #[test]
    fn websocket_channels_open_workbook_bytes_and_answer_with_the_native_server() {
        let runner = runner();
        let thread = start(&runner);
        let mut request = format!(
            "ws://{}{}socket",
            runner.policy.authority, runner.policy.prefix
        )
        .into_client_request()
        .unwrap();
        request
            .headers_mut()
            .insert("Origin", runner.policy.origin.parse().unwrap());
        let (mut socket, _) = tungstenite::connect(request)
            .unwrap_or_else(|_| panic!("local WebSocket handshake failed"));
        for (channel, prefix) in [(0, ""), (3, "@3\u{2}")] {
            socket
                .send(Message::Text(format!("{prefix}hello").into()))
                .unwrap();
            let Message::Text(started) = socket.read().unwrap() else {
                panic!("expected text");
            };
            assert!(started.as_str() == format!("{prefix}{}", wire::encode(&FromServer::Started)));
            let ping = wire::encode(&wire::ToServer {
                id: 1,
                request: wire::Request::Ping,
            });
            socket
                .send(Message::Text(format!("{prefix}{ping}").into()))
                .unwrap();
            assert!(matches!(
                receive(&mut socket, channel, 1),
                FromServer::Reply {
                    reply: wire::Reply::Pong { .. },
                    ..
                }
            ));
            let summary = wire::encode(&wire::ToServer {
                id: 2,
                request: wire::Request::Summary,
            });
            socket
                .send(Message::Text(format!("{prefix}{summary}").into()))
                .unwrap();
            let FromServer::Reply {
                reply: wire::Reply::Summary(summary),
                ..
            } = receive(&mut socket, channel, 2)
            else {
                panic!("expected workbook summary");
            };
            let open = wire::encode(&wire::ToServer {
                id: 3,
                request: wire::Request::Command(wire::CommandEnvelope {
                    session: summary.session,
                    id: 1,
                    workbook: summary.workbook,
                    base_revision: summary.revision,
                    source: "page".into(),
                    undo_group: None,
                    resolved_selection: None,
                    request: Box::new(wire::Request::Open {
                        name: "cut-base.xlsx".into(),
                    }),
                }),
            });
            let bytes =
                include_bytes!("../../../crates/calc-host/tests/fixtures/dc_gf0/cut-base.xlsx");
            socket
                .send(Message::Text(
                    format!("{prefix}{open}\u{1}{}", STANDARD.encode(bytes)).into(),
                ))
                .unwrap();
            let reply = receive(&mut socket, channel, 3);
            assert!(
                matches!(reply, FromServer::Reply { reply: wire::Reply::Done { ref outcome, .. }, .. } if outcome.error.is_none())
            );
            socket
                .send(Message::Text(format!("{prefix}bye").into()))
                .unwrap();
        }
        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    fn books(runner: &Runner) -> Vec<(u64, bool)> {
        let (reply, books) = mpsc::channel();
        runner.policy.owner.lock().unwrap().send(ToOwner::Books(reply)).unwrap();
        books.recv_timeout(Duration::from_secs(3)).unwrap()
    }

    /// Native-only: drives loopback sockets. Tabs of one `serve` process are workbooks of one runtime on
    /// the owner thread, and a closed tab releases its workbook (dc-ry6sx).
    #[test]
    fn websocket_tabs_share_one_runtime_on_the_owner_thread() {
        let runner = runner();
        let mut sockets = Vec::new();
        let mut threads = Vec::new();
        for _ in 0..2 {
            threads.push(start(&runner));
            let mut request = format!("ws://{}{}socket", runner.policy.authority, runner.policy.prefix)
                .into_client_request()
                .unwrap();
            request.headers_mut().insert("Origin", runner.policy.origin.parse().unwrap());
            let (mut socket, _) = tungstenite::connect(request).unwrap();
            if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
                stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            }
            socket.send(Message::Text("hello:skin-v1".into())).unwrap();
            sockets.push(socket);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while books(&runner).len() < 2 {
            assert!(std::time::Instant::now() < deadline, "tabs never attached");
            std::thread::sleep(Duration::from_millis(10));
        }
        let held = books(&runner);
        assert_eq!(held.len(), 2);
        assert_ne!(held[0].0, held[1].0, "each tab is its own workbook");
        assert!(held.iter().all(|(_, in_runtime)| *in_runtime), "both are held by the one runtime");
        sockets.remove(0).close(None).ok();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while books(&runner).len() > 1 {
            assert!(std::time::Instant::now() < deadline, "the closed tab's workbook stayed");
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(sockets);
        for thread in threads {
            thread.join().unwrap();
        }
    }

    /// Native-only: loads and unloads an authored VBA add-in through the page carrier.
    #[test]
    fn serve_installs_and_unloads_a_guarded_workbook_addin() {
        let directory = std::env::temp_dir().join(format!("dnacalc-serve-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("PageFunctions.xlam");
        std::fs::write(&path, crate::vba_addin_fixture::workbook()).unwrap();
        let level = MacroSecurity::Guarded;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        let ask = |owner: &mut Owner, id, request| {
            owner.text(1, &wire::encode(&wire::ToServer { id, request }), None).unwrap();
            let mut messages: Vec<_> = replies.try_iter().filter_map(|message| {
                let Out::Post(0, text, None) = message else { return None };
                wire::decode::<FromServer>(&text).ok()
            }).collect();
            let at = messages.iter().position(|message| {
                matches!(message, FromServer::Reply { id: reply, .. } | FromServer::Failed {
                    id: Some(reply), ..
                } if *reply == id)
            }).unwrap();
            let reply = messages.remove(at);
            (reply, messages)
        };
        let press = |owner: &mut Owner, id, key: &str| {
            let Entry::Legacy(server) = &owner.conns[&1].channels[&0] else { panic!("no workbook") };
            let request = server.envelope(wire::Request::PressShortcut { key: key.into() });
            ask(owner, id, request)
        };
        let shortcuts = |messages: &[FromServer], expected: &[&str]| {
            assert!(messages.iter().any(|message| matches!(message,
                FromServer::Event(wire::Event::ShortcutsChanged(keys)) if keys == expected
            )), "{messages:?}");
        };
        let check = |owner: &mut Owner, loaded| {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&0).unwrap();
            entry.with_workbook(&owner.runtime, |_, session| {
                let sheet = session.host().sheets()[0].id();
                let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
                if loaded {
                    let receipt = session.dispatch(calc_host::SkinIntent::EnterCell {
                        at,
                        text: "=AddinOpenState()".into(),
                    });
                    assert!(receipt.accepted());
                }
                crate::session::recalculate(session).unwrap_or_else(|failure| panic!("{}", failure.message));
                let check = calc_host::value::CellKey::new(sheet, 1, 2).unwrap();
                let install = calc_host::value::CellKey::new(sheet, 2, 2).unwrap();
                let ribbon = calc_host::value::CellKey::new(sheet, 1, 3).unwrap();
                let clock = calc_host::value::CellKey::new(sheet, 6, 4).unwrap();
                let activate = calc_host::value::CellKey::new(sheet, 1, 5).unwrap();
                let window_activate = calc_host::value::CellKey::new(sheet, 2, 5).unwrap();
                let auto_open = calc_host::value::CellKey::new(sheet, 3, 5).unwrap();
                let cells = crate::session::project(session, vec![at, check, install, ribbon, clock, activate, window_activate, auto_open]);
                let output = crate::session::cell_json(session, &cells[0]);
                if loaded {
                    let value = output["value"]["value"].as_str().unwrap();
                    let parts: Vec<_> = value.split('|').collect();
                    assert_eq!(parts.len(), 4, "{value}");
                    assert_eq!(parts[0], "PageFunctions.xlam");
                    assert_eq!(parts[2], "1");
                    assert_eq!(parts[1], parts[3]);
                    let written = crate::session::cell_json(session, &cells[1]);
                    assert_eq!(written["value"]["value"], 42.0);
                    let loaded_ribbon = crate::session::cell_json(session, &cells[3]);
                    assert_eq!(loaded_ribbon["value"]["value"], 109.0);
                    let wall_time = crate::session::cell_json(session, &cells[4]);
                    let serial = wall_time["value"]["value"].as_f64().unwrap();
                    assert!((serial - crate::session::clock_now()).abs() < 1.0, "{wall_time}");
                    for inactive in &cells[5..7] {
                        assert!(crate::session::cell_json(session, inactive)["value"]["value"].is_null());
                    }
                    assert_eq!(crate::session::cell_json(session, &cells[7])["value"]["value"], "Auto_Open");
                } else {
                    assert_eq!(output["value"]["value"], "Name", "{output}");
                }
                let event = crate::session::cell_json(session, &cells[2]);
                assert_eq!(event["value"]["value"], if loaded { 43.0 } else { 44.0 });
            }).unwrap();
        };
        let path = path.to_str().unwrap();
        let mut legacy_token = None;
        for (id, request, loaded) in [
            (1, wire::Request::LoadVbaAddin { path: path.into(), level: MacroSecurity::Unguarded }, None),
            (2, wire::Request::LoadVbaAddin { path: path.into(), level }, Some(true)),
            (6, wire::Request::UnloadAddin { path: path.into() }, Some(false)),
        ] {
            let (reply, events) = ask(&mut owner, id, request);
            let Some(loaded) = loaded else {
                assert!(matches!(reply, FromServer::Failed { message, .. }
                    if message.contains("--macro-level unguarded")));
                continue;
            };
            let FromServer::Reply { reply: wire::Reply::Addins(list), .. } = reply else {
                panic!("{reply:?}");
            };
            assert_eq!(list.loaded.len(), usize::from(loaded));
            if loaded {
                assert!(list.loaded[0].notes.is_empty(), "{:?}", list.loaded[0].notes);
                let root = &list.ribbon[0];
                assert_eq!(root.label, "Formulas");
                assert_eq!(root.groups.len(), 1);
                let group = &root.groups[0];
                assert_eq!(group.label, "Witness");
                assert_eq!(group.controls[0].label, "Mark 0");
                assert_eq!(group.controls[1].children[0].label, "Run");
                let choices = &group.controls[4];
                assert_eq!(choices.id, "dynamicChoice");
                assert_eq!(choices.items, ["Item 1", "Item 2"]);
                assert_eq!(choices.selected, Some(1));
                assert_eq!(group.controls[5].items, choices.items);
                let legacy = list.ribbon.iter().find(|tab| tab.label == "Add-ins").unwrap();
                assert_eq!(legacy.groups[0].label, "Worksheet Menu Bar");
                let menu = &legacy.groups[0].controls[0];
                assert_eq!(menu.label, "Legacy Witness");
                let button = &menu.children[0];
                assert_eq!(button.label, "Record Menu");
                let token = button.id.parse().unwrap();
                legacy_token = Some(token);
                let (reply, _) = ask(&mut owner, 15, wire::Request::PressCommandBar { token, opening: None });
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{reply:?}");
                let disabled = &menu.children[1];
                assert_eq!(disabled.label, "Disabled Command");
                assert!(!disabled.enabled);
                let token = disabled.id.parse().unwrap();
                let (reply, _) = ask(&mut owner, 16, wire::Request::PressCommandBar { token, opening: None });
                assert!(matches!(reply, FromServer::Failed { message, .. }
                    if message.contains("unavailable")));
                let ribbon = |owner: &mut Owner, id, control: &str, action| {
                    ask(owner, id, wire::Request::AddinRibbonAction {
                        path: list.loaded[0].path.clone(), control: control.into(), action,
                    }).0
                };
                use wire::AddinRibbonAction::{Click, Select, Text, Toggle};
                assert_eq!(list.file_commands.iter().map(|command| (
                    command.id.as_str(), command.label.as_str(), command.enabled, command.definitive,
                )).collect::<Vec<_>>(), [
                    ("markFile", "Mark file", true, false),
                    ("finishFile", "Finish file command", true, true),
                    ("disabledFile", "Disabled file command", false, false),
                ]);
                let clicked = ribbon(&mut owner, 32, "markFile", Click);
                assert!(matches!(clicked, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{clicked:?}");
                for (id, control) in [(33, "disabledFile"), (34, "hiddenFile")] {
                    let unavailable = ribbon(&mut owner, id, control, Click);
                    assert!(matches!(unavailable, FromServer::Failed { message, .. } if message.contains("unavailable")));
                }
                use wire::WorksheetMenuTarget::{Cell, Column, ListRange};
                assert_eq!(list.worksheet_menus.iter().map(|menu| menu.target).collect::<Vec<_>>(), [Cell, Column, ListRange]);
                let context_controls = &list.worksheet_menus[0].group.controls;
                assert_eq!(context_controls.iter().map(|control| control.id.as_str()).collect::<Vec<_>>(),
                    ["cellSeparator", "markCell", "disabledCell"]);
                assert_eq!(context_controls[0].kind, wire::AddinRibbonKind::Separator);
                assert!(context_controls[1].enabled);
                assert!(!context_controls[2].enabled);
                let clicked = ribbon(&mut owner, 21, "markCell", Click);
                assert!(matches!(clicked, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{clicked:?}");
                let disabled = ribbon(&mut owner, 22, "disabledCell", Click);
                assert!(matches!(disabled, FromServer::Failed { message, .. } if message.contains("unavailable")));
                assert_eq!(list.quick_access[0].controls[0].label, "Saved macro");
                let invalid = ribbon(&mut owner, 18, "badSignature", Click);
                assert!(matches!(invalid, FromServer::Failed { ref message, .. }
                    if message == "Arguments"), "{invalid:?}");
                for (id, control) in [(19, "w:saveMacro"), (20, "saveControl")] {
                    let reply = ribbon(&mut owner, id, control, Click);
                    assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{reply:?}");
                }
                let hidden = ribbon(&mut owner, 10, "hidden", Click);
                assert!(matches!(hidden, FromServer::Failed { message, .. }
                    if message.contains("unavailable")));
                let clicked = ribbon(&mut owner, 11, "mark", Click);
                let FromServer::Reply { reply: wire::Reply::Addins(updated), .. } = clicked else {
                    panic!("{clicked:?}");
                };
                assert_eq!(updated.ribbon[0].groups[0].controls[0].label, "Mark 1");
                assert_eq!(updated.ribbon[0].groups[0].controls[4].items, ["Item 1", "Item 2", "Item 3"]);
                assert_eq!(updated.ribbon[0].groups[0].controls[5].items, ["Item 1", "Item 2", "Item 3"]);
                for (id, control, action) in [
                    (12, "child", Click), (13, "toggle", Toggle(true)), (14, "choice", Text("Two".into())),
                    (23, "dynamicChoice", Select(2)),
                ] {
                    let reply = ribbon(&mut owner, id, control, action);
                    assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{reply:?}");
                }
                shortcuts(&events, &["^+h", "^+k"]);
                let (reply, events) = press(&mut owner, 3, "^+h");
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::ShortcutHandled(true), .. }), "{reply:?}");
                shortcuts(&events, &["^+j", "^+k"]);
                let (reply, _) = press(&mut owner, 4, "^+j");
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::ShortcutHandled(true), .. }), "{reply:?}");
                let (reply, _) = press(&mut owner, 5, "^+h");
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::ShortcutHandled(false), .. }), "{reply:?}");
                let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&0).unwrap();
                entry.with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let at = calc_host::value::CellKey::new(sheet, 3, 2).unwrap();
                    let cells = crate::session::project(session, vec![at]);
                    let output = crate::session::cell_json(session, &cells[0]);
                    assert_eq!(output["value"]["value"], 45.0);
                    for (row, value) in [(2, serde_json::json!("child:menu")),
                        (3, serde_json::json!(true)), (4, serde_json::json!("Two")),
                        (5, serde_json::json!(111.0)),
                        (6, serde_json::json!(117.0)),
                        (7, serde_json::json!("saveControl:toolbar")),
                        (8, serde_json::json!("markCell:cell")),
                        (9, serde_json::json!("choice-2:2"))]
                    {
                        let at = calc_host::value::CellKey::new(sheet, row, 3).unwrap();
                        let cells = crate::session::project(session, vec![at]);
                        let output = crate::session::cell_json(session, &cells[0]);
                        assert_eq!(output["value"]["value"], value);
                    }
                }).unwrap();
                let Entry::Legacy(server) = &owner.conns[&1].channels[&0] else { panic!("no workbook") };
                let original = server.workbook_id();
                let sheet = server.book().host().sheets()[0].id();
                let at = calc_host::value::CellKey::new(sheet, 3, 5).unwrap();
                let area = calc_host::value::GridArea::new(at, at).unwrap();
                let selection = (wire::Key::of(at), vec![wire::Area::of(area)]);
                let select = server.envelope(wire::Request::Intent(wire::Intent::Select {
                    active: selection.0, areas: selection.1.clone(),
                }));
                let (reply, _) = ask(&mut owner, 24, select);
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Done { ref outcome, .. }, .. }
                    if outcome.selection.as_ref() == Some(&selection)), "{reply:?}");

                let shown = ribbon(&mut owner, 25, "w:showEditor", Click);
                assert!(matches!(shown, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{shown:?}");
                let (reply, _) = ask(&mut owner, 26, wire::Request::Summary);
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Summary(ref summary), .. }
                    if summary.name == "PageFunctions.xlam"), "{reply:?}");
                let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&0).unwrap();
                entry.with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let at = calc_host::value::CellKey::new(sheet, 1, 4).unwrap();
                    let cells = crate::session::project(session, vec![at]);
                    assert_eq!(crate::session::cell_json(session, &cells[0])["value"]["value"], 2.0);
                }).unwrap();
                let (hidden, events) = ask(&mut owner, 27, wire::Request::AddinRibbonAction {
                    path: list.loaded[0].path.clone(), control: "w:hideEditor".into(), action: Click,
                });
                assert!(matches!(hidden, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{hidden:?}");
                assert!(events.iter().any(|message| matches!(message,
                    FromServer::Event(wire::Event::WorkbookPresented(outcome))
                        if outcome.summary.name == "Book1.xlsx" && outcome.selection.as_ref() == Some(&selection)
                )), "{events:?}");
                let (reply, _) = ask(&mut owner, 28, wire::Request::Summary);
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Summary(ref summary), .. }
                    if summary.name == "Book1.xlsx"), "{reply:?}");
                let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&0).unwrap();
                entry.with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let at = calc_host::value::CellKey::new(sheet, 2, 4).unwrap();
                    let cells = crate::session::project(session, vec![at]);
                    assert_eq!(crate::session::cell_json(session, &cells[0])["value"]["value"], 1.0);
                }).unwrap();

                let shown = ribbon(&mut owner, 29, "w:showEditor", Click);
                assert!(matches!(shown, FromServer::Reply { reply: wire::Reply::Addins(_), .. }), "{shown:?}");
                let Entry::Legacy(server) = &owner.conns[&1].channels[&0] else { panic!("no workbook") };
                let new = server.envelope(wire::Request::New);
                let (reply, _) = ask(&mut owner, 30, new);
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Done { ref outcome, .. }, .. }
                    if outcome.summary.workbook != original), "{reply:?}");
                assert!(owner.runtime.session_of(original).is_some(), "opening a workbook from the add-in view closed the original");
                owner.runtime.activate_workbook(original);
                owner.sync_presented_addins();
                let (reply, _) = ask(&mut owner, 31, wire::Request::Summary);
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::Summary(ref summary), .. }
                    if summary.workbook == original), "{reply:?}");
            } else {
                assert!(list.ribbon.is_empty());
                assert!(list.quick_access.is_empty());
                assert!(list.file_commands.is_empty());
                assert!(list.worksheet_menus.is_empty());
                let token = legacy_token.take().unwrap();
                let (reply, _) = ask(&mut owner, 17, wire::Request::PressCommandBar { token, opening: None });
                assert!(matches!(reply, FromServer::Failed { .. }), "{reply:?}");
                shortcuts(&events, &[]);
                let (reply, _) = press(&mut owner, 7, "^+k");
                assert!(matches!(reply, FromServer::Reply { reply: wire::Reply::ShortcutHandled(false), .. }), "{reply:?}");
            }
            check(&mut owner, loaded);
        }
        std::fs::remove_file(path).unwrap();
    }

    fn scheduled_workbook() -> Vec<u8> {
        use calc_doc::{SourceModule, SourceModuleKind};
        let bytes = calc_doc::source_vba_package(&[
            SourceModule {
                name: "ThisWorkbook",
                kind: SourceModuleKind::Workbook,
                source: "Private Sub Workbook_Open()\nScheduleWitnesses\nEnd Sub\n",
            },
            SourceModule {
                name: "ScheduledWitnesses",
                kind: SourceModuleKind::Standard,
                source: r#"
Private RunCount As Long

Public Sub ScheduleWitnesses()
    Dim cancelled As Double
    cancelled = 45000 + (2 / 86400)
    Application.OnTime 45000 + (1.4 / 86400), "WriteMarker"
    Application.OnTime cancelled, "WriteCancelled"
    Application.OnTime cancelled, "WriteCancelled", Schedule:=False
    Application.OnTime 45000 + (3 / 86400), "WriteExpired", 45000 + (4 / 86400)
    Application.OnTime 45000 + (10 / 86400), "MissingWitness"
    Application.OnTime 45000 + (30 / 86400), "WriteUnloaded"
End Sub

Public Sub WriteMarker()
    RunCount = RunCount + 1
    ActiveWorkbook.Worksheets(1).Range("D2").Value2 = RunCount
End Sub

Public Sub WriteCancelled()
    ActiveWorkbook.Worksheets(1).Range("D3").Value2 = "Cancelled timer ran"
End Sub

Public Sub WriteExpired()
    ActiveWorkbook.Worksheets(1).Range("D4").Value2 = "Expired timer ran"
End Sub

Public Sub WriteUnloaded()
    ActiveWorkbook.Worksheets(1).Range("D5").Value2 = "Unloaded timer ran"
End Sub
"#,
            },
        ])
        .unwrap();
        crate::vba_addin_fixture::as_addin(bytes)
    }

    /// Native-only: exercises scheduled callbacks using a file add-in and the serve owner.
    #[test]
    fn serve_runs_and_revokes_scheduled_workbook_macros() {
        let directory = std::env::temp_dir().join(format!("dnacalc-scheduled-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("ScheduledWitness.xlam");
        std::fs::write(&path, scheduled_workbook()).unwrap();
        let path = path.to_str().unwrap();
        let level = MacroSecurity::Guarded;
        let runtime = calc_host::automation::HostRuntime::new();
        let start = 45000.0;
        let clock = Rc::new(std::cell::Cell::new(start));
        runtime.set_scheduled_macro_clock({
            let clock = clock.clone();
            move || Some(clock.get())
        });
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime,
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        owner.active = Some((1, 0));
        let list = owner.addin_command(1, 0, AddinCommand::LoadVba(path, level)).unwrap();
        assert_eq!(list.loaded.len(), 1);
        assert!(list.loaded[0].notes.is_empty(), "{:?}", list.loaded[0].notes);
        let inspect = |owner: &mut Owner| {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&0).unwrap();
            entry.with_workbook(&owner.runtime, |_, session| {
                let sheet = session.host().sheets()[0].id();
                let cells = (2..=5)
                    .map(|row| calc_host::value::CellKey::new(sheet, row, 4).unwrap())
                    .collect();
                crate::session::project(session, cells)
                    .iter()
                    .map(|cell| crate::session::cell_json(session, cell)["value"]["value"].clone())
                    .collect::<Vec<_>>()
            }).unwrap()
        };
        let advance = |owner: &mut Owner, seconds| {
            clock.set(start + seconds / 86_400.0);
            owner.tick(Duration::from_millis(2));
            inspect(owner)
        };
        let blank = serde_json::Value::Null;
        assert_eq!(advance(&mut owner, 0.9), vec![blank.clone(); 4]);
        let marker = vec![serde_json::json!(1.0), blank.clone(), blank.clone(), blank];
        assert_eq!(advance(&mut owner, 1.1), marker);
        assert_eq!(advance(&mut owner, 5.0), marker);
        assert_eq!(advance(&mut owner, 10.1), marker);
        let mut reported = false;
        for packet in replies.try_iter() {
            match packet {
                Out::Fail(reason) => panic!("A scheduled VBA failure closed the carrier: {reason}"),
                Out::Post(0, text, None) => {
                    if let Ok(FromServer::Event(Event::WorkbookEventFailed { event, reason, .. })) =
                        serde_json::from_str::<FromServer>(&text)
                    {
                        assert_eq!(event, "Application.OnTime");
                        assert!(reason.contains("MissingWitness"), "{reason}");
                        reported = true;
                    }
                }
                _ => {}
            }
        }
        assert!(reported, "The workbook received no scheduled macro failure");
        owner.addin_command(1, 0, AddinCommand::Unload(path)).unwrap();
        assert_eq!(advance(&mut owner, 31.0), marker);
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// Native-only: runs an authored add-in through the serve owner and workbook command carrier.
    #[test]
    fn addin_compatibility_serve_runs_and_revokes_a_workbook_addins_undo_macro() {
        use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
        let modules = [
            SourceModule {
                name: "ThisWorkbook",
                kind: SourceModuleKind::Workbook,
                source: r#"
Private Sub Workbook_Open()
    Application.OnKey "^+u", "MakeChange"
    Application.OnKey "^+g", "RegisterThenEdit"
End Sub
"#,
            },
            SourceModule {
                name: "UndoWitness",
                kind: SourceModuleKind::Standard,
                source: r#"
Private UndoCalls As Long

Public Sub MakeChange()
    ActiveWorkbook.Worksheets(1).Range("D2").Value2 = "Changed by add-in"
    Application.OnUndo "Replaced command", "MakeChange"
    Application.OnUndo "Undo witness change", "'" & ThisWorkbook.Name & "'!UndoChange"
End Sub

Public Sub UndoChange()
    UndoCalls = UndoCalls + 1
    ActiveWorkbook.Worksheets(1).Range("D3").Value2 = UndoCalls
    Application.OnUndo "Ignored during Undo", "UndoChange"
End Sub

Public Sub RegisterThenEdit()
    Application.OnUndo "Removed by edit", "UndoChange"
    ActiveWorkbook.Worksheets(1).Range("D6").Value2 = "VBA wrote after OnUndo"
End Sub
"#,
            },
        ];
        let directory = std::env::temp_dir().join(format!("dnacalc-undo-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let package = directory.join("Undo Witness.xlam");
        let bytes = crate::vba_addin_fixture::as_addin(source_vba_package(&modules).unwrap());
        std::fs::write(&package, bytes).unwrap();
        let path = package.to_str().unwrap();
        let level = MacroSecurity::Guarded;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        owner.active = Some((1, 0));
        owner.addin_command(1, 0, AddinCommand::LoadVba(path, level)).unwrap();
        let command = |owner: &mut Owner, id, request| {
            let Entry::Legacy(server) = &owner.conns[&1].channels[&0] else { panic!("no workbook") };
            let request = server.envelope(request);
            owner.text(1, &wire::encode(&wire::ToServer { id, request }), None).unwrap();
            replies.try_iter().filter_map(|message| {
                let Out::Post(0, text, None) = message else { return None };
                wire::decode::<FromServer>(&text).ok()
            }).collect::<Vec<_>>()
        };
        let cell = |owner: &mut Owner, row| {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&0).unwrap();
            entry.with_workbook(&owner.runtime, |_, session| {
                let sheet = session.host().sheets()[0].id();
                let at = calc_host::value::CellKey::new(sheet, row, 4).unwrap();
                let cells = crate::session::project(session, vec![at]);
                crate::session::cell_json(session, &cells[0])["value"]["value"].clone()
            }).unwrap()
        };
        let key = || wire::Request::PressShortcut { key: "^+u".into() };
        let undo = || wire::Request::Intent(wire::Intent::Undo);
        let registered = |messages: &[FromServer], expected: Option<&str>| {
            assert!(messages.iter().any(|message| matches!(message,
                FromServer::Event(wire::Event::CustomUndoChanged(label))
                    if label.as_deref() == expected
            )), "{messages:?}");
        };
        let edit = |owner: &Owner, row, text: &str| {
            let Entry::Legacy(server) = &owner.conns[&1].channels[&0] else { panic!("no workbook") };
            let sheet = server.book().host().sheets()[0].id();
            wire::Request::Intent(wire::Intent::EnterCell {
                at: wire::Key::of(calc_host::value::CellKey::new(sheet, row, 4).unwrap()),
                text: text.into(),
            })
        };
        let request = edit(&owner, 4, "Earlier typing");
        command(&mut owner, 1, request);
        let messages = command(&mut owner, 2, key());
        registered(&messages, Some("Undo witness change"));
        let request = edit(&owner, 5, "Later typing");
        let messages = command(&mut owner, 3, request);
        registered(&messages, None);
        let messages = command(&mut owner, 4, undo());
        registered(&messages, Some("Undo witness change"));
        assert!(cell(&mut owner, 5).is_null());
        assert!(cell(&mut owner, 3).is_null(), "ordinary Undo left the custom command pending");
        let messages = command(&mut owner, 5, undo());
        registered(&messages, None);
        assert_eq!(cell(&mut owner, 3), 1.0);
        command(&mut owner, 6, undo());
        assert_eq!(cell(&mut owner, 3), 1.0, "Undo ran the custom command once");
        assert_eq!(cell(&mut owner, 4), "Earlier typing");

        command(&mut owner, 7, key());
        let messages = command(&mut owner, 8, wire::Request::PressShortcut { key: "^+g".into() });
        registered(&messages, None);
        command(&mut owner, 9, undo());
        assert_eq!(cell(&mut owner, 6), "VBA wrote after OnUndo");

        command(&mut owner, 10, key());
        owner.addin_command(1, 0, AddinCommand::Unload(path)).unwrap();
        command(&mut owner, 11, undo());
        assert_eq!(cell(&mut owner, 3), 1.0, "unloaded callback did not run");
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// Native-only: uses the serve owner and a local Office.js test manifest.
    #[test]
    fn the_workbook_shows_the_serve_macro_level_option() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office-addin/manifest.xml");
        let level = MacroSecurity::Guarded;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[manifest.display().to_string()], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        let Entry::Legacy(server) = &owner.conns[&1].channels[&0] else { panic!("expected a workbook worker") };
        let policy = server.macro_policy();
        assert_eq!(policy.level(), level);
        assert_eq!(policy.pinned().unwrap().label(), "--macro-level");
        assert_eq!(policy.trust_source(), "--macro-level");
    }

    /// Native-only: checks the serve owner that admits local native add-ins.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_native_addin_refusal_names_the_serve_startup_level() {
        let level = MacroSecurity::Off;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let list = owner.addin_command(1, 0, AddinCommand::List).unwrap();
        assert!(!list.native, "the process started Off but advertised native loading");
        assert_eq!(list.vba_levels, [MacroSecurity::Guarded]);
        let refusal = owner.addin_command(1, 0, AddinCommand::Load("probe.xll")).unwrap_err();
        assert_eq!(list.native_load_note.as_deref(), Some(refusal.as_str()));
        assert!(refusal.contains("server started with macro level Off"), "{refusal}");
        assert!(refusal.contains("dnacalc serve --macro-level unguarded"), "{refusal}");
    }

    /// Native-only: runs a recompiled C add-in through serve's add-ins wire commands.
    #[cfg(target_os = "linux")]
    #[test]
    fn serve_loads_and_unloads_native_addin_functions_in_both_workbook_channels() {
        let path = native_addin_fixture::build();
        let path = path.to_str().unwrap();
        let level = MacroSecurity::Unguarded;
        let manifest =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office-addin/manifest.xml");
        let office_path = manifest.to_str().unwrap();
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[office_path.into()], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        owner
            .text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE), None)
            .unwrap();

        let edit = |owner: &mut Owner, channel| {
            let entry = owner
                .conns
                .get_mut(&1)
                .unwrap()
                .channels
                .get_mut(&channel)
                .unwrap();
            entry
                .with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    for (row, formula) in [(1, "=DnaPortableAdd(19,23)"), (2, "=Probe.DOUBLE(21)")]
                    {
                        let at = calc_host::value::CellKey::new(sheet, row, 1).unwrap();
                        let receipt = session.dispatch(calc_host::SkinIntent::EnterCell {
                            at,
                            text: formula.into(),
                        });
                        assert!(receipt.accepted(), "{receipt:?}");
                    }
                })
                .unwrap();
        };
        let check_values = |owner: &mut Owner, native| {
            for _ in 0..32 {
                owner.tick(Duration::from_millis(2));
            }
            for channel in [0, 1] {
                let entry = owner
                    .conns
                    .get_mut(&1)
                    .unwrap()
                    .channels
                    .get_mut(&channel)
                    .unwrap();
                entry
                    .with_workbook(&owner.runtime, |_, session| {
                        let sheet = session.host().sheets()[0].id();
                        let addresses = [1, 2]
                            .map(|row| calc_host::value::CellKey::new(sheet, row, 1).unwrap());
                        let cells = crate::session::project(session, addresses.to_vec());
                        let numbers: Vec<_> = cells
                            .iter()
                            .map(|cell| match cell.value() {
                                calc_host::ProjectedValue::Calculated { value, .. } => {
                                    value.as_number()
                                }
                                other => panic!("expected a calculated formula, got {other:?}"),
                            })
                            .collect();
                        assert_eq!(numbers, [native, Some(42.0)]);
                    })
                    .unwrap();
            }
        };
        for channel in [0, 1] {
            edit(&mut owner, channel);
        }
        check_values(&mut owner, None);

        for (id, request, loaded) in [
            (1, wire::Request::LoadAddin { path: path.into() }, true),
            (2, wire::Request::UnloadAddin { path: path.into() }, false),
        ] {
            owner
                .text(1, &wire::encode(&wire::ToServer { id, request }), None)
                .unwrap();
            let reply = replies.try_iter().find_map(|reply| {
                let Out::Post(0, text, None) = reply else {
                    return None;
                };
                let reply = wire::decode::<FromServer>(&text).ok()?;
                matches!(reply, FromServer::Reply { id: reply_id, .. } | FromServer::Failed { id: Some(reply_id), .. } if reply_id == id).then_some(reply)
            }).expect("add-in command replied");
            let FromServer::Reply {
                reply: wire::Reply::Addins(addins),
                ..
            } = reply
            else {
                panic!("expected add-in inventory, got {reply:?}");
            };
            assert!(addins.native);
            assert_eq!(addins.loaded.len(), 1 + usize::from(loaded));
            assert_eq!(addins.loaded[0].path, office_path);
            let native = addins.loaded.iter().find(|addin| addin.path == path);
            assert_eq!(native.is_some(), loaded);
            if let Some(addin) = native {
                assert!(addin.functions.iter().any(|name| name == "DnaPortableAdd"));
            }
            check_values(&mut owner, loaded.then_some(42.0));
        }
    }

    /// Native-only: loads the Excel-DNA Linux build (EXCELDNA_LINUX_BUILD) and starts CoreCLR. An Excel-DNA add-in's
    /// values update live in both workbook channels (dc-53y8x): `ExcelAsyncUtil.Observe` ticks and an
    /// `ExcelAsyncUtil.Run` result arrive through the add-in set's RTD client on the owner's ticks, with no page request.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the Excel-DNA Linux build: EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
    fn serve_shows_excel_dna_values_live_in_both_workbook_channels() {
        let build = std::path::PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
        let xll = build.join("ExcelDnaTest.xll").display().to_string();
        let level = MacroSecurity::Unguarded;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[xll], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE), None).unwrap();
        let cells = |owner: &mut Owner, channel: u32| -> Vec<String> {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
            entry
                .with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let at: Vec<_> = (1..=3).map(|row| calc_host::value::CellKey::new(sheet, row, 1).unwrap()).collect();
                    crate::session::project(session, at)
                        .iter()
                        .map(|cell| match cell.value() {
                            calc_host::ProjectedValue::Calculated { value, .. } => crate::session::value_json(value).to_string(),
                            other => format!("{other:?}"),
                        })
                        .collect()
                })
                .unwrap()
        };
        for channel in [0, 1] {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
            entry
                .with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    for (row, formula) in [(1, "=DnaTicks(300,4)"), (2, "=DnaRunDouble(21)"), (3, "=DnaAdd(2,3)")] {
                        let at = calc_host::value::CellKey::new(sheet, row, 1).unwrap();
                        let receipt = session.dispatch(calc_host::SkinIntent::EnterCell { at, text: formula.into() });
                        assert!(receipt.accepted(), "{receipt:?}");
                    }
                })
                .unwrap();
        }
        let first: Vec<_> = [0, 1].map(|channel| cells(&mut owner, channel)).into();
        let done = |values: &[String]| {
            values[0].contains("4.0") && values[1].contains("42.0") && values[2].contains("5.0")
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut seen: Vec<Vec<Vec<String>>> = vec![Vec::new(), Vec::new()];
        loop {
            owner.tick(Duration::from_millis(20));
            std::thread::sleep(Duration::from_millis(20));
            let now: Vec<_> = [0, 1].map(|channel| cells(&mut owner, channel)).into();
            for channel in 0..2 {
                if seen[channel].last() != Some(&now[channel]) {
                    seen[channel].push(now[channel].clone());
                }
            }
            if now.iter().all(|values| done(values)) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no live values: first {first:?}, seen {seen:?}");
        }
        for channel in 0..2 {
            // Each channel showed #N/A while the observable and the Run call were pending, then their values.
            assert!(first[channel][0].contains("NA") && first[channel][1].contains("NA"), "{first:?}");
            eprintln!("channel {channel}: {:?}", seen[channel]);
        }
    }

    /// Native-only: loads the AsyncAwaitMacro sample of the Excel-DNA Linux build (EXCELDNA_LINUX_BUILD/samples, from
    /// migration/exceldna-linux/samples.py) and starts CoreCLR. Its command queues macros that write cells through
    /// ExcelDnaUtil.Application; the owner runs them when idle and the writes land in the active workbook (dc-gn3uh).
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the Excel-DNA Linux build and its AsyncAwaitMacro sample: EXCELDNA_LINUX_BUILD"]
    fn serve_enters_what_an_excel_dna_macro_writes_into_the_active_workbook() {
        let build = std::path::PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
        let xll = build.join("samples/AsyncAwaitMacro/bin/packed/AsyncAwaitMacro.xll").display().to_string();
        let level = MacroSecurity::Unguarded;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[xll], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, "hello", None).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE), None).unwrap();
        // The person works in the skin channel: its workbook is the active one.
        owner.active = Some((1, 1));
        owner.addins.run_command("DumpDataSlowly").unwrap();
        let shown = |owner: &mut Owner, channel: u32, row: u32| -> String {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
            entry
                .with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let at = calc_host::value::CellKey::new(sheet, row, 1).unwrap();
                    match crate::session::project(session, vec![at])[0].value() {
                        calc_host::ProjectedValue::Literal(value) | calc_host::ProjectedValue::Calculated { value, .. } => {
                            crate::session::value_json(value)["value"].as_str().unwrap_or_default().to_owned()
                        }
                        _ => String::new(),
                    }
                })
                .unwrap()
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !(shown(&mut owner, 1, 1).starts_with("> ") && shown(&mut owner, 1, 2).starts_with("> ")) {
            assert!(std::time::Instant::now() < deadline, "the macro's writes did not arrive");
            owner.tick(Duration::from_millis(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(shown(&mut owner, 0, 1), "", "the other channel's workbook is not written");
    }

    /// Native-only: runs the same native workbook code and opens a new authored package.
    #[test]
    fn serve_retains_office_functions_when_the_skin_opens_a_workbook() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/office-addin/manifest.xml");
        let level = MacroSecurity::Guarded;
        let addins = ApplicationAddins::load(&[manifest.display().to_string()], level, &NO_DOCUMENT).unwrap();
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins,
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let Entry::Skin(skin, _) = owner.open_skin().unwrap() else {
            panic!("expected a skin channel");
        };
        let open = calc_skin::Envelope::new(
            1,
            calc_skin::Message::WorkbookRequest(calc_skin::WorkbookRequest::Open {
                name: "office-test.xlsx".into(),
            }),
        );
        let packets = skin.handle_text(
            &serde_json::to_string(&open).unwrap(),
            Some(calc_host::blank_package()),
        );
        let reply: calc_skin::Envelope = serde_json::from_str(&packets[0].0).unwrap();
        assert!(matches!(
            reply.message,
            calc_skin::Message::WorkbookReply(calc_skin::WorkbookReply::Stamp(_))
        ));
        skin.host().with_session(calc_skin::SelectionCause::Open, |session| {
            let sheet = session.host().sheets()[0].id();
            let at = calc_host::value::CellKey::new(sheet, 1, 1).unwrap();
            let edit = session.dispatch(calc_host::SkinIntent::EnterCell {
                at,
                text: "=Probe.DOUBLE(21)".into(),
            });
            assert!(edit.accepted(), "{edit:?}");
            crate::session::recalculate(session).map_err(|error| error.message).unwrap();
            let cells = crate::session::project(session, vec![at]);
            assert!(matches!(
                cells[0].value(),
                calc_host::ProjectedValue::Calculated { value, .. } if value.as_number() == Some(42.0)
            ), "{:?}", cells[0].value());
        });
    }

    /// Classic's workbook in serve formats and parses with en-US settings and tells the time, as
    /// the program's Classic and the old page's channels do (dc-56dmz).
    #[test]
    fn dc_56dmz_serve_classic_has_regional_settings_and_a_clock() {
        let level = MacroSecurity::Guarded;
        let mut owner = Owner {
            vba: VbaAddins::default(),
            runtime: calc_host::automation::HostRuntime::new(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
            level,
            active: None,
            bound: None,
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let Entry::Skin(skin, _) = owner.open_skin().unwrap() else {
            panic!("expected a skin channel");
        };
        skin.host().with_session(calc_skin::SelectionCause::Open, |session| {
            let sheet = session.host().sheets()[0].id();
            let cell = |row| calc_host::value::CellKey::new(sheet, row, 1).unwrap();
            for (row, text) in [(1, "=TEXT(1234.5,\"#,##0.00\")"), (2, "=VALUE(\"1,234.5\")"), (3, "=NOW()")] {
                let edit = session.dispatch(calc_host::SkinIntent::EnterCell { at: cell(row), text: text.into() });
                assert!(edit.accepted(), "{text}: {edit:?}");
            }
            crate::session::recalculate(session).map_err(|error| error.message).unwrap();
            let cells = crate::session::project(session, vec![cell(1), cell(2), cell(3)]);
            let value = |index: usize| match cells[index].value() {
                calc_host::ProjectedValue::Calculated { value, .. } => value.clone(),
                other => panic!("row {}: {other:?}", index + 1),
            };
            assert_eq!(value(0).as_text().map(|text| text.to_string_lossy()).as_deref(), Some("1,234.50"));
            assert_eq!(value(1).as_number(), Some(1234.5));
            let now = value(2).as_number().expect("NOW is a number");
            let runner = crate::session::clock_now();
            assert!((now - runner).abs() < 1.0, "NOW {now} against the runner's clock {runner}");
        });
    }

    /// Native-only: real loopback socket with an authored Office add-in.
    #[test]
    fn serve_office_channel_runs_batches_on_its_workbook() {
        for hello in ["hello", calc_skin_host::SKIN_HANDSHAKE] {
            office_channel_case(hello);
        }
    }

    fn office_channel_case(hello: &str) {
        let addin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/office-addin/manifest.xml");
        let runner = Runner::bind_with_addins(
            Assets::parse(&assets::pack(&[("index.html".into(), b"<title>test</title>".to_vec())])).unwrap(),
            0,
            vec![addin.display().to_string()],
            MacroSecurity::Guarded,
        ).unwrap();
        let thread = start(&runner);
        let mut request = format!("ws://{}{}socket", runner.policy.authority, runner.policy.prefix)
            .into_client_request().unwrap();
        request.headers_mut().insert("Origin", runner.policy.origin.parse().unwrap());
        let (mut socket, _) = tungstenite::connect(request).unwrap();
        if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        }
        let send = |socket: &mut WebSocket<_>, channel, message: &str| {
            socket.send(Message::Text(format!("@{channel}\u{2}{message}").into())).unwrap();
        };
        let receive_office = |socket: &mut WebSocket<_>| loop {
            let Message::Text(packet) = socket.read().expect("expected an Office channel reply") else {
                continue;
            };
            if let Some(packet) = packet.strip_prefix("@1\u{2}") {
                break serde_json::from_str::<serde_json::Value>(packet).unwrap();
            }
        };
        send(&mut socket, 0, hello);
        send(&mut socket, 1, r#"hello:office:{"workbook":0,"addin":"90000000-0000-0000-0000-000000000003"}"#);
        let opened = receive_office(&mut socket);
        assert_eq!(opened, serde_json::json!({"OfficeOpened": true}));
        let request = serde_json::json!({"id": 1, "request": {"AutomationBatch": {
            "batch_id": 1, "context": 1, "final_release": true, "ops": [
                {"op": "root", "name": "workbook", "out": 1},
                {"op": "get", "target": 1, "name": "worksheets", "out": 2},
                {"op": "call", "target": 2, "name": "getItem", "out": 3, "args": [{"t":"text", "v":"Sheet1"}]},
                {"op": "subscribe", "target": 3, "subscription": 19, "event": "changed"},
                {"op": "call", "target": 3, "name": "getRange", "out": 4, "args": [{"t":"text", "v":"A1"}]},
                {"op": "set", "target": 4, "name": "values", "value": {"t":"i4","v":17}},
                {"op": "load", "target": 4, "props": ["values"]}
            ]
        }}});
        send(&mut socket, 1, &request.to_string());
        let answer = receive_office(&mut socket);
        let batch = &answer["Reply"]["reply"]["AutomationBatch"];
        assert!(batch["error"].is_null(), "{answer}");
        assert_eq!(batch["results"][6]["loaded"][0][1], serde_json::json!({"t":"r8","bits":"4031000000000000"}));
        let changed = receive_office(&mut socket);
        assert_eq!(
            changed["Event"]["AutomationEvent"]["kind"]["Changed"]["address"]["v"],
            "$A$1",
            "{changed}"
        );
        assert_eq!(changed["Event"]["AutomationEvent"]["subscriptions"], serde_json::json!([19]));
        send(&mut socket, 1, &request.to_string());
        let replay = loop {
            let reply = receive_office(&mut socket);
            if reply.get("Event").is_none() {
                break reply;
            }
        };
        assert_eq!(replay["Reply"]["reply"]["AutomationBatch"]["error"]["code"], "GeneralException");

        send(&mut socket, 0, "bye");
        send(&mut socket, 0, hello);
        send(&mut socket, 1, &request.to_string());
        let closed = receive_office(&mut socket);
        let error = &closed["Reply"]["reply"]["AutomationBatch"]["error"];
        assert_eq!(error["code"], "InvalidObjectPath");

        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    /// Native-only: level-1 skin pages talk calc-skin envelopes and binary tile frames over the native carrier.
    #[test]
    fn websocket_level_one_skin_packets_decode_with_schema_stamp_and_tiles() {
        let runner = runner();
        let thread = start(&runner);
        let mut request = format!(
            "ws://{}{}socket",
            runner.policy.authority, runner.policy.prefix
        )
        .into_client_request()
        .unwrap();
        request
            .headers_mut()
            .insert("Origin", runner.policy.origin.parse().unwrap());
        let (mut socket, _) = tungstenite::connect(request)
            .unwrap_or_else(|_| panic!("local WebSocket handshake failed"));
        if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
        }
        // First reproduce what happens when a level-1 skin packet is sent on a fresh channel:
        // every packet the native carrier returns must decode through calc_skin::decode (schema: 1).
        socket
            .send(Message::Text("hello:skin-v1".into()))
            .unwrap();
        let budget = calc_skin::Budget {
            cells: 1024,
            nodes: 1024,
            edges: 1024,
            bytes: 256 * 1024,
            millis: 1000,
        };
        let ask = calc_skin::Envelope::new(
            1,
            calc_skin::Message::WorkbookRequest(calc_skin::WorkbookRequest::Ask {
                query: calc_skin::WorkbookQuery::Summary,
                budget: budget.clone(),
            }),
        );
        socket
            .send(Message::Text(serde_json::to_string(&ask).unwrap().into()))
            .unwrap();
        let read_packet = |socket: &mut WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>| {
            let Message::Text(raw) = socket.read().expect("expected carrier packet") else {
                panic!("expected text frame");
            };
            let (control, bytes) = match raw.split_once('\u{1}') {
                Some((control, bytes)) => (control, Some(STANDARD.decode(bytes).unwrap())),
                None => (raw.as_str(), None),
            };
            calc_skin::decode(control.as_bytes(), bytes)
                .unwrap_or_else(|err| panic!("failed to decode carrier packet `{control}`: {err:?}"))
        };
        let reply = read_packet(&mut socket);
        assert_eq!(reply.envelope.schema, calc_skin::SCHEMA_VERSION);
        assert_eq!(reply.envelope.request, 1);
        let summary: calc_skin::WorkbookSummary = match reply.envelope.message {
            calc_skin::Message::WorkbookReply(calc_skin::WorkbookReply::Answer(answer)) => {
                serde_json::from_value(answer.body).unwrap()
            }
            other => panic!("expected Summary answer, got {other:?}"),
        };
        assert!(matches!(read_packet(&mut socket).envelope.message, calc_skin::Message::Frame(_)));
        runner.policy.owner.lock().unwrap().send(ToOwner::StatusBar("Loopback status".into())).unwrap();
        let frame = read_packet(&mut socket);
        assert_eq!(frame.envelope.request, 0);
        let calc_skin::Message::Frame(body) = frame.envelope.message else {
            panic!("expected a runtime status frame")
        };
        assert!(body.events.iter().any(|event| matches!(event,
            calc_skin::Event::StatusBar { text: Some(text) } if text == "Loopback status")));

        let sheet = summary.sheets[0].sheet;
        let watch = calc_skin::Envelope::new(
            2,
            calc_skin::Message::WorkbookRequest(calc_skin::WorkbookRequest::Watch {
                query: calc_skin::WorkbookQuery::Cells {
                    interest: calc_skin::Interest::Area(calc_skin::grid::Area(
                        calc_skin::grid::Key(sheet.0, sheet.1, 1, 1),
                        calc_skin::grid::Key(sheet.0, sheet.1, 4, 4),
                    )),
                },
                budget,
            }),
        );
        socket
            .send(Message::Text(serde_json::to_string(&watch).unwrap().into()))
            .unwrap();
        let mut saw_watching = false;
        let mut saw_tile = false;
        let mut saw_frame = false;
        for _ in 0..8 {
            let packet = read_packet(&mut socket);
            match packet.envelope.message {
                calc_skin::Message::WorkbookReply(calc_skin::WorkbookReply::Watching(_)) => {
                    saw_watching = true;
                }
                calc_skin::Message::Tile(_) => {
                    assert!(
                        packet.bytes.as_ref().is_some_and(|b| !b.is_empty()),
                        "tile packet must carry binary bytes"
                    );
                    saw_tile = true;
                }
                calc_skin::Message::Frame(_) => {
                    saw_frame = true;
                }
                other => panic!("unexpected packet: {other:?}"),
            }
            if saw_watching && saw_tile && saw_frame {
                break;
            }
        }
        assert!(saw_watching && saw_tile && saw_frame, "missing reply/tile/frame: watching={saw_watching} tile={saw_tile} frame={saw_frame}");
        socket.send(Message::Text("bye".into())).unwrap();
        socket.close(None).unwrap();
        thread.join().unwrap();
    }

    /// Native-only: command-line refusals and the optional page block are native executable inputs.
    #[test]
    fn serve_rejects_options_and_reads_a_packaged_page() {
        for args in [
            vec!["--port", "65536"],
            vec!["--port"],
            vec!["--host", "0.0.0.0"],
            vec!["book.xlsx"],
        ] {
            let args = args.into_iter().map(str::to_owned).collect::<Vec<_>>();
            assert!(run(&args, &mut Vec::new()).is_err());
        }
        if !PAGE.is_empty() {
            assert!(Assets::parse(PAGE).unwrap().get("index.html").is_some());
        }
    }

    /// Native-only: requests the mounted add-in from the loopback HTTP listener.
    #[test]
    fn serve_office_pane_resources_are_scoped() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/office-addin/manifest.xml");
        let page = Assets::parse(&assets::pack(&[(
            "index.html".into(),
            b"<script type=\"module\" src=\"boot.js\"></script>".to_vec(),
        )])).unwrap();
        let runner = Runner::bind_with_addins(
            page, 0, vec![manifest.display().to_string()], MacroSecurity::Guarded,
        ).unwrap();
        let policy = &runner.policy;
        let response = http(&runner, &format!("{}office-addins.json", policy.prefix), &policy.authority, "");
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        let (_, json) = response.split_once("\r\n\r\n").unwrap();
        let list: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(list[0]["commands"][0]["function"], "refresh");
        assert_eq!(list[0]["commands"][0]["page"], list[0]["pane"]);
        let pane = list[0]["pane"].as_str().unwrap();
        let response = http(&runner, pane, &policy.authority, "Sec-Fetch-Dest: iframe\r\n");
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("sandbox allow-scripts"));
        assert!(response.contains("connect-src 'none'"));
        assert!(response.contains("Fill B1"));
    }

    /// Native-only: resolves the local entry resources of a unified Office add-in.
    #[test]
    fn serve_office_commands_keep_their_own_runtimes() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/office-addin/commands.json");
        let addins = crate::office_addins::OfficeAddins::load(&[manifest.display().to_string()], MacroSecurity::Guarded).unwrap();
        let page = OfficePage::new(&addins.loaded).unwrap();
        let config: serde_json::Value = serde_json::from_slice(&page.index).unwrap();
        let commands = config[0]["commands"].as_array().unwrap();
        let origin = "http://127.0.0.1:1234";
        assert!(commands[0]["page"].as_str().unwrap().ends_with("/pane.html"));
        let script_page = commands[1]["page"].as_str().unwrap();
        let entry = page.asset(script_page, origin).unwrap();
        assert!(String::from_utf8(entry.body).unwrap().contains("/commands.js"));
    }
}

fn log_form_failure(reason: &str) {
    eprintln!("dnacalc serve: UserForm: {reason}");
}
