//! Native-only: what a page in a Mac's window gets from the program, since WebKit does not do it: the clipboard without a
//! second Paste button, the Edit menu, and `window.print()`, which waits for the print window. Elsewhere this program does nothing.
//!
//! The clipboard is read and not changed. The print window shows only with `DNACALC_TEST_PRINT_WINDOW=1`, for about a
//! second, and nothing is printed.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use calc_platform_desktop::{Shell, StartLook, TimerWatch, WebView, WebViewOptions, clipboard, page_url, run_message_loop};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSModalResponseCancel, NSWindow};
    use objc2_foundation::{NSPoint, NSString};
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
        // As the sheet does: Copy is the page's, and Paste waits for WebKit's paste after its key.
        let waits = false;
        addEventListener("keydown", event => {
            if (!event.metaKey) { return; }
            say("key", event.key);
            if (event.key === "c") { event.preventDefault(); }
            waits = event.key === "v";
        });
        addEventListener("paste", event => say(waits ? "pasted" : "paste without its key", event.clipboardData.getData("text/plain")));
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
    if !show {
        let menu = NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).mainMenu().unwrap();
        let menu = menu.itemWithTitle(&NSString::from_str("Edit")).unwrap().submenu().unwrap();
        let choose = |item: &str| menu.performActionForItemAtIndex(menu.indexOfItemWithTitle(&NSString::from_str(item)));
        let press = |key: &str, code: u16| {
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            let window = shell.workbook_hwnd().cast::<NSWindow>();
            // SAFETY: the shell's window, which is open.
            let window = unsafe { &*window }.windowNumber();
            let key = NSString::from_str(key);
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind, NSPoint::ZERO, NSEventModifierFlags::Command, 0.0, window, None, &key, &key, false, code,
                );
                app.postEvent_atStart(&event.unwrap(), false);
            }
        };
        // A program that a terminal starts is not always in front, and only the window in front has the keys.
        let front = || {
            let window = NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).keyWindow();
            window.is_some_and(|window| std::ptr::eq(&raw const *window, shell.workbook_hwnd().cast()))
        };
        if !front() {
            let ask = format!("tell application \"System Events\" to set frontmost of (first process whose unix id is {}) to true", std::process::id());
            let asked = std::process::Command::new("osascript").args(["-e", &ask]).spawn();
            let started = Instant::now();
            run_message_loop(|| front() || started.elapsed() > Duration::from_secs(20), |_| {});
            drop(asked.map(|mut asked| (asked.kill(), asked.wait())));
        }
        assert!(front(), "the window is in front and has the keys");
        let steps: [(&dyn Fn(), &str); 4] = [
            (&|| choose("Copy"), "key"), (&|| choose("Paste"), "pasted"), (&|| press("c", 8), "key"), (&|| press("v", 9), "pasted"),
        ];
        for (step, answer) in steps {
            let (before, started) = (said.borrow().len(), Instant::now());
            step();
            run_message_loop(
                || said.borrow()[before..].iter().any(|(kind, _)| kind.starts_with(answer)) || started.elapsed() > Duration::from_secs(10),
                |_| {},
            );
            // What would come twice comes now.
            let answered = Instant::now();
            run_message_loop(|| answered.elapsed() > Duration::from_millis(700), |_| {});
        }
    }
    drop(timer);
    drop(web);
    let _ = std::fs::remove_dir_all(&folder);
    let said = said.borrow();
    let read = said.iter().find(|(kind, _)| kind.starts_with("clipboard")).expect("the page heard of the clipboard");
    // Not `assert_eq`: the person's clipboard does not belong in a log.
    assert!(read.0 == "clipboard", "{}", read.1);
    assert!(read.1 == clipboard::text().unwrap_or_default(), "the page reads what is on the clipboard");
    if !show {
        let keys: Vec<_> = said.iter().filter(|(kind, _)| kind == "key").map(|(_, key)| key.as_str()).collect();
        assert_eq!(keys, ["c", "v", "c", "v"], "the page has the key once, of an item and of a press");
        let pasted: Vec<_> = said.iter().filter(|(kind, _)| kind.starts_with("paste")).collect();
        assert!(pasted.len() == 2 && pasted.iter().all(|(kind, _)| kind == "pasted"), "WebKit pastes once each time, after the key");
        assert!(pasted[0].1 == clipboard::text().unwrap_or_default(), "the paste has what is on the clipboard");
    }
    if show {
        assert!(shown.get().is_some(), "the print window showed");
        assert!(said.iter().any(|(kind, _)| kind == "printed"), "the page goes on once the print window has closed");
    }
    println!("the page read the clipboard and {}", if show { "waited for the print window" } else { "had the Edit menu's items" });
}
