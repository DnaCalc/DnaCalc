//! Excel pixels are a separate observation from calculation verdicts. Reuse the app server,
//! WebDriver session and upload route, and read the cells, headings and objects Classic has drawn
//! ([`READ_CLASSIC`]); never synthesize painted values.
use super::*;

/// What the mounted Classic grid shows: its headings' and cells' rectangles from the grid's own
/// corner, each cell's displayed text and the sheet's objects.
const READ_CLASSIC: &str = include_str!("paint/classic.js");

const HELP: &str = "cargo xtask app paint-compare classic-preview --out DIR [--bundle DIR] [--workbook FILE] [--reference DIR | --browser-only] [--zooms 75,100,150] [--normal-font FAMILY,POINTS] [--locale TAG] [--browser chromium|firefox] [--sheet-height PX] [--excel EXE] [--desktop EXE]";

fn python() -> Command {
    Command::new(std::env::var_os("DNACALC_PAINT_PYTHON").unwrap_or_else(|| "python".into()))
}

/// chromedriver reads the product string of `/json/version` and refuses WebView2's `Edg/156...`.
/// A pass-through TCP proxy to the app's DevTools port rewrites that one field to the driver's own
/// version and relays every other byte (HTTP and WebSocket) untouched. The page, its protocol and
/// the pixels are the real WebView2's; the capture record names the substitution.
pub(super) fn devtools_proxy(upstream: u16, product: String) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let product = product.clone();
            thread::spawn(move || {
                let Ok(mut up) = TcpStream::connect(("127.0.0.1", upstream)) else {
                    return;
                };
                let mut head = [0u8; 4096];
                let Ok(n) = client.peek(&mut head) else {
                    return;
                };
                let version = head[..n].starts_with(b"GET /json/version");
                if version {
                    // One plain request; answer it by hand with the product string replaced.
                    let mut client = client;
                    let mut request = vec![0u8; n];
                    let _ = client.read_exact(&mut request);
                    let _ = up.write_all(&request);
                    // Read the one response by its Content-Length: the server keeps the connection open.
                    let mut reply = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let Ok(read) = up.read(&mut chunk) else { break };
                        if read == 0 {
                            break;
                        }
                        reply.extend_from_slice(&chunk[..read]);
                        let text = String::from_utf8_lossy(&reply);
                        if let Some((head, body)) = text.split_once("\r\n\r\n") {
                            let wanted = head
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            if body.len() >= wanted {
                                break;
                            }
                        }
                    }
                    let text = String::from_utf8_lossy(&reply).into_owned();
                    let text = rewrite_product(&text, &product);
                    let _ = client.write_all(text.as_bytes());
                    return;
                }
                let (mut a, mut b) = (client.try_clone().unwrap(), up.try_clone().unwrap());
                let forward = thread::spawn(move || {
                    let _ = std::io::copy(&mut a, &mut b);
                    let _ = b.shutdown(std::net::Shutdown::Write);
                });
                let (mut up, mut client) = (up, client);
                let _ = std::io::copy(&mut up, &mut client);
                let _ = forward.join();
            });
        }
    });
    Ok(port)
}

/// `"Browser": "Edg/156..."` becomes the given product, with Content-Length corrected.
fn rewrite_product(response: &str, product: &str) -> String {
    const BLANK: &str = "\r\n\r\n";
    let Some((head, body)) = response.split_once(BLANK) else {
        return response.to_owned();
    };
    let mut value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if value.get("Browser").is_none() {
        return response.to_owned();
    }
    value["Browser"] = json!(product);
    let body = value.to_string();
    let status = head.lines().next().unwrap_or("HTTP/1.1 200 OK");
    let headers = [
        "Content-Type: application/json; charset=UTF-8".to_owned(),
        format!("Content-Length: {}", body.len()),
        "Connection: close".to_owned(),
    ];
    format!("{status}{CRLF}{}{BLANK}{body}", headers.join(CRLF))
}

const CRLF: &str = "\r\n";

pub(super) fn run(ws: &Workspace, app: &App, raw: &[String]) -> ExitCode {
    match execute(ws, app, raw) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("PAINT failed: {error}\n{HELP}");
            ExitCode::FAILURE
        }
    }
}

fn execute(ws: &Workspace, app: &App, raw: &[String]) -> Result<(), String> {
    let mut out = None;
    let mut bundle_dir = None;
    let mut workbook = None;
    let mut reference = None;
    let mut excel_path = None;
    let mut normal_font = None;
    let mut locale = None;
    let mut browser_only = false;
    let mut headless_browser = None;
    let mut sheet_height = None;
    let mut desktop_exe = None;
    let mut zooms = vec![100, 75, 150];
    let mut args = raw.iter();
    while let Some(flag) = args.next() {
        if flag == "--browser-only" {
            browser_only = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value)),
            "--bundle" => bundle_dir = Some(PathBuf::from(value)),
            "--workbook" => workbook = Some(PathBuf::from(value)),
            "--reference" => reference = Some(PathBuf::from(value)),
            "--excel" => excel_path = Some(PathBuf::from(value)),
            "--desktop" => desktop_exe = Some(PathBuf::from(value)),
            "--locale" => {
                if value.is_empty()
                    || !value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                {
                    return Err("Locale needs a BCP 47 language tag".into());
                }
                locale = Some(value.clone());
            }
            "--browser" => {
                headless_browser = Some(
                    BROWSERS
                        .iter()
                        .find(|b| b.name == value.as_str())
                        .ok_or_else(|| {
                            format!("Unknown browser {value}; choose chromium or firefox")
                        })?,
                );
            }
            "--sheet-height" => {
                let height = value.parse::<u32>().map_err(|e| e.to_string())?;
                if !(256..=4096).contains(&height) {
                    return Err("Sheet height must be 256..4096 CSS pixels".into());
                }
                sheet_height = Some(height);
            }
            "--normal-font" => {
                let (family, points) = value
                    .rsplit_once(',')
                    .ok_or("--normal-font needs FAMILY,POINTS")?;
                let points = points.parse::<f64>().map_err(|e| e.to_string())?;
                if family.is_empty() || !points.is_finite() || !(1. ..=409.).contains(&points) {
                    return Err("Normal font needs a family and 1 to 409 points".into());
                }
                normal_font = Some((family.to_owned(), points));
            }
            "--zooms" => {
                zooms = value
                    .split(',')
                    .map(|s| s.parse::<u32>().map_err(|e| e.to_string()))
                    .collect::<Result<_, _>>()?;
                if zooms.is_empty() || zooms.iter().any(|z| !(25..=200).contains(z)) {
                    return Err("zooms must be 25..200".into());
                }
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    if browser_only && (reference.is_some() || excel_path.is_some()) {
        return Err("--browser-only makes no comparison; leave out --reference and --excel".into());
    }
    if !cfg!(windows) && ((reference.is_none() && !browser_only) || desktop_exe.is_some() || excel_path.is_some()) {
        return Err(
            "Live Excel and WebView2 capture require Windows. Use --reference for browser replay, or --browser-only for captures to compare later."
                .into(),
        );
    }
    let out = out.ok_or("--out is required")?;
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let out = out.canonicalize().map_err(|e| e.to_string())?;
    let mut built_source = json!({"status":"unrecorded","reason":"prebuilt bundle; exact served asset hashes retained"});
    let bundle_dir = if let Some(dir) = bundle_dir {
        dir
    } else {
        let dir = ws.root.join(app.default_out);
        let before = runtime_source(ws)?;
        bundle(ws, app, &dir)?;
        if runtime_source(ws)? != before {
            return Err("runtime source changed while bundling; rebuild before capturing".into());
        }
        built_source = before;
        dir
    };
    let books = if let Some(path) = workbook {
        if normal_font.is_some() {
            return Err("--normal-font applies to generated inputs; an existing workbook keeps its own Normal font".into());
        }
        vec![path.canonicalize().map_err(|e| e.to_string())?]
    } else {
        let mut books = Vec::new();
        for kind in ["geometry", "text", "borders", "panes", "everyday"] {
            let path = out.join(format!("paint-{kind}.xlsx"));
            let bytes = if let Some((family, points)) = &normal_font {
                fixtures::paint_with_normal(kind, family, *points)?
            } else {
                fixtures::paint(kind)?
            };
            fs::write(&path, bytes).map_err(|e| e.to_string())?;
            books.push(path);
        }
        books
    };
    let inputs: Vec<_> = books.iter().map(|p| Ok(json!({"path":p,"sha256":calc_verdict::sha256_hex(&fs::read(p).map_err(|e|e.to_string())?)}))).collect::<Result<_,String>>()?;
    let bootstrap = out.join("paint-bootstrap.xlsx");
    let bootstrap_bytes = calc_doc::blank_package();
    fs::write(&bootstrap, &bootstrap_bytes).map_err(|e| e.to_string())?;
    let request = json!({"books":inputs,"zooms":zooms,"out":out,"rows":18,"columns":10,"sheet_height":sheet_height,"bootstrap":{"path":bootstrap,"sha256":calc_verdict::sha256_hex(&bootstrap_bytes)}});
    fs::write(out.join("request.json"), request.to_string()).map_err(|e| e.to_string())?;
    let source = ws.root.join("tools/xtask-harness/src/paint");
    let reference_dir = reference
        .as_ref()
        .unwrap_or(&out)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if reference.is_some() && reference_dir == out {
        return Err(
            "--reference must differ from --out so the earlier browser captures remain intact"
                .into(),
        );
    }
    if reference.is_none() && !browser_only {
        let mut command = Command::new("powershell.exe");
        command
            .args(["-NoProfile", "-File"])
            .arg(source.join("excel.ps1"))
            .arg("-Request")
            .arg(out.join("request.json"));
        if let Some(path) = &excel_path {
            command.arg("-ExcelPath").arg(path);
        }
        let status = command
            .status()
            .map_err(|e| format!("Excel capture worker: {e}"))?;
        if !status.success() {
            return Err(format!("Excel capture worker exited {status}"));
        }
    }
    // A capture without a reference is at 96 DPI: browser.json then names no reference, and the
    // comparison is made later with `--reference` on a machine that has Excel's images.
    let refs: Vec<Value> = if browser_only {
        Vec::new()
    } else {
        let refs = fs::read(reference_dir.join("excel.json")).map_err(|e| e.to_string())?;
        match serde_json::from_slice(&refs).map_err(|e| e.to_string())? {
            Value::Array(refs) => refs,
            _ => return Err("Excel metadata is not an array".into()),
        }
    };
    if !browser_only {
        for (i, input) in inputs.iter().enumerate() {
            for zoom in &zooms {
                if !refs
                    .iter()
                    .any(|r| r["sha256"] == input["sha256"] && r["zoom"] == *zoom)
                {
                    return Err(format!(
                        "no reference with the exact input hash and zoom for book {i}, {zoom}%"
                    ));
                }
            }
        }
    }
    let port = serve(bundle_dir.clone(), None)?;
    let url = format!("http://127.0.0.1:{port}/index.html");
    let mut captures = Vec::new();
    // Classic in the headless browser, then again inside the WebView2 of `dna-calc-desktop --app`
    // (the native worker behind the page), attached to over its DevTools port. Only `--desktop EXE`
    // runs it.
    let mut passes: Vec<(&str, Option<String>)> = vec![("classic", None)];
    let mut desktop_app = None;
    let mut desktop = json!({"status":"not_run","reason":"--desktop was not given"});
    if let Some(exe) = &desktop_exe {
        let port = free_port()?;
        let child = Command::new(exe)
            .args([
                "--app",
                "--url",
                "about:blank",
                "--debug-port",
                &port.to_string(),
                "--size",
                "1760x1100",
            ])
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
        desktop_app = Some(DriverProcess { child, port });
        let driver_version = {
            let browser = &BROWSERS[0];
            let driver = variable_file(browser.variable)
                .or_else(|| find_on_path(browser.program))
                .ok_or("no chromedriver")?;
            let text = cargo::text(&cargo::output(Command::new(driver).arg("--version"))?.stdout);
            text.split_whitespace()
                .nth(1)
                .ok_or("no chromedriver version")?
                .to_owned()
        };
        let upstream = port;
        let port = devtools_proxy(upstream, format!("Chrome/{driver_version}"))?;
        let started = Instant::now();
        while TcpStream::connect(("127.0.0.1", upstream)).is_err() {
            if started.elapsed() > Duration::from_secs(30) {
                return Err("the desktop app did not open its DevTools port".into());
            }
            thread::sleep(Duration::from_millis(200));
        }
        passes.push(("desktop-classic", Some(format!("127.0.0.1:{port}"))));
        desktop = json!({"status":"captured","host":"dna-calc-desktop --app (WebView2, native workbook worker)","executable":exe,
            "executable_sha256":calc_verdict::sha256_hex(&fs::read(exe).map_err(|e|e.to_string())?),
            "driver":"chromedriver attached to the app's DevTools port through a proxy that only rewrites the product string of /json/version",
            "driver_version":driver_version,"webview2_product":"read from /json/version of the running runtime"});
    }
    for (label, attach) in passes {
        let preferred = if attach.is_some() {
            &BROWSERS[0]
        } else {
            headless_browser.unwrap_or(&BROWSERS[0])
        };
        let allow_fallback = attach.is_none() && headless_browser.is_none();
        let (browser, (_driver, session)) =
            open_paint_browser(preferred, allow_fallback, |browser| {
                open_attached(
                    browser,
                    &out.join("downloads"),
                    locale.as_deref(),
                    attach.as_deref(),
                    None,
                )
            })?;
        if attach.is_none() {
            headless_browser = Some(browser);
        }
        let result = (|| {
            for (book, input) in books.iter().zip(&inputs) {
                start_group(app, &session, &url)?;
                let browser_locale = session.script("return navigator.language;")?;
                if locale.as_deref().is_some_and(|expected| {
                    browser_locale
                        .as_str()
                        .is_none_or(|actual| !actual.eq_ignore_ascii_case(expected))
                }) {
                    return Err(format!(
                        "Browser locale differs from requested locale: {browser_locale}"
                    ));
                }
                let dpr = if browser_only {
                    1.
                } else {
                    let reference = refs
                        .iter()
                        .find(|r| r["sha256"] == input["sha256"])
                        .ok_or("missing reference")?;
                    reference["dpi"].as_f64().ok_or("missing DPI")? / 96.
                };
                if browser.name == "firefox" {
                    let actual = session
                        .script("return devicePixelRatio;")?
                        .as_f64()
                        .ok_or("Missing browser display scale")?;
                    if (actual - dpr).abs() > 1e-6 {
                        return Err(
                            "Firefox and reference display scales differ; refusing resampling"
                                .into(),
                        );
                    }
                }
                capture_viewport(&session, browser, 1200, dpr)?;
                // The mounted grid must show this workbook: its open reply and the model revision
                // on the page, as `--workbook` checks them.
                run_preview_workbook(app, &session, browser.name, book)?;
                if let Some(target) = sheet_height {
                    for _ in 0..3 {
                        let size=session.script("return [innerHeight,document.querySelector('[data-dnacalc=grid]').clientHeight];")?;
                        let actual = size[1].as_i64().ok_or("Missing sheet height")?;
                        if actual == i64::from(target) {
                            break;
                        }
                        let height = size[0].as_i64().ok_or("Missing viewport height")?
                            + i64::from(target)
                            - actual;
                        if !(480..=8192).contains(&height) {
                            return Err(format!(
                                "Requested sheet area needs an unsupported viewport height: {height}"
                            ));
                        }
                        capture_viewport(&session, browser, height as u32, dpr)?;
                        paint_frames(&session)?;
                    }
                    settled(
                        &session,
                        &format!(
                            "return document.querySelector('[data-dnacalc=grid]')?.clientHeight==={target};"
                        ),
                    )?;
                }
                let visible = session.script("return [...document.querySelectorAll('[aria-label=Worksheets] button[data-worksheet-slot]')].map(t=>t.textContent.trim());")?;
                let sheets = visible
                    .as_array()
                    .ok_or("visible sheet tabs were not returned")?;
                if sheets.is_empty() {
                    return Err("workbook has no visible sheet tabs".into());
                }
                for sheet in sheets {
                    for zoom in zooms.iter().filter(|_| !browser_only) {
                        if !refs.iter().any(|r| {
                            r["sha256"] == input["sha256"]
                                && r["sheet"] == *sheet
                                && r["zoom"] == *zoom
                        }) {
                            return Err(format!(
                                "reference is incomplete: sheet {sheet}, zoom {zoom}%"
                            ));
                        }
                    }
                }
                for sheet in sheets {
                    session.script(&format!("const tabs=[...document.querySelectorAll('[aria-label=Worksheets] button[data-worksheet-slot]')].filter(t=>t.textContent.trim()==={sheet});if(tabs.length!==1)throw Error('worksheet tab is absent or ambiguous');tabs[0].click();return true;"))?;
                    settled(
                        &session,
                        &format!(
                            "return document.querySelector('[aria-label=Worksheets] button[data-worksheet-slot][aria-current=true]')?.textContent.trim()==={sheet};"
                        ),
                    )?;
                    for zoom in &zooms {
                        set_zoom(app, &session, *zoom)?;
                        settled(
                            &session,
                            &format!(
                                "return document.querySelector('[data-dnacalc=zoom]')?.textContent.trim()==='{zoom}%'&&Math.abs(Number(document.querySelector('.dna-sheet-content')?.style.getPropertyValue('--dna-worksheet-scale'))-{zoom}/100)<1e-9;"
                            ),
                        )?;
                        // Two animation frames after the sheet has settled; read-only inspection.
                        paint_frames(&session)?;
                        let mut plan = session.script(READ_CLASSIC)?;
                        plan["browser"] = if browser.name == "firefox" {
                            session.script("return {userAgent:navigator.userAgent,platform:navigator.platform};")?
                        } else {
                            session.post(
                                "/goog/cdp/execute",
                                json!({"cmd":"Browser.getVersion","params":{}}),
                            )?
                        };
                        plan["locale"] = browser_locale.clone();
                        let prefix = format!(
                            "{}-{}-{}-{}",
                            book.file_stem().unwrap().to_string_lossy(),
                            sheet.as_str().unwrap_or("sheet"),
                            label,
                            zoom
                        );
                        let screenshot = webdriver(
                            session.port,
                            "GET",
                            &format!("/session/{}/screenshot", session.id),
                            None,
                        )?;
                        fs::write(
                            out.join(format!("{prefix}.png.base64")),
                            screenshot.as_str().ok_or("no screenshot")?,
                        )
                        .map_err(|e| e.to_string())?;
                        plan["sha256"] = input["sha256"].clone();
                        plan["sheet"] = sheet.clone();
                        plan["zoom"] = json!(zoom);
                        plan["painter"] = json!(label);
                        plan["prefix"] = json!(prefix);
                        plan["png_base64_sha256"] = json!(calc_verdict::sha256_hex(
                            screenshot.as_str().ok_or("no screenshot")?.as_bytes()
                        ));
                        fs::write(out.join(format!("{prefix}.json")), plan.to_string())
                            .map_err(|e| e.to_string())?;
                        captures.push(plan);
                        println!("PAINT captured {prefix}");
                    }
                }
            }
            Ok::<_, String>(())
        })();
        session.end();
        result?;
    }
    let bundle_hashes: Vec<_>=fs::read_dir(&bundle_dir).map_err(|e|e.to_string())?.filter_map(Result::ok).filter(|e|e.path().is_file()).map(|e|Ok(json!({"name":e.file_name().to_string_lossy(),"sha256":calc_verdict::sha256_hex(&fs::read(e.path()).map_err(|e|e.to_string())?)}))).collect::<Result<_,String>>()?;
    let record = json!({"schema":"dnacalc-paint/1","captures":captures,"reference":(!browser_only).then_some(&reference_dir),"bundle_source":built_source,"workspace_head_at_capture":cargo::git(&ws.root,&["rev-parse","HEAD"])? .trim(),"workspace_diff_sha256":calc_verdict::sha256_hex(cargo::git(&ws.root,&["diff","HEAD"] )?.as_bytes()),"bundle":bundle_hashes,"desktop":desktop});
    drop(desktop_app);
    fs::write(out.join("browser.json"), record.to_string()).map_err(|e| e.to_string())?;
    if browser_only {
        println!("PAINT {} captures and no comparison: {}", captures.len(), out.display());
        return Ok(());
    }
    let status = python()
        .arg(source.join("compare.py"))
        .arg(&out)
        .status()
        .map_err(|e| format!("cell parity reporting needs Python with Pillow and NumPy (DNACALC_PAINT_PYTHON selects the interpreter): {e}"))?;
    if !status.success() {
        return Err(format!("cell parity reporting exited {status}"));
    }
    Ok(())
}

/// Sets the sheet's exact scale the way a person does, through the status bar's Zoom dialog.
fn set_zoom(app: &App, session: &Session, zoom: u32) -> Result<(), String> {
    act_click(app, session, "zoom")?;
    settled(
        session,
        "return !!document.querySelector(\"[data-dialog='zoom'][data-dialog-ready='true']\");",
    )?;
    let field = "[data-field='zoom.percent']";
    session.clear(field)?;
    session.keys(field, &format!("{zoom}{ENTER}"))?;
    settled(session, "return !document.querySelector(\"[data-dialog='zoom']\");")
}

fn open_paint_browser<T>(
    browser: &'static Browser,
    allow_fallback: bool,
    mut open: impl FnMut(&Browser) -> Result<T, String>,
) -> Result<(&'static Browser, T), String> {
    let error = match open(browser) {
        Ok(session) => return Ok((browser, session)),
        Err(error) if browser.name == "chromium" => error,
        Err(error) => return Err(error),
    };
    let Some((_, current_version)) = error.split_once("Current browser version is ") else {
        return Err(error);
    };
    if !error.contains("This version of ChromeDriver only supports Chrome version ") {
        return Err(error);
    }
    let major = current_version.split('.').next().unwrap_or("");
    if major.is_empty() || !major.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(error);
    }
    let diagnosis = format!("Use ChromeDriver major version {major}. {error}");
    if !allow_fallback {
        return Err(diagnosis);
    }
    let firefox = &BROWSERS[1];
    eprintln!("PAINT {diagnosis}\nPAINT Retrying with Firefox.");
    open(firefox)
        .map(|session| (firefox, session))
        .map_err(|firefox_error| format!("{diagnosis}\nFirefox startup failed: {firefox_error}"))
}

fn capture_viewport(
    session: &Session,
    browser: &Browser,
    height: u32,
    dpr: f64,
) -> Result<(), String> {
    if browser.name == "firefox" {
        session.viewport(1760, height)?;
    } else {
        session.post("/goog/cdp/execute",json!({"cmd":"Emulation.setDeviceMetricsOverride","params":{"width":1760,"height":height,"deviceScaleFactor":dpr,"mobile":false}}))?;
    }
    let actual = session.script("return [innerWidth,innerHeight];")?;
    if actual != json!([1760, height]) {
        return Err(format!(
            "Capture viewport differs from the requested size: {actual}"
        ));
    }
    Ok(())
}

pub(super) fn paint_frames(session: &Session) -> Result<(), String> {
    session.post("/execute/async",json!({"script":"const done=arguments[arguments.length-1];document.fonts.ready.then(()=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))));","args":[]}))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHROME_VERSION_MISMATCH: &str = "POST /session: session not created: session not created: This version of ChromeDriver only supports Chrome version 155
Current browser version is 157.0.2.3 with binary path C:/Chrome/chrome.exe";

    #[test]
    fn paint_retries_firefox_after_chrome_version_mismatch() {
        let mut attempts = Vec::new();
        let (browser, session) = open_paint_browser(&BROWSERS[0], true, |browser| {
            attempts.push(browser.name);
            match browser.name {
                "chromium" => Err(CHROME_VERSION_MISMATCH.into()),
                "firefox" => Ok(42),
                _ => unreachable!(),
            }
        })
        .expect("matching Firefox driver should supply the paint session");
        assert_eq!(attempts, ["chromium", "firefox"]);
        assert_eq!(browser.name, "firefox");
        assert_eq!(session, 42);
    }

    #[test]
    fn paint_keeps_driver_errors_and_respects_browser_selection() {
        let mismatch = open_paint_browser::<()>(&BROWSERS[0], false, |browser| {
            assert_eq!(browser.name, "chromium");
            Err(CHROME_VERSION_MISMATCH.into())
        })
        .err()
        .unwrap();
        assert!(mismatch.contains("Use ChromeDriver major version 157."));
        assert!(mismatch.contains(CHROME_VERSION_MISMATCH));

        let startup_error = "POST /session: session not created: Chrome failed to start";
        let error = open_paint_browser::<()>(&BROWSERS[0], true, |browser| {
            assert_eq!(browser.name, "chromium");
            Err(startup_error.into())
        })
        .err()
        .unwrap();
        assert_eq!(error, startup_error);

        let error = open_paint_browser::<()>(&BROWSERS[0], true, |browser| {
            Err(if browser.name == "chromium" {
                CHROME_VERSION_MISMATCH
            } else {
                "geckodriver is unavailable"
            }
            .into())
        })
        .err()
        .unwrap();
        assert!(error.contains("Use ChromeDriver major version 157."));
        assert!(error.contains("Firefox startup failed: geckodriver is unavailable"));
    }

    /// Native-only: runs Python against synthetic raster controls without starting Excel or a browser.
    #[test]
    fn cell_measurements_reject_known_paint_damage() {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/paint/compare.py");
        let output = python()
            .arg(script)
            .arg("--self-test")
            .output()
            .expect("Python with Pillow and NumPy is required by paint-compare");
        assert!(
            output.status.success(),
            "{}{}",
            cargo::text(&output.stdout),
            cargo::text(&output.stderr)
        );
    }
}

fn runtime_source(ws: &Workspace) -> Result<Value, String> {
    let diff = cargo::git(
        &ws.root,
        &[
            "diff",
            "HEAD",
            "--",
            "apps",
            "crates",
            "Cargo.toml",
            "Cargo.lock",
        ],
    )?;
    Ok(
        json!({"status":"built_by_this_command","head":cargo::git(&ws.root,&["rev-parse","HEAD"] )?.trim(),"diff_sha256":calc_verdict::sha256_hex(diff.as_bytes()),
            "profile":{"name":"web","opt_level_override":std::env::var("CARGO_PROFILE_WEB_OPT_LEVEL").ok(),"lto_override":std::env::var("CARGO_PROFILE_WEB_LTO").ok(),"codegen_units_override":std::env::var("CARGO_PROFILE_WEB_CODEGEN_UNITS").ok()}}),
    )
}

fn settled(session: &Session, script: &str) -> Result<(), String> {
    let start = Instant::now();
    loop {
        if session.script(script)?.as_bool() == Some(true) {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(30) {
            return Err(format!("paint did not settle: {script}"));
        }
        thread::sleep(Duration::from_millis(100));
    }
}
