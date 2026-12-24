//! Loopback browser carrier for Classic's native workbooks (dc-icq4.4): each page worker's skin
//! channel is a workbook of the one runtime on the owner thread.
//! The URL is a per-run capability: never include request paths in diagnostics.
use crate::application_addins::{ApplicationAddins, load_vba, vba_path};
use calc_host_vba::VbaAddins;
use calc_skin_host::AddinDesk;
use crate::office_page::{self, OfficePage};
use base64::{Engine, engine::general_purpose::STANDARD};
use calc_addin_host::Document;
use calc_macro_security::{MacroPolicy, MacroSecurity, SERVE_MACRO_LEVEL_FLAG};
use calc_platform_desktop::assets::{self, Assets};
use calc_platform_desktop::loopback::{read_header, secret};
use std::{
    collections::BTreeMap,
    io::Write,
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

mod agent;
mod together;
mod userforms;

const BRIDGE: &str = include_str!("../../dna-calc-preview/web/desktop-bridge.js");
/// The mark of a UserForm message on the socket, both ways (the page's userform.js, dc-3ir9d).
const FORM_MARK: &str = "@form\u{2}";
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
    let mut deployment = None;
    let mut addins = Vec::new();
    let mut locale = None;
    // Without the option the level is Off and the person may choose Guarded in the page.
    let mut policy = MacroPolicy::default();
    let mut together = None::<together::Invitation>;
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
            "--deployment" => deployment = Some(args.next().ok_or("--deployment needs a file")?),
            "--locale" => locale = Some(args.next().ok_or("--locale needs a culture such as en-US")?),
            "--together" => drop(together.get_or_insert_default()),
            "--open" => {
                let path = args.next().ok_or("--open needs a workbook")?;
                let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
                together.get_or_insert_default().file = Some((crate::session::file_name(path), bytes));
            }
            "--game" => together.get_or_insert_default().game = true,
            "--robot" => together.get_or_insert_default().robot = true,
            "--show" => {
                let names = args.next().ok_or("--show needs names, such as Ada,Ben")?;
                together.get_or_insert_default().show = names.split(',').map(str::to_owned).collect();
            }
            "--addin" => addins.push(args.next().ok_or("--addin needs a file")?.clone()),
            SERVE_MACRO_LEVEL_FLAG => {
                let value = args.next().ok_or("--macro-level needs off, guarded or unguarded")?;
                let level = MacroSecurity::parse(value)
                    .ok_or_else(|| format!("--macro-level {value:?}: expected off, guarded or unguarded"))?;
                policy = MacroPolicy::pinned_for_serve(level);
            }
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    let regional = regional_options(locale.map(String::as_str))?;
    ApplicationAddins::admit(&addins, policy.level())?;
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
    let deployment = calc_platform_desktop::deployment::read(deployment.map(Path::new))?;
    let show = together.as_ref().map(|together| together.show.clone()).unwrap_or_default();
    let mut runner = Runner::bind_with_addins(page, port, addins, policy, regional, together)?;
    if let Some(source) = deployment {
        runner.deploy(&source)?;
    }
    writeln!(
        out,
        "Open {} in your browser; Ctrl+C stops the server.",
        runner.url()
    )
    .map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    together::show(&runner.url(), &show);
    runner.run()
}

/// The part of an address that nobody can guess.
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
    /// The installation's deployment as the start page carries it, or nothing.
    deployment: String,
    /// Whether every page shows the one workbook of this server (together.rs).
    together: bool,
    office: OfficePage,
    /// Sender to the owner thread that holds the one runtime.
    owner: Mutex<mpsc::Sender<ToOwner>>,
    /// Input to a UserForm: it bypasses the owner's inbox, which a modal form's macro holds.
    forms: Mutex<mpsc::Sender<String>>,
}

impl Runner {
    pub fn bind(page: Assets, port: u16) -> Result<Self, String> {
        Self::bind_with_addins(page, port, Vec::new(), MacroPolicy::default(), regional_options(None)?, None)
    }

    /// Every window this server starts follows the deployment.
    fn deploy(&mut self, source: &str) -> Result<(), String> {
        dna_skin_runtime::workspace::Deployment::parse(source).map_err(|reason| format!("the deployment: {reason}"))?;
        let policy = Arc::get_mut(&mut self.policy).ok_or("the server is running")?;
        policy.deployment = dna_skin_runtime::workspace::page_block(source);
        Ok(())
    }

    fn bind_with_addins(
        page: Assets,
        port: u16,
        paths: Vec<String>,
        policy: MacroPolicy,
        regional: calc_host::HostOptions,
        invitation: Option<together::Invitation>,
    ) -> Result<Self, String> {
        let together = invitation.is_some();
        let level = policy.level();
        if page.get("index.html").is_none() {
            return Err("the page has no index.html".into());
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| e.to_string())?;
        let authority = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        let token = secret()?;
        let agents = format!("http://{authority}{}", agent::PATH);
        let (owner, inbox) = mpsc::channel();
        let (forms, form_inputs) = mpsc::channel();
        let (ready, startup) = mpsc::sync_channel(0);
        std::thread::Builder::new()
            .name("dnacalc-runtime".into())
            .stack_size(STACK)
            .spawn(move || {
                calc_host::use_deep_stack_evaluation();
                calc_host_vba::calcforms::set_text_shaper(Some(Arc::new(calc_host_vba::calcforms::PageLetters)));
                let startup = (|| {
                    let runtime = calc_host::automation::HostRuntime::new();
                    // The add-ins load before the first workbook.
                    runtime.set_regional_options(&regional);
                    runtime.set_scheduled_macro_clock(calc_host_vba::files::native_vba_clock());
                    let addins = ApplicationAddins::load(&paths, level, &NO_DOCUMENT)?;
                    let mut vba = VbaAddins::default();
                    for path in paths.iter().filter(|path| vba_path(path)) {
                        load_vba(&mut vba, path, &calc_host_vba::Placement::new_book_in(&runtime), level, addins.functions(), crate::session::MAX_VBA_STEPS)?;
                    }
                    let office = OfficePage::new(&addins.office.loaded)?;
                    Ok::<_, String>((runtime, addins, vba, office))
                })();
                match startup {
                    Ok((runtime, addins, vba, office)) => {
                        if ready.send(Ok(office)).is_ok() {
                            Owner::run(inbox, runtime, addins, vba, policy, userforms::BrowserForms::new(form_inputs), agents, invitation);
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
                deployment: String::new(),
                together,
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

/// The worksheet's characters: drawn by Windows there, elsewhere from the font files of this computer.
#[cfg(windows)]
fn characters(wanted: &calc_glyphs::Wanted) -> Option<calc_glyphs::Set> {
    calc_platform_desktop::characters::draw(wanted)
}

#[cfg(not(windows))]
fn characters(wanted: &calc_glyphs::Wanted) -> Option<calc_glyphs::Set> {
    static FONTS: Mutex<Option<calc_grid_draw::Fonts>> = Mutex::new(None);
    let mut fonts = FONTS.lock().ok()?;
    if fonts.is_none() {
        *fonts = crate::print::fonts().ok();
    }
    fonts.as_ref()?.characters(wanted)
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
    // The WebSocket decoder must see every byte after the header.
    let header = read_header(&mut stream)?;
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
    if path.starts_with(agent::PATH) {
        return agent::connection(stream, &request, complete, policy);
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
    let (name, query) = name.unwrap().split_once('?').unwrap_or((name.unwrap(), ""));
    if name == "characters" {
        let set = calc_glyphs::Wanted::parse(query).and_then(|wanted| characters(&wanted));
        return match &set {
            Some(set) => response(&mut stream, "200 OK", "application/octet-stream", &set.write(), policy),
            None => response(&mut stream, "404 Not Found", "text/plain", b"Not found", policy),
        }.map_err(|e| e.to_string());
    }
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
        } else if name == "together.js" && policy.together {
            together::SCRIPT.as_bytes()
        } else if name == "together.css" && policy.together {
            together::STYLE.as_bytes()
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
                let together = if policy.together {
                    "<link rel=\"stylesheet\" href=\"together.css\">\n<script src=\"together.js\" defer></script>\n"
                } else {
                    ""
                };
                let bridge = format!(concat!(
                    "{deployment}<script src=\"desktop-bridge.js\" data-dnacalc-socket=\"socket\"></script>\n",
                    "{office}{together}<script type=\"module\""
                ), deployment = policy.deployment, office = office, together = together);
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

/// The regional settings of every workbook of this process: `--locale`'s, or else this computer's. The page is open
/// only to this computer, and the add-ins and the pages' workbooks share one runtime, so the browser is not asked.
fn regional_options(locale: Option<&str>) -> Result<calc_host::HostOptions, String> {
    if let Some(name) = locale {
        let known = calc_host::FormatProfile::for_culture(name)
            .ok_or_else(|| format!("--locale {name:?} is not a culture this build knows"))?;
        return Ok(calc_host::HostOptions { locale: Some(known), ..calc_host::HostOptions::default() });
    }
    let region = calc_addin_host::Region::of_this_computer();
    Ok(calc_host::HostOptions {
        locale: Some(region.profile()),
        time_leading_zero: region.time_leading_zero,
        ..calc_host::HostOptions::default()
    })
}

/// An Office add-in's channel, and that of the workbook it works on.
struct OfficeChannel {
    parent: u32,
    connection: calc_skin_host::OfficeConnection,
}

enum Entry {
    /// A skin channel and the runtime workbook it is attached to.
    Skin(calc_skin_host::WireSession, u64),
    Office(OfficeChannel),
}

impl Entry {
    fn workbook_incarnation(&self, runtime: &calc_host::automation::HostRuntime) -> Option<calc_skin::WorkbookId> {
        match self {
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
            Self::Skin(skin, _) => Some(skin.host().with_session(
                calc_skin::SelectionCause::Macro { procedure: "Office.js".into() },
                |session| call(runtime, session),
            )),
            Self::Office(_) => None,
        }
    }

    fn workbook_posts(&mut self, posts: &mut Packets) -> Result<(), String> {
        match self {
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
    /// Who is where in the shared workbook (together.rs).
    Room(String),
    /// Nothing to send: whether the connection still listens.
    Probe,
    Fail(String),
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
    /// A message of an agent to the door with this address. `None` says the agent has gone.
    Agent(String, Option<calc_skin_host::AgentMessage>, bool, mpsc::Sender<calc_skin_host::AgentReply>),
    Join(u64, mpsc::Sender<Out>),
    Text(u64, String),
    Leave(u64),
    #[cfg(test)]
    Books(mpsc::Sender<Vec<(u64, bool)>>),
    #[cfg(test)]
    StatusBar(String),
}

struct Conn {
    out: mpsc::Sender<Out>,
    channels: BTreeMap<u32, Entry>,
}

/// The one runtime of this `serve` process. `HostRuntime` is not `Send`, so it lives on one owner thread;
/// connection threads own only their sockets and exchange text frames and packets with it by channel
/// (HOST_LAYERS 4.9). Each skin channel is its own workbook in that runtime: tabs stay isolated (5.7).
struct Owner {
    runtime: Rc<calc_host::automation::HostRuntime>,
    conns: BTreeMap<u64, Conn>,
    addins: ApplicationAddins,
    vba: VbaAddins,
    /// What the pages see of the add-ins, and what a person asks of them there.
    desk: Rc<AddinDesk>,
    /// The macro level of every workbook: the operator's pin, or Off for the person to choose per page.
    policy: MacroPolicy,
    /// The workbook channel the person last acted in, or last opened: the channel of the runtime's active
    /// workbook, where an add-in's macros write (dc-gn3uh, dc-5rokn).
    active: Option<(u64, u32)>,
    /// What the commands of the native add-ins keep between their runs.
    macros: calc_skin_host::AddinMacros,
    /// The channel whose sheets the add-ins' C API was last given.
    bound: Option<(u64, u32)>,
    /// The page that draws a macro's UserForms.
    forms: userforms::BrowserForms,
    /// Where the doors for agents are, without the secret of each.
    agents: String,
    /// What a shared workbook was asked to hold, and the workbook with its people once somebody came.
    invitation: Option<together::Invitation>,
    room: Option<together::Room>,
    /// How long the pages' calculations keep this thread at a time.
    pace: calc_skin_host::Pace,
}

/// The list of add-ins that starts with what `--addin` loaded.
fn startup_desk(vba: &VbaAddins, addins: &ApplicationAddins) -> Rc<AddinDesk> {
    let desk = AddinDesk::new(calc_skin_host::page_addin_routes());
    for addin in vba.iter() {
        desk.set(startup_addin(calc_skin::AddinKind::Vba, addin.key(), calc_skin_host::vba_addin_features(addin)));
    }
    for (kind, path, features) in addins.others() {
        desk.set(startup_addin(kind, &path, features));
    }
    desk
}

fn startup_addin(kind: calc_skin::AddinKind, path: &str, features: calc_skin::AddinFeatures) -> calc_skin::AddinSummary {
    let name = crate::session::file_name(path);
    calc_skin::AddinSummary {
        id: path.into(),
        kind,
        label: name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).into(),
        state: calc_skin::AddinState::Loaded,
        origin: calc_skin::AddinOrigin::Startup,
        place: path.into(),
        features,
        approval: None,
        error: None,
        notes: Vec::new(),
    }
}

/// What a page can ask of the add-ins of `dnacalc serve`: VBA add-ins of its own, and the commands of the ones that
/// `--addin` loaded.
struct ServedAddins<'a> {
    page: calc_skin_host::PageAddins<'a>,
    conns: &'a BTreeMap<u64, Conn>,
    addins: &'a ApplicationAddins,
    macros: &'a calc_skin_host::AddinMacros,
}

impl calc_skin_host::AddinProvider for ServedAddins<'_> {
    fn browse(&mut self) -> Result<Option<calc_skin::AddinSummary>, String> {
        self.page.browse()
    }

    fn load(&mut self, load: calc_skin_host::AddinLoad<'_>) -> calc_skin_host::AddinLoaded {
        self.page.load(load)
    }

    fn unload(&mut self, addin: &calc_skin::AddinSummary) -> calc_skin_host::AddinUnloaded {
        self.page.unload(addin)
    }

    fn run(&mut self, addin: &calc_skin::AddinSummary, command: &str, workbook: calc_skin::WorkbookId) -> Result<(), String> {
        let hosts = self.conns.values().flat_map(|conn| conn.channels.values()).filter_map(|entry| match entry {
            Entry::Skin(skin, _) => Some(skin.host()),
            Entry::Office(_) => None,
        });
        let host = hosts.into_iter().find(|host| host.workbook() == workbook).ok_or("The workbook it was asked for is closed.")?;
        self.macros.run(host, Some(&addin.id), command, |workbook| self.addins.run_command_on(command, workbook))
    }
}

impl Owner {
    fn run(
        rx: mpsc::Receiver<ToOwner>,
        runtime: Rc<calc_host::automation::HostRuntime>,
        addins: ApplicationAddins,
        vba: VbaAddins,
        policy: MacroPolicy,
        forms: userforms::BrowserForms,
        agents: String,
        invitation: Option<together::Invitation>,
    ) {
        calc_host_vba::userforms::set_form_presenter(Some(Rc::new(forms.presenter())));
        let mut owner = Owner {
            runtime,
            conns: BTreeMap::new(),
            desk: startup_desk(&vba, &addins),
            addins,
            vba,
            policy,
            active: None,
            bound: None,
            macros: Default::default(),
            forms,
            agents,
            invitation,
            room: None,
            pace: Default::default(),
        };
        let mut last_tick = std::time::Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(2)) {
                Ok(message) => owner.handle(message),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if let Err(reason) = owner.serve_forms() {
                log_form_failure(&reason);
            }
            let elapsed = last_tick.elapsed();
            if elapsed >= Duration::from_millis(2) {
                last_tick = std::time::Instant::now();
                owner.tick(elapsed);
            }
        }
    }

    /// The person's input reaches the forms: the macro of a modal form goes on with it, and
    /// while no macro runs the modeless forms take theirs.
    fn serve_forms(&self) -> Result<(), String> {
        if !self.forms.came() {
            return Ok(());
        }
        // Only the workbook window whose macro waits can take it on.
        let skins = self.conns.values().flat_map(|conn| conn.channels.values()).filter_map(|entry| match entry {
            Entry::Skin(skin, book) => Some((skin, Some(*book) == self.runtime.active_workbook())),
            Entry::Office(_) => None,
        });
        let (active, others): (Vec<_>, Vec<_>) = skins.partition(|(_, active)| *active);
        for (skin, _) in active.into_iter().chain(others) {
            if skin.host().form_input_came()? {
                break;
            }
        }
        Ok(())
    }

    fn handle(&mut self, message: ToOwner) {
        match message {
            ToOwner::Join(id, out) => {
                self.conns.insert(id, Conn { out, channels: BTreeMap::new() });
            }
            ToOwner::Leave(id) => {
                if let Some(conn) = self.conns.remove(&id) {
                    for (channel, entry) in conn.channels {
                        self.left_together((id, channel));
                        self.release(entry);
                    }
                    self.follow_active();
                }
            }
            ToOwner::Agent(address, message, last, reply) => {
                let _ = reply.send(self.agent(&address, message, last));
            }
            ToOwner::Text(id, text) => {
                if let Err(reason) = self.text(id, &text)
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

    fn agent(&self, address: &str, message: Option<calc_skin_host::AgentMessage>, last: bool) -> calc_skin_host::AgentReply {
        let at_door = self.conns.values().flat_map(|conn| conn.channels.values()).find_map(|entry| match entry {
            Entry::Skin(skin, _) if skin.host().agent_door().as_deref() == Some(address) => Some(skin.host()),
            _ => None,
        });
        match (at_door, message) {
            (Some(host), Some(message)) => host.agent_message(&message, last),
            (Some(host), None) => {
                host.agent_left();
                calc_skin_host::AgentReply::Accepted
            }
            (None, _) => calc_skin_host::AgentReply::Refused,
        }
    }

    fn release(&self, entry: Entry) {
        match entry {
            Entry::Skin(..) if self.invitation.is_some() => {}
            Entry::Skin(_, book) => self.runtime.detach_workbook(book),
            Entry::Office(_) => {}
        }
    }

    /// Take the channel that shows the runtime's active workbook. A workbook no channel shows (one a macro
    /// opened) leaves the channel as it was.
    fn follow_active(&mut self) {
        let Some(active) = self.runtime.active_workbook() else {
            self.active = None;
            return;
        };
        let shown = self.conns.iter().find_map(|(&id, conn)| {
            conn.channels.iter().find_map(|(&channel, entry)| {
                matches!(entry, Entry::Skin(_, book) if *book == active).then_some((id, channel))
            })
        });
        if shown.is_some() {
            self.active = shown;
        }
    }

    fn open_skin(&mut self, seat: together::Seat) -> Result<Entry, String> {
        if self.invitation.is_some() {
            self.left_together(seat);
            return self.open_together(seat);
        }
        // With the runtime's regional settings, and the runner's clock for NOW and TODAY (dc-56dmz).
        let (skin, book) = calc_skin_host::WireSession::open_blank_in(self.runtime.clone())
        .map_err(|err| format!("{err:?}"))?;
        skin.host().set_wall_clock(|| Some(crate::session::clock_now()));
        let agents = self.agents.clone();
        skin.host().offer_agent_door(Rc::new(move || Ok(format!("{agents}{}", secret()?))));
        let functions = self.vba.functions(self.addins.functions())?;
        if functions.names().next().is_some() {
            skin.host().set_external_functions(functions)?;
        }
        if let Some(rtd) = self.addins.rtd_connector() {
            skin.host().set_rtd_connector(rtd);
        }
        skin.host().offer_addins(self.desk.clone());
        // The page hands over a file's name and bytes and nothing on where it came from.
        skin.host()
            .start_file_macros(calc_skin_host::MacroCarrier::Page, self.policy, calc_skin_host::FileOrigin::Unknown)
            .map_err(|why| format!("macro policy: {why:?}"))?;
        Ok(Entry::Skin(skin, book))
    }

    fn text(&mut self, id: u64, text: &str) -> Result<(), String> {
        if let Some(said) = text.strip_prefix(together::MARK) {
            return self.hear(id, said);
        }
        let (channel, text) = channel_message(text)?;
        self.channel_text(id, channel, text)
    }

    fn channel_text(&mut self, id: u64, channel: u32, text: &str) -> Result<(), String> {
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
            let skin = self.open_skin((id, channel))?;
            replaced = self.conns.get_mut(&id).and_then(|c| c.channels.insert(channel, skin));
        } else if text == "bye" {
            self.left_together((id, channel));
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
                let skin = self.open_skin((id, channel))?;
                replaced = self.conns.get_mut(&id).and_then(|c| c.channels.insert(channel, skin));
            }
            if self.room.is_some() {
                let posts = self.together_text((id, channel), control, bytes);
                self.send(id, channel, posts);
                return Ok(());
            }
            let connection = self.conns.get_mut(&id);
            let outlet = connection.as_ref().map(|conn| conn.out.clone());
            match connection.and_then(|conn| conn.channels.get_mut(&channel)) {
                Some(Entry::Skin(skin, _)) => {
                    if let Some(outlet) = outlet {
                        self.forms.set_outlet(outlet);
                    }
                    posts.extend(skin.handle_text(control, bytes));
                }
                Some(Entry::Office(_)) | None => {}
            }
        }
        if let Some(entry) = replaced {
            self.release(entry);
        }
        self.follow_active();
        self.send(id, channel, posts);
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
        if self.policy.level() == MacroSecurity::Off || !self.addins.office.holds_manifest(&open.addin) {
            return Err("The Office add-in is not loaded".into());
        }
        let conn = self.conns.get_mut(&id).ok_or("The page connection closed")?;
        if conn.channels.contains_key(&channel) {
            return Err("The channel is in use".into());
        }
        let office = conn.channels.get_mut(&open.workbook)
            .and_then(|entry| entry.with_workbook(&self.runtime, |runtime, session| {
                OfficeChannel { parent: open.workbook, connection: calc_skin_host::OfficeConnection::new(runtime, session, self.policy.level()) }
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
                parent.with_workbook(&self.runtime, |_, session| office.connection.detach(session));
            }
            return Ok(());
        }
        let parent = office.parent;
        let mut posts = Packets::new();
        let reply = if let Some(entry) = conn.channels.get_mut(&parent) {
            let reply = entry.with_workbook(&self.runtime, |_, session| office.connection.answer(text, Some(session)));
            entry.workbook_posts(&mut posts)?;
            reply.unwrap_or_else(|| office.connection.answer(text, None))
        } else {
            office.connection.answer(text, None)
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
        if !self.addins.has_queued_macros() {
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
        let Entry::Skin(skin, _) = entry else { return };
        let ran = self.macros.run(skin.host(), None, "an add-in's macro", |workbook| self.addins.run_queued_macros(workbook));
        if let Err(reason) = ran {
            let _ = conn.out.send(Out::Fail(format!("an add-in macro failed: {reason}")));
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
            Some(Entry::Skin(skin, _)) => !skin.host().has_pending_calculation(),
            _ => false,
        };
        let result = self.runtime.run_due_scheduled_macro(ready);
        if let Some(result) = result {
            if let Some(Entry::Skin(skin, _)) = entry {
                skin.host().show_waiting_prompt();
            }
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

    /// Load or unload the add-in a page asked for last, for every page's workbook.
    fn serve_addins(&mut self) {
        let active = self.active.and_then(|(id, channel)| self.conns.get(&id)?.channels.get(&channel));
        if let Some(Entry::Skin(skin, _)) = active {
            self.macros.tell_events(skin.host(), &self.desk);
        }
        // A macro that waits holds its workbook, and what is asked waits with it.
        if !self.desk.waits() || self.runtime.macro_waits() {
            return;
        }
        let conns = &self.conns;
        let page = calc_skin_host::PageAddins {
            vba: &mut self.vba,
            placement: calc_host_vba::Placement::new_book_in(&self.runtime),
            base: self.addins.functions().clone(),
            steps: crate::session::MAX_VBA_STEPS,
            publish: &mut |functions| {
                conns.values().flat_map(|conn| conn.channels.values()).try_for_each(|entry| match entry {
                    Entry::Skin(skin, _) => skin.host().set_external_functions(functions.clone()),
                    Entry::Office(_) => Ok(()),
                })
            },
        };
        self.desk.clone().serve(&mut ServedAddins { page, conns, addins: &self.addins, macros: &self.macros });
    }

    fn tick(&mut self, elapsed: Duration) {
        self.serve_addins();
        self.deliver_addin_results();
        self.run_due_vba_macro();
        self.run_addin_macros();
        self.tick_together();
        for conn in self.conns.values_mut() {
            for (&channel, entry) in &mut conn.channels {
                let mut posts = Packets::new();
                match entry {
                    Entry::Skin(skin, _) => {
                        let start = std::time::Instant::now();
                        posts = skin.tick(elapsed, self.pace.formulas());
                        self.pace = self.pace.after(start.elapsed());
                    }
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
                    for event in office.connection.drain_events(current) {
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
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                if let Some(input) = text.as_str().strip_prefix(FORM_MARK) {
                    // The page's letter widths, which must not wait for a form to be open.
                    if let Some(widths) = input.strip_prefix(calc_host_vba::calcforms::LETTERS_MARK) {
                        calc_host_vba::calcforms::PageLetters::tell(widths)?;
                        continue;
                    }
                    forms.send(input.to_owned()).map_err(|_| "owner unavailable")?;
                } else {
                    to_owner.send(ToOwner::Text(id, text.as_str().to_owned())).map_err(|_| "owner unavailable")?;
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
                Out::Room(text) => socket
                    .send(Message::Text(format!("{}{text}", together::MARK).into()))
                    .map_err(|_| "browser socket disconnected")?,
                Out::Probe => {}
                Out::Fail(reason) => return Err(reason),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[cfg(target_os = "linux")]
    use crate::native_addin_fixture;
    use tungstenite::client::IntoClientRequest;

    /// The tests' region, whatever the computer's.
    fn american() -> calc_host::HostOptions {
        regional_options(Some("en-US")).unwrap()
    }

    fn american_runtime() -> Rc<calc_host::automation::HostRuntime> {
        let runtime = calc_host::automation::HostRuntime::new();
        runtime.set_regional_options(&american());
        runtime
    }

    pub(super) fn runner() -> Runner {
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

    /// How long a reply may take before the test fails: only a hang takes this long, however busy
    /// the machine.
    const REPLY_WAIT: Duration = Duration::from_secs(30);

    fn books(runner: &Runner) -> Vec<(u64, bool)> {
        let (reply, books) = mpsc::channel();
        runner.policy.owner.lock().unwrap().send(ToOwner::Books(reply)).unwrap();
        books.recv_timeout(REPLY_WAIT).unwrap()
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
                stream.set_read_timeout(Some(REPLY_WAIT)).unwrap();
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

    /// Native-only: `serve --together`: two pages edit one workbook, each with its own selection, an edit made on an older
    /// picture still goes in, and Undo takes back a person's own entry although somebody else's came after it.
    #[test]
    fn together_two_pages_share_a_workbook_and_each_undoes_its_own() {
        use calc_skin::grid::{Key, Sheet};
        use calc_skin::{Batch, Change, ModelChange, Operation, Revision, WorkbookQuery, WorkbookRequest};
        let runtime = american_runtime();
        let addins = ApplicationAddins::load(&[], MacroSecurity::Off, &NO_DOCUMENT).unwrap();
        let mut owner = Owner {
            runtime,
            conns: BTreeMap::new(),
            desk: startup_desk(&VbaAddins::default(), &addins),
            addins,
            vba: VbaAddins::default(),
            policy: MacroPolicy::default(),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
            agents: String::new(),
            invitation: Some(Default::default()),
            room: None,
            pace: Default::default(),
        };
        let mut outs = Vec::new();
        for id in [1, 2] {
            let (out, replies) = mpsc::channel();
            outs.push(replies);
            owner.handle(ToOwner::Join(id, out));
            owner.handle(ToOwner::Text(id, calc_skin_host::SKIN_HANDSHAKE.into()));
            let hello = serde_json::to_string(&calc_skin::Envelope::hello(1)).unwrap();
            owner.handle(ToOwner::Text(id, hello));
        }
        let ask = |owner: &mut Owner, id: u64, request: WorkbookRequest| -> calc_skin::Message {
            while outs[id as usize - 1].try_recv().is_ok() {}
            let envelope = calc_skin::Envelope::new(7, calc_skin::Message::WorkbookRequest(request));
            owner.handle(ToOwner::Text(id, serde_json::to_string(&envelope).unwrap()));
            for out in outs[id as usize - 1].try_iter() {
                match out {
                    Out::Post(_, control, bytes) => {
                        let packet = calc_skin::decode(control.as_bytes(), bytes).unwrap();
                        if packet.envelope.request == 7 { return packet.envelope.message; }
                    }
                    Out::Fail(reason) => panic!("{reason}"),
                    _ => {}
                }
            }
            panic!("no reply")
        };
        let sheet = Sheet::of(owner.runtime.session_of(owner.runtime.active_workbook().unwrap()).unwrap().borrow().host().sheets()[0].id());
        let at = |row| Key(sheet.0, sheet.1, row, 1);
        let enter = |id: u64, base: u64, row, text: &str| WorkbookRequest::Commit(Batch {
            id: id.to_string(), workbook: None, base: Some(Revision(base)), expects: Vec::new(), selection_seq: None, label: None,
            changes: vec![Change::Model(ModelChange::Enter { at: at(row), text: text.into(), over: true })],
        });
        let held = |owner: &mut Owner, row| {
            let budget = calc_skin::Budget { cells: 64, nodes: 64, edges: 64, bytes: 65_536, millis: 1_000 };
            match ask(owner, 1, WorkbookRequest::Ask { query: WorkbookQuery::Formula { at: at(row) }, budget }) {
                calc_skin::Message::WorkbookReply(calc_skin::WorkbookReply::Answer(answer)) => answer.body["input"].as_str().unwrap().to_owned(),
                other => panic!("{other:?}"),
            }
        };
        let done = |message: calc_skin::Message| assert!(!matches!(message, calc_skin::Message::Failure(_)), "{message:?}");
        done(ask(&mut owner, 1, enter(1, 0, 1, "ada")));
        done(ask(&mut owner, 2, enter(1, 0, 2, "ben")));
        assert_eq!((held(&mut owner, 1), held(&mut owner, 2)), ("ada".into(), "ben".into()));
        done(ask(&mut owner, 1, WorkbookRequest::Run(Operation::Undo)));
        assert_eq!((held(&mut owner, 1), held(&mut owner, 2)), (String::new(), "ben".into()), "Ben's entry came later and stays");
        done(ask(&mut owner, 1, WorkbookRequest::Run(Operation::Redo)));
        done(ask(&mut owner, 2, enter(2, 0, 1, "mine now")));
        let refused = ask(&mut owner, 1, WorkbookRequest::Run(Operation::Undo));
        assert!(matches!(refused, calc_skin::Message::Failure(_)), "{refused:?}");
        assert_eq!(held(&mut owner, 1), "mine now", "nobody undoes what somebody else wrote over it");
        owner.handle(ToOwner::Leave(1));
        owner.handle(ToOwner::Leave(2));
        assert!(owner.runtime.active_workbook().is_some(), "the workbook stays when everybody has gone");
    }

    /// Native-only: a recompiled C add-in loaded at start computes in both workbook channels.
    #[cfg(target_os = "linux")]
    #[test]
    fn serve_native_addin_functions_compute_in_both_workbook_channels() {
        let path = native_addin_fixture::build();
        let path = path.to_str().unwrap();
        let level = MacroSecurity::Unguarded;
        let manifest =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office-addin/manifest.xml");
        let office_path = manifest.to_str().unwrap();
        let mut owner = Owner {
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            vba: VbaAddins::default(),
            desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
            runtime: american_runtime(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[office_path.into(), path.into()], level, &NO_DOCUMENT).unwrap(),
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, calc_skin_host::SKIN_HANDSHAKE).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE)).unwrap();
        for channel in [0, 1] {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
            entry
                .with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    for (row, formula) in [(1, "=DnaPortableAdd(19,23)"), (2, "=Probe.DOUBLE(21)")] {
                        let at = calc_host::value::CellKey::new(sheet, row, 1).unwrap();
                        let receipt = session.dispatch(calc_host::SkinIntent::EnterCell { at, text: formula.into() });
                        assert!(receipt.accepted(), "{receipt:?}");
                    }
                })
                .unwrap();
        }
        for _ in 0..32 {
            owner.tick(Duration::from_millis(2));
        }
        for channel in [0, 1] {
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
            entry
                .with_workbook(&owner.runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let addresses = [1, 2].map(|row| calc_host::value::CellKey::new(sheet, row, 1).unwrap());
                    let cells = crate::session::project(session, addresses.to_vec());
                    let numbers: Vec<_> = cells
                        .iter()
                        .map(|cell| match cell.value() {
                            calc_host::ProjectedValue::Calculated { value, .. } => value.as_number(),
                            other => panic!("expected a calculated formula, got {other:?}"),
                        })
                        .collect();
                    assert_eq!(numbers, [Some(42.0), Some(42.0)], "channel {channel}");
                })
                .unwrap();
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
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            vba: VbaAddins::default(),
            desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
            runtime: american_runtime(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[xll], level, &NO_DOCUMENT).unwrap(),
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, calc_skin_host::SKIN_HANDSHAKE).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE)).unwrap();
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
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            vba: VbaAddins::default(),
            desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
            runtime: american_runtime(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[xll], level, &NO_DOCUMENT).unwrap(),
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, calc_skin_host::SKIN_HANDSHAKE).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE)).unwrap();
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

    /// Native-only: compiles the C add-in of the page's own tests as a Linux library. A person runs its command from
    /// the page, and it edits the workbook through the object model and the C API (dc-4oxcr).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_native_add_ins_command_edits_the_workbook_of_the_page_that_ran_it() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let include = root.join("crates/calc-xll-abi/include");
        let library = std::env::temp_dir().join(format!("dnacalc-command-{}.xll", std::process::id()));
        let built = std::process::Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args(["-shared", "-fPIC", "-fshort-wchar", "-I"])
            .arg(&include)
            .arg(root.join("apps/dna-calc-preview/tests/fixtures/page_xll.c"))
            .arg(include.join("xlcall.c"))
            .args(["-lm", "-o"])
            .arg(&library)
            .status()
            .expect("a C compiler is needed to build the add-in");
        assert!(built.success());
        let level = MacroSecurity::Unguarded;
        let vba = VbaAddins::default();
        let addins = ApplicationAddins::load(&[library.display().to_string()], level, &NO_DOCUMENT).unwrap();
        let mut owner = Owner {
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            desk: startup_desk(&vba, &addins),
            vba,
            runtime: american_runtime(),
            conns: BTreeMap::new(),
            addins,
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, _replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, calc_skin_host::SKIN_HANDSHAKE).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE)).unwrap();
        let addin = owner.desk.list().addins.remove(0);
        assert_eq!(addin.features.commands, ["FillSquares", "OrdersEvent", "ShowOrders", "ShowWeb", "WebEvent"]);
        let workbook = {
            let Some(Entry::Skin(skin, _)) = owner.conns[&1].channels.get(&1) else { panic!("a skin channel") };
            skin.host().workbook()
        };
        assert!(owner.desk.ask_run(addin.id.clone(), "PAGE.TWICE".into(), workbook).is_err(), "a function is no command");
        owner.desk.ask_run(addin.id, "FillSquares".into(), workbook).unwrap();
        owner.tick(Duration::ZERO);
        assert_eq!(owner.desk.list().addins[0].error, None);
        for _ in 0..50 {
            owner.tick(Duration::from_millis(20));
        }
        let shown = |owner: &mut Owner, channel: u32| {
            let runtime = owner.runtime.clone();
            let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
            entry
                .with_workbook(&runtime, |_, session| {
                    let sheet = session.host().sheets()[0].id();
                    let cells = [(1, 7), (2, 7), (3, 7), (1, 8), (2, 8)];
                    let cells = cells.map(|(row, column)| calc_host::value::CellKey::new(sheet, row, column).unwrap());
                    let shown = crate::session::project(session, cells.to_vec());
                    let numbers = shown.iter().map(|cell| match cell.value() {
                        calc_host::ProjectedValue::Literal(value)
                        | calc_host::ProjectedValue::Calculated { value, .. } => value.as_number(),
                        _ => None,
                    });
                    numbers.collect::<Vec<_>>()
                })
                .unwrap()
        };
        assert_eq!(shown(&mut owner, 1), [1., 4., 9., 98., 99.].map(Some));
        assert_eq!(shown(&mut owner, 0), [None; 5], "the other channel's workbook is not written");
        std::fs::remove_file(library).unwrap();
    }

    /// Native-only: runs the same native workbook code and opens a new authored package.
    #[test]
    fn serve_retains_office_functions_when_the_skin_opens_a_workbook() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/office-addin/manifest.xml");
        let level = MacroSecurity::Guarded;
        let addins = ApplicationAddins::load(&[manifest.display().to_string()], level, &NO_DOCUMENT).unwrap();
        let mut owner = Owner {
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            vba: VbaAddins::default(),
            desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
            runtime: american_runtime(),
            conns: BTreeMap::new(),
            addins,
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let Entry::Skin(skin, _) = owner.open_skin((1, 0)).unwrap() else {
            panic!("expected a skin channel");
        };
        skin.welcome().unwrap();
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
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            vba: VbaAddins::default(),
            desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
            runtime: american_runtime(),
            conns: BTreeMap::new(),
            addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let Entry::Skin(skin, _) = owner.open_skin((1, 0)).unwrap() else {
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

    /// A page's first workbook takes the server's region, whatever culture that is (dc-7qjbm).
    #[test]
    fn dc_7qjbm_a_served_workbook_has_the_servers_region() {
        assert!(regional_options(Some("xx-XX")).is_err());
        let level = MacroSecurity::Guarded;
        for (culture, typed, value, dollar) in
            [("en-ZA", "R5", 5.0, "-R1 234,57"), ("de-DE", "2,5", 2.5, "-1.234,57 €"), ("en-US", "$5", 5.0, "($1,234.57)")]
        {
            let runtime = calc_host::automation::HostRuntime::new();
            runtime.set_regional_options(&regional_options(Some(culture)).unwrap());
            let mut owner = Owner {
                agents: String::new(),
                invitation: None,
                room: None,
                pace: Default::default(),
                vba: VbaAddins::default(),
                desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
                runtime,
                conns: BTreeMap::new(),
                addins: ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap(),
                policy: MacroPolicy::pinned_for_serve(level),
                active: None,
                bound: None,
                macros: Default::default(),
                forms: userforms::BrowserForms::new(mpsc::channel().1),
            };
            let Entry::Skin(skin, _) = owner.open_skin((1, 0)).unwrap() else { panic!("expected a skin channel") };
            skin.host().with_session(calc_skin::SelectionCause::Open, |session| {
                let sheet = session.host().sheets()[0].id();
                let [entry, formula] = [1, 2].map(|row| calc_host::value::CellKey::new(sheet, row, 1).unwrap());
                for (at, text) in [(entry, typed), (formula, "=DOLLAR(-1234567/1000)")] {
                    let edit = session.dispatch(calc_host::SkinIntent::EnterCell { at, text: text.into() });
                    assert!(edit.accepted(), "{culture} {text}: {edit:?}");
                }
                crate::session::recalculate(session).map_err(|error| error.message).unwrap();
                let cells = crate::session::project(session, vec![entry, formula]);
                let value_of = |index: usize| match cells[index].value() {
                    calc_host::ProjectedValue::Literal(value) | calc_host::ProjectedValue::Calculated { value, .. } => value.clone(),
                    other => panic!("{culture}: {other:?}"),
                };
                assert_eq!(value_of(0).as_number(), Some(value), "{culture}");
                assert_eq!(value_of(1).as_text().map(|text| text.to_string_lossy()).as_deref(), Some(dollar), "{culture}");
            });
        }
    }

    /// An owner with the authored Guarded add-in `modules` loaded and two open pages, channels 0 and 1; the page
    /// opened last is the active one.
    fn addin_owner(name: &str, modules: &[calc_doc::SourceModule<'_>], clock: Rc<std::cell::Cell<f64>>) -> (Owner, mpsc::Receiver<Out>) {
        let directory = std::env::temp_dir().join(format!("dnacalc-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("{name}.xlam"));
        let bytes = crate::vba_addin_fixture::as_addin(calc_doc::source_vba_package(modules).unwrap());
        std::fs::write(&path, bytes).unwrap();
        let level = MacroSecurity::Guarded;
        let runtime = american_runtime();
        runtime.set_scheduled_macro_clock(move || Some(clock.get()));
        let addins = ApplicationAddins::load(&[], level, &NO_DOCUMENT).unwrap();
        let mut vba = VbaAddins::default();
        load_vba(
            &mut vba, path.to_str().unwrap(), &calc_host_vba::Placement::new_book_in(&runtime), level,
            addins.functions(), crate::session::MAX_VBA_STEPS,
        ).unwrap();
        std::fs::remove_dir_all(directory).unwrap();
        let mut owner = Owner {
            agents: String::new(),
            invitation: None,
            room: None,
            pace: Default::default(),
            desk: startup_desk(&vba, &addins),
            vba,
            runtime,
            conns: BTreeMap::new(),
            addins,
            policy: MacroPolicy::pinned_for_serve(level),
            active: None,
            bound: None,
            macros: Default::default(),
            forms: userforms::BrowserForms::new(mpsc::channel().1),
        };
        let (out, replies) = mpsc::channel();
        owner.handle(ToOwner::Join(1, out));
        owner.text(1, calc_skin_host::SKIN_HANDSHAKE).unwrap();
        owner.text(1, &format!("@1\u{2}{}", calc_skin_host::SKIN_HANDSHAKE)).unwrap();
        for channel in [0, 1] {
            let calc_skin::Offer { major, minor, features } = calc_skin::Offer::current();
            page_request(&mut owner, channel, calc_skin::WorkbookRequest::Hello { major, minor, features });
        }
        assert_eq!(owner.active, Some((1, 1)));
        (owner, replies)
    }

    fn page_request(owner: &mut Owner, channel: u32, request: calc_skin::WorkbookRequest) {
        let envelope = calc_skin::Envelope::new(1, calc_skin::Message::WorkbookRequest(request));
        owner.text(1, &format!("@{channel}\u{2}{}", serde_json::to_string(&envelope).unwrap())).unwrap();
    }

    /// The person clicks a cell in the page on `channel`.
    fn click(owner: &mut Owner, channel: u32, client_seq: u64) {
        let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
        let sheet = entry.with_workbook(&owner.runtime, |_, session| session.host().sheets()[0].id()).unwrap();
        let at = calc_skin::grid::Key::of(calc_host::value::CellKey::new(sheet, 9, 9).unwrap());
        let selection = calc_skin::Selection {
            seq: client_seq,
            target: calc_skin::SourceRef::Cells {
                sheet: calc_skin::grid::Sheet::of(sheet),
                areas: vec![calc_skin::grid::Area(at, at)],
            },
            active: Some(at),
            grouped: Vec::new(),
            item: None,
        };
        page_request(owner, channel, calc_skin::WorkbookRequest::Select { selection, client_seq });
    }

    /// D2 to D5 of the first sheet of the workbook on `channel`.
    fn witness_cells(owner: &mut Owner, channel: u32) -> Vec<serde_json::Value> {
        let entry = owner.conns.get_mut(&1).unwrap().channels.get_mut(&channel).unwrap();
        entry.with_workbook(&owner.runtime, |_, session| {
            let sheet = session.host().sheets()[0].id();
            let cells = (2..=5).map(|row| calc_host::value::CellKey::new(sheet, row, 4).unwrap()).collect();
            crate::session::project(session, cells)
                .iter()
                .map(|cell| crate::session::cell_json(session, cell)["value"]["value"].clone())
                .collect()
        }).unwrap()
    }

    /// Native-only: an authored add-in's OnTime macros write the workbook of the page the person last acted in,
    /// once each, and a cancelled or expired one never runs (dc-5rokn; before Classic, dc-8mmz2).
    #[test]
    fn serve_scheduled_addin_macros_write_the_active_page() {
        use calc_doc::{SourceModule, SourceModuleKind};
        let start = 45000.0;
        let clock = Rc::new(std::cell::Cell::new(start));
        let (mut owner, replies) = addin_owner("scheduled", &[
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
    Application.OnTime 45000 + (20 / 86400), "WriteMarker"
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
"#,
            },
        ], clock.clone());
        let advance = |owner: &mut Owner, seconds: f64| {
            clock.set(start + seconds / 86_400.0);
            owner.tick(Duration::from_millis(2));
            [witness_cells(owner, 0), witness_cells(owner, 1)]
        };
        let blank = vec![serde_json::Value::Null; 4];
        let marked = |count: f64| {
            let mut cells = blank.clone();
            cells[0] = serde_json::json!(count);
            cells
        };
        assert_eq!(advance(&mut owner, 0.9), [blank.clone(), blank.clone()]);
        click(&mut owner, 0, 1);
        assert_eq!(advance(&mut owner, 1.1), [marked(1.0), blank.clone()]);
        assert_eq!(advance(&mut owner, 5.0), [marked(1.0), blank.clone()]);
        assert_eq!(advance(&mut owner, 10.1), [marked(1.0), blank.clone()]);
        click(&mut owner, 1, 1);
        assert_eq!(advance(&mut owner, 20.1), [marked(1.0), marked(2.0)]);
        for packet in replies.try_iter() {
            if let Out::Fail(reason) = packet {
                panic!("A scheduled VBA failure closed the carrier: {reason}");
            }
        }
    }

    /// Native-only: an authored add-in's OnKey and OnUndo macros reach the active page's workbook, and closing the
    /// active page makes the other one active (dc-5rokn).
    #[test]
    fn serve_addin_keys_and_undo_follow_the_active_page() {
        use calc_doc::{SourceModule, SourceModuleKind};
        let (mut owner, _replies) = addin_owner("undo", &[
            SourceModule {
                name: "ThisWorkbook",
                kind: SourceModuleKind::Workbook,
                source: "Private Sub Workbook_Open()\n Application.OnKey \"^+u\", \"MakeChange\"\nEnd Sub\n",
            },
            SourceModule {
                name: "UndoWitness",
                kind: SourceModuleKind::Standard,
                source: r#"
Private UndoCalls As Long

Public Sub MakeChange()
    ActiveWorkbook.Worksheets(1).Range("D2").Value2 = "Changed by add-in"
    Application.OnUndo "Undo witness change", "'" & ThisWorkbook.Name & "'!UndoChange"
End Sub

Public Sub UndoChange()
    UndoCalls = UndoCalls + 1
    ActiveWorkbook.Worksheets(1).Range("D3").Value2 = UndoCalls
End Sub
"#,
            },
        ], Rc::new(std::cell::Cell::new(45000.0)));
        let blank = vec![serde_json::Value::Null; 4];
        click(&mut owner, 0, 1);
        assert!(owner.runtime.press_shortcut("^+u").unwrap());
        assert_eq!(owner.runtime.custom_undo_label().as_deref(), Some("Undo witness change"));
        assert!(owner.runtime.run_custom_undo().unwrap());
        assert!(!owner.runtime.run_custom_undo().unwrap(), "Undo ran the custom command once");
        let changed = witness_cells(&mut owner, 0);
        assert_eq!(changed[..2], [serde_json::json!("Changed by add-in"), serde_json::json!(1.0)]);
        assert_eq!(witness_cells(&mut owner, 1), blank);
        owner.text(1, "@0\u{2}bye").unwrap();
        assert_eq!(owner.active, Some((1, 1)));
        assert!(owner.runtime.press_shortcut("^+u").unwrap());
        assert_eq!(witness_cells(&mut owner, 1)[0], "Changed by add-in");
    }

    /// Without `--macro-level` the person chooses, up to Guarded; with it no page changes the level (dc-5rokn).
    #[test]
    fn serve_binds_the_operators_level_to_every_page() {
        for (policy, page_may_choose) in [
            (MacroPolicy::default(), true),
            (MacroPolicy::pinned_for_serve(MacroSecurity::Off), false),
            (MacroPolicy::pinned_for_serve(MacroSecurity::Unguarded), false),
        ] {
            let mut owner = Owner {
                agents: String::new(),
                invitation: None,
                room: None,
                pace: Default::default(),
                vba: VbaAddins::default(),
                desk: AddinDesk::new(calc_skin_host::page_addin_routes()),
                runtime: american_runtime(),
                conns: BTreeMap::new(),
                addins: ApplicationAddins::load(&[], policy.level(), &NO_DOCUMENT).unwrap(),
                policy,
                active: None,
                bound: None,
                macros: Default::default(),
                forms: userforms::BrowserForms::new(mpsc::channel().1),
            };
            let Entry::Skin(skin, _) = owner.open_skin((1, 0)).unwrap() else { panic!("expected a skin channel") };
            skin.welcome().unwrap();
            let choose = |level| {
                let request = calc_skin::WorkbookRequest::Run(calc_skin::Operation::SetMacroSecurity(level));
                let envelope = calc_skin::Envelope::new(1, calc_skin::Message::WorkbookRequest(request));
                skin.handle_text(&serde_json::to_string(&envelope).unwrap(), None);
                skin.host().macro_policy().level()
            };
            let expected = if page_may_choose { MacroSecurity::Guarded } else { policy.level() };
            assert_eq!(choose(MacroSecurity::Guarded), expected);
            assert_eq!(choose(MacroSecurity::Unguarded), expected, "a page never raises itself to Unguarded");
        }
    }

    /// Native-only: real loopback socket with an authored Office add-in.
    #[test]
    fn serve_office_channel_runs_batches_on_its_workbook() {
        office_channel_case(calc_skin_host::SKIN_HANDSHAKE);
    }

    fn office_channel_case(hello: &str) {
        let addin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/office-addin/manifest.xml");
        let runner = Runner::bind_with_addins(
            Assets::parse(&assets::pack(&[("index.html".into(), b"<title>test</title>".to_vec())])).unwrap(),
            0,
            vec![addin.display().to_string()],
            MacroPolicy::pinned_for_serve(MacroSecurity::Guarded),
            american(),
            None,
        ).unwrap();
        let thread = start(&runner);
        let mut request = format!("ws://{}{}socket", runner.policy.authority, runner.policy.prefix)
            .into_client_request().unwrap();
        request.headers_mut().insert("Origin", runner.policy.origin.parse().unwrap());
        let (mut socket, _) = tungstenite::connect(request).unwrap();
        if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
            stream.set_read_timeout(Some(REPLY_WAIT)).unwrap();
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
                .set_read_timeout(Some(REPLY_WAIT))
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
        // The contract Hello comes first: its Welcome, then the first frame.
        socket
            .send(Message::Text(serde_json::to_string(&calc_skin::Envelope::hello(7)).unwrap().into()))
            .unwrap();
        let welcome = read_packet(&mut socket);
        assert_eq!(welcome.envelope.request, 7);
        assert!(matches!(
            welcome.envelope.message,
            calc_skin::Message::WorkbookReply(calc_skin::WorkbookReply::Welcome { .. })
        ));
        assert!(matches!(read_packet(&mut socket).envelope.message, calc_skin::Message::Frame(_)));
        socket
            .send(Message::Text(serde_json::to_string(&ask).unwrap().into()))
            .unwrap();
        let reply = read_packet(&mut socket);
        assert_eq!(reply.envelope.schema, calc_skin::SCHEMA_VERSION);
        assert_eq!(reply.envelope.request, 1);
        let summary: calc_skin::WorkbookSummary = match reply.envelope.message {
            calc_skin::Message::WorkbookReply(calc_skin::WorkbookReply::Answer(answer)) => {
                serde_json::from_value(answer.body).unwrap()
            }
            other => panic!("expected Summary answer, got {other:?}"),
        };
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

    /// Native-only: a real loopback listener.
    #[test]
    fn dc_95izh__the_start_page_carries_the_deployment_and_nothing_else_does() {
        let mut runner = runner();
        assert!(runner.deploy(r#"{"schema":"dna.deployment/1","revision":"1","locked":true}"#).unwrap_err().contains("needs an arrangement"));
        let source = r#"{"schema":"dna.deployment/1","revision":"</script><script>","locked":true,"arrangement":
            {"schema":"dna.arrangement/1","id":"app-only","name":"App only","views":["app"],"first":"app","switch":false,"configure":false}}"#;
        runner.deploy(source).unwrap();
        let policy = &runner.policy;
        let response = http(&runner, &policy.prefix, &policy.authority, "");
        let (_, page) = response.split_once("<script type=\"application/json\" id=\"dna-deployment\">").expect("the block");
        let (block, page) = page.split_once("</script>").unwrap();
        let held = dna_skin_runtime::workspace::started_with(&[block.to_owned()]).unwrap().unwrap();
        assert_eq!((held.locked, held.revision.as_str()), (true, "</script><script>"));
        assert!(page.find("boot.js").is_some(), "the data comes before the script that reads it");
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
            page, 0, vec![manifest.display().to_string()], MacroPolicy::pinned_for_serve(MacroSecurity::Guarded), american(), None,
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
