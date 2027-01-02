//! What a program may want to know of the desktop it runs on, to look and behave as a part of it.
use gtk::{gio, gio::prelude::*, glib};
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

fn named(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Whether the desktop places windows side by side by itself. It draws what stands around them, and a window can be of
/// any size there.
pub fn tiles() -> bool {
    tiling(|name| named(name))
}

fn tiling(variable: impl Fn(&str) -> Option<String>) -> bool {
    const TILING: [&str; 10] = ["hyprland", "sway", "niri", "river", "i3", "bspwm", "dwm", "qtile", "awesome", "xmonad"];
    ["HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "NIRI_SOCKET"].iter().any(|name| variable(name).is_some())
        || variable("XDG_CURRENT_DESKTOP")
            .is_some_and(|names| names.split(':').any(|name| TILING.iter().any(|tiling| name.eq_ignore_ascii_case(tiling))))
}

/// Tells of changes in a folder for as long as it is held.
pub struct FolderWatch {
    monitor: gio::FileMonitor,
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        self.monitor.cancel();
    }
}

/// Calls `changed`, on this thread, once the files of `folder` have changed and rested for a moment: a program that
/// writes several of them, or puts a new folder in the place of an old one, is told of once.
pub fn watch_folder(folder: &Path, changed: impl Fn() + 'static) -> Result<FolderWatch, String> {
    const REST: Duration = Duration::from_millis(40);
    let monitor = gio::File::for_path(folder)
        .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        .map_err(|why| format!("{}: {why}", folder.display()))?;
    let changed = std::rc::Rc::new(changed);
    let waiting = std::rc::Rc::new(RefCell::<Option<glib::SourceId>>::default());
    monitor.connect_changed(move |_, _, _, _| {
        if let Some(earlier) = waiting.take() {
            earlier.remove();
        }
        let (changed, held) = (changed.clone(), waiting.clone());
        let source = glib::timeout_add_local_once(REST, move || {
            held.take();
            changed();
        });
        *waiting.borrow_mut() = Some(source);
    });
    Ok(FolderWatch { monitor })
}

fn hyprland_socket(name: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(named("XDG_RUNTIME_DIR")?).join("hypr").join(named("HYPRLAND_INSTANCE_SIGNATURE")?);
    Some(folder.join(name))
}

/// How round the desktop's windows are, in pixels, where it says so: Hyprland does.
pub fn window_rounding() -> Option<u32> {
    rounding_in(&hyprland("j/getoption decoration:rounding")?)
}

/// What Hyprland answers.
fn hyprland(asked: &str) -> Option<String> {
    let mut hyprland = UnixStream::connect(hyprland_socket(".socket.sock")?).ok()?;
    hyprland.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
    hyprland.write_all(asked.as_bytes()).ok()?;
    let mut answer = String::new();
    hyprland.read_to_string(&mut answer).ok()?;
    Some(answer)
}

/// Omarchy puts a title bar over each floating window. Asks it to leave DNA Calc's windows without, because their page draws
/// one, and says whether it does. The rule is Hyprland's for as long as it runs or until it reads its settings anew
/// ([`on_change`] tells of that), and nothing is written to the person's settings.
pub fn draw_own_title_bar() -> bool {
    let class = super::shell::APPLICATION.replace('.', "\\\\.");
    let rule = format!("{{ name = \"dna-calc-draws-its-title-bar\", match = {{ class = \"^{class}$\" }}, [\"hyprbars:no_bar\"] = true }}");
    // Without Omarchy's plugin there is no bar to take the place of.
    let answer = hyprland(&format!("eval return hl.plugin.hyprbars and hl.window_rule({rule}) or error(\"no title bars\")"));
    answer.is_some_and(|answer| answer.trim() == "ok")
}

/// A window of this program, as Hyprland knows it.
struct Known {
    address: String,
    title: String,
    floats: bool,
    /// 0 is the window in use, and 1 the one before it.
    last_used: i64,
}

fn known_in(answer: &str, process: u32) -> Vec<Known> {
    let Ok(serde_json::Value::Array(windows)) = serde_json::from_str(answer) else { return Vec::new() };
    let ours = windows.iter().filter(|window| window["pid"].as_u64() == Some(process.into()));
    ours.filter_map(|window| {
        // It goes into a command.
        let address = window["address"].as_str().filter(|address| {
            address.strip_prefix("0x").is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
        })?;
        Some(Known {
            address: address.into(),
            title: window["title"].as_str()?.into(),
            floats: window["floating"].as_bool()?,
            last_used: window["focusHistoryID"].as_i64().unwrap_or(i64::MAX),
        })
    }).collect()
}

/// The window with this title. Of several, and while a new title is on its way, the one that was last used.
fn known(title: &str) -> Option<Known> {
    known_in(&hyprland("j/clients")?, std::process::id()).into_iter().min_by_key(|window| (window.title != title, window.last_used))
}

/// Whether the window with this title lies free over others. `None` where the desktop doesn't know it.
pub(super) fn floats(title: &str) -> Option<bool> {
    known(title).map(|window| window.floats)
}

/// Does what a button of Omarchy's own title bar does (its default/hypr/workspace-modes.lua). Whether it was one of them.
pub(super) fn press(button: &str, title: &str) -> bool {
    let program = |name: &str, address: &str| {
        let started = std::process::Command::new(name).arg(address).spawn();
        match started {
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(why) => eprintln!("dna-calc-desktop: {name}: {why}"),
        }
    };
    let dispatch = |what: &str, address: &str| {
        let answer = hyprland(&format!("dispatch hl.dsp.window.{what}, window = \"address:{address}\" }})")).unwrap_or_default();
        if answer.trim() != "ok" {
            eprintln!("dna-calc-desktop: Hyprland, {button}: {answer}");
        }
    };
    if !matches!(button, "maximize" | "front" | "back" | "tile" | "minimize") {
        return false;
    }
    let Some(Known { address, .. }) = known(title) else { return true };
    match button {
        "maximize" => dispatch("fullscreen({ mode = \"maximized\", action = \"toggle\"", &address),
        "front" => dispatch("alter_zorder({ mode = \"top\"", &address),
        "back" => dispatch("alter_zorder({ mode = \"bottom\"", &address),
        "tile" => program("omarchy-hyprland-window-tile", &address),
        _ => program("omarchy-hyprland-window-minimize", &address),
    }
    true
}

fn rounding_in(answer: &str) -> Option<u32> {
    serde_json::from_str::<serde_json::Value>(answer).ok()?.get("int")?.as_u64()?.try_into().ok()
}

thread_local! {
    static CHANGED: RefCell<Vec<Box<dyn Fn(Change)>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Hyprland has read its settings anew.
    Settings,
    /// A window opened, or began or ceased to float.
    Windows,
}

impl Change {
    fn of(event: &str) -> Option<Self> {
        match event.split_once(">>")?.0 {
            "configreloaded" => Some(Self::Settings),
            "openwindow" | "changefloatingmode" => Some(Self::Windows),
            _ => None,
        }
    }
}

/// Calls `changed`, on this thread, each time Hyprland tells of a change. Elsewhere it never does.
pub fn on_change(changed: impl Fn(Change) + 'static) {
    let Some(events) = hyprland_socket(".socket2.sock").and_then(|path| UnixStream::connect(path).ok()) else { return };
    CHANGED.with_borrow_mut(|calls| calls.push(Box::new(changed)));
    std::thread::spawn(move || {
        for line in BufReader::new(events).lines().map_while(Result::ok) {
            if let Some(change) = Change::of(&line) {
                glib::idle_add_once(move || CHANGED.with_borrow(|calls| calls.iter().for_each(|call| call(change))));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc, time::Instant};

    #[test]
    fn a_tiling_desktop_is_known_by_its_name_or_its_socket() {
        let desktop = |name: &'static str, value: &'static str| tiling(move |asked| (asked == name).then(|| value.to_owned()));
        assert!(desktop("XDG_CURRENT_DESKTOP", "Hyprland"));
        assert!(desktop("XDG_CURRENT_DESKTOP", "sway:wlroots"));
        assert!(desktop("NIRI_SOCKET", "/run/user/1000/niri.sock"));
        assert!(!desktop("XDG_CURRENT_DESKTOP", "ubuntu:GNOME"));
        assert!(!desktop("XDG_SESSION_TYPE", "wayland"));
    }

    #[test]
    fn hyprlands_answer_gives_the_rounding() {
        assert_eq!(rounding_in(r#"{"option": "decoration:rounding", "int": 8, "set": true }"#), Some(8));
        assert_eq!(rounding_in("no such option"), None);
    }

    #[test]
    fn hyprlands_list_gives_this_programs_windows() {
        let list = r#"[{"address":"0x5a1b","pid":7,"title":"A.xlsx","floating":true,"focusHistoryID":1},
            {"address":"0x5a1c","pid":8,"title":"Mail","floating":false,"focusHistoryID":0},
            {"address":"0x1\"); os.exit(","pid":7,"title":"B.xlsx","floating":true,"focusHistoryID":2}]"#;
        let ours = known_in(list, 7);
        assert_eq!(ours.iter().map(|window| (&*window.address, &*window.title, window.floats)).collect::<Vec<_>>(), [("0x5a1b", "A.xlsx", true)]);
        assert!(known_in("unknown request", 7).is_empty());
        assert_eq!(Change::of("changefloatingmode>>5a1b,1"), Some(Change::Windows));
        assert_eq!(Change::of("activewindow>>a,b"), None);
    }

    /// Native-only: files and GLib's events. A folder put in the place of another, as a theme is, is told of once.
    #[test]
    fn a_folder_that_takes_anothers_place_is_told_of_once() {
        let folder = std::env::temp_dir().join(format!("dnacalc-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for theme in ["theme", "next-theme"] {
            std::fs::create_dir_all(folder.join(theme)).unwrap();
            std::fs::write(folder.join(theme).join("colors.toml"), theme).unwrap();
        }
        let told = Rc::new(Cell::new(0));
        let count = told.clone();
        let watch = watch_folder(&folder, move || count.set(count.get() + 1)).unwrap();
        let run = |time| {
            let until = Instant::now() + Duration::from_millis(time);
            let _awake = super::super::Timer::start(Duration::from_millis(5), || {});
            while Instant::now() < until {
                super::super::turn(true);
            }
        };
        run(50);
        std::fs::remove_dir_all(folder.join("theme")).unwrap();
        std::fs::rename(folder.join("next-theme"), folder.join("theme")).unwrap();
        std::fs::write(folder.join("theme.name"), "nord").unwrap();
        run(400);
        assert_eq!(told.get(), 1);
        assert_eq!(std::fs::read_to_string(folder.join("theme/colors.toml")).unwrap(), "next-theme");
        drop(watch);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
