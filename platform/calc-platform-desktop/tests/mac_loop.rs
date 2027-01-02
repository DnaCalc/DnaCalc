//! Native-only: a Mac's message loop, its timer and a job on a thread of its own, on the first thread of the program.
//! Then what Finder and the menu bar ask of a window's program.
//! Elsewhere the test beside the loop (`src/window/messages.rs`) does this, and this program does nothing.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use calc_platform_desktop::{Background, ThreadMessage, TimerWatch, pump_window_messages, run_message_loop};
    use std::{
        cell::{Cell, RefCell},
        time::{Duration, Instant},
    };
    const ID: usize = 7;
    let timer = TimerWatch::start(ID, 1).unwrap();
    let jobs = Background::<u32>::new();
    jobs.spawn(|| 5);
    let (ticks, done, started) = (Cell::new(0), RefCell::new(Vec::new()), Instant::now());
    run_message_loop(
        || ticks.get() >= 3 && !done.borrow().is_empty() || started.elapsed() > Duration::from_secs(10),
        |message| match message {
            ThreadMessage::Timer(id) => {
                assert_eq!(id, ID);
                let before = ticks.get();
                pump_window_messages();
                assert_eq!(ticks.get(), before, "a pump leaves the ticks for the loop");
                ticks.set(before + 1);
            }
            ThreadMessage::Background => done.borrow_mut().extend(jobs.take()),
        },
    );
    drop(timer);
    assert!(ticks.get() >= 3, "{} ticks", ticks.get());
    assert_eq!(*done.borrow(), [5]);
    println!("the loop handed out {} ticks and the finished job", ticks.get());
    finder_and_the_file_menu_ask();
}

/// The messages are the ones that the system sends the application for a double-click and for a chosen item.
#[cfg(target_os = "macos")]
fn finder_and_the_file_menu_ask() {
    use calc_platform_desktop::{Asked, Shell, take_asked};
    use objc2::{MainThreadMarker, msg_send, sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSString, NSURL};
    let shell = Shell::new("DNA Calc").unwrap();
    // A second window that has gone takes nothing of the program with it.
    drop(Shell::new("DNA Calc").unwrap());
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let delegate = app.delegate().expect("the window's program answers the system");
    let file = NSURL::fileURLWithPath(&NSString::from_str("/tmp/Budget \u{e9} 2026.xlsx"));
    let page = NSURL::URLWithString(&NSString::from_str("https://example.test/a.xlsx")).unwrap();
    let urls = NSArray::from_retained_slice(&[file, page]);
    // SAFETY: the delegate has this method, with these arguments.
    unsafe {
        let _: () = msg_send![&*delegate, application: &*app, openURLs: &*urls];
    }
    assert_eq!(take_asked(), [Asked::Open("/tmp/Budget \u{e9} 2026.xlsx".into())], "a file, and no web address");
    let bar = app.mainMenu().unwrap();
    let mut asked = Vec::new();
    for name in ["DNA Calc", "File", "Edit", "View", "Window", "Help"] {
        let menu = bar.itemWithTitle(&NSString::from_str(name)).unwrap_or_else(|| panic!("{name}")).submenu().unwrap();
        for item in menu.itemArray().iter().filter(|item| item.action() == Some(sel!(pageCommand:))) {
            // SAFETY: the item's own action, sent to its own target.
            assert!(unsafe { app.sendAction_to_from(sel!(pageCommand:), item.target().as_deref(), Some(&item)) });
            asked.extend(take_asked().into_iter().map(|asked| (name, asked)));
        }
    }
    let commands = [
        ("DNA Calc", "file.options"), ("File", "file.new"), ("File", "file.open"), ("File", "file.save"), ("File", "file.save-as"),
        ("File", "file.print"), ("Edit", "classic.find"), ("Help", "shell.help"),
    ];
    assert_eq!(asked, commands.map(|(menu, command)| (menu, Asked::Command(command))));
    assert!(take_asked().is_empty());
    // SAFETY: the delegate has this method; 0 is NSTerminateCancel, since the program closes its windows itself.
    let reply: usize = unsafe { msg_send![&*delegate, applicationShouldTerminate: &*app] };
    assert_eq!((reply, take_asked()), (0, vec![Asked::Quit]));
    the_page_draws_the_bar(&shell);
    drop(shell);
    println!("Finder's file and the File menu's commands arrive");
}

/// The page reaches the top edge, and the system's three buttons stand in the middle of its bar.
#[cfg(target_os = "macos")]
fn the_page_draws_the_bar(shell: &calc_platform_desktop::Shell) {
    use calc_platform_desktop::{StartLook, pump_window_messages};
    use objc2_app_kit::{NSWindow, NSWindowButton};
    assert_eq!(shell.title_bar_active(), None, "the system draws it");
    shell.draw_title_bar(&StartLook::first("DNA Calc", false)).unwrap();
    shell.show(900, 600);
    // SAFETY: the number of a window is its address, and the shell holds it.
    let window = unsafe { &*(shell.hwnd() as *const NSWindow) };
    let in_the_bar = || {
        pump_window_messages();
        let room = shell.title_bar_room();
        let green = window.standardWindowButton(NSWindowButton::ZoomButton).unwrap();
        let place = green.convertRect_toView(green.bounds(), None);
        let down = window.frame().size.height - (place.origin.y + place.size.height / 2.0);
        assert!((down - 20.0).abs() <= 1.0, "{down} down from the top edge, and the bar is 40 high");
        assert!((60..=110).contains(&room) && f64::from(room) > place.origin.x + place.size.width, "{room}");
    };
    in_the_bar();
    assert_eq!(window.contentView().unwrap().frame().size.height, window.frame().size.height, "the page has all of the window");
    for (width, height) in [(700, 500), (1000, 650)] {
        shell.size(width, height);
        in_the_bar();
    }
    shell.set_title("Budget.xlsx");
    shell.set_file(None, true);
    assert!(window.isDocumentEdited());
    in_the_bar();
    shell.set_file(None, false);
    assert!(!window.isDocumentEdited());
    assert!(shell.title_bar("here #102030 #f0e0d0") && !shell.title_bar("elsewhere"));
}
