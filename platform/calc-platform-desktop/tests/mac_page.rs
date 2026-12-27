//! Native-only: what a page in a Mac's window gets from the program, since WebKit does not do it: the clipboard without a
//! second Paste button, and `window.print()`, which waits for the print window. Elsewhere this program does nothing.
//!
//! The clipboard is read and not changed. The print window shows only with `DNACALC_TEST_PRINT_WINDOW=1`, for about a
//! second, and nothing is printed.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use calc_platform_desktop::{Shell, StartLook, TimerWatch, WebView, WebViewOptions, clipboard, page_url, run_message_loop};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSModalResponseCancel};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::{Duration, Instant},
    };
    const HOST: &str = "dnacalc.app";
    const PAGE: &str = r#"<!doctype html><style>@page { size: 1056px 816px; margin: 0 }</style><p>A page</p><script>
        const say = (kind, what) => window.ipc.postMessage(JSON.stringify([kind, what]));
        async function run() {
            const items = await navigator.clipboard.read();
            const plain = items.length && items[0].types.includes("text/plain");
            say("clipboard", plain ? await (await items[0].getType("text/plain")).text() : "");
        }
        run().catch(error => say("clipboard failed", String(error)));
    </script>"#;
    const PRINT: &str = "<script>setTimeout(() => { say('printing', ''); window.print(); say('printed', ''); }, 300)</script>";
    let show = std::env::var_os("DNACALC_TEST_PRINT_WINDOW").is_some();
    let folder = std::env::temp_dir().join(format!("dnacalc-mac-page-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), format!("{PAGE}{}", if show { PRINT } else { "" })).unwrap();

    let shell = Shell::new("A test of DNA Calc").unwrap();
    let options =
        WebViewOptions { user_data: &folder.join("data"), browser_args: String::new(), look: StartLook::first("DNA Calc", false), host: HOST };
    let web = WebView::create(shell.workbook_hwnd(), &options).unwrap();
    let said = Rc::new(RefCell::new(Vec::<(String, String)>::new()));
    let heard = said.clone();
    web.on_message(move |message| heard.borrow_mut().push(serde_json::from_str(&message).unwrap())).unwrap();
    web.map_folder(HOST, &folder).unwrap();
    web.navigate(&page_url(HOST, "index.html")).unwrap();
    shell.show(480, 320);

    let has = |kind: &str| said.borrow().iter().any(|(said, _)| said == kind);
    let timer = TimerWatch::start(7, 20).unwrap();
    let (started, shown) = (Instant::now(), Cell::new(None::<Instant>));
    run_message_loop(
        || (has("clipboard") || has("clipboard failed")) && (!show || has("printed")) || started.elapsed() > Duration::from_secs(30),
        |_| {
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            for window in app.windows().iter() {
                let Some(sheet) = window.attachedSheet() else { continue };
                let since = shown.get().unwrap_or_else(Instant::now);
                shown.set(Some(since));
                if since.elapsed() > Duration::from_secs(1) {
                    assert!(!has("printed"), "the page went on while the print window was open");
                    // SAFETY: AppKit's own constant.
                    window.endSheet_returnCode(&sheet, NSModalResponseCancel);
                }
            }
        },
    );
    drop(timer);
    drop(web);
    let _ = std::fs::remove_dir_all(&folder);
    let said = said.borrow();
    let read = said.iter().find(|(kind, _)| kind.starts_with("clipboard")).expect("the page heard of the clipboard");
    // Not `assert_eq`: the person's clipboard does not belong in a log.
    assert!(read.0 == "clipboard", "{}", read.1);
    assert!(read.1 == clipboard::text().unwrap_or_default(), "the page reads what is on the clipboard");
    if show {
        assert!(shown.get().is_some(), "the print window showed");
        assert!(said.iter().any(|(kind, _)| kind == "printed"), "the page goes on once the print window has closed");
    }
    println!("the page read the clipboard{}", if show { " and waited for the print window" } else { "" });
}
