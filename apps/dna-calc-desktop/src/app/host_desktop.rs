//! The page as a part of the Linux desktop it runs on: the colors and corners of the desktop's theme, now and each time
//! they change, and whether the desktop tiles its windows.
use super::App;
use crate::desktop_look::{Theme, current_folder};
use calc_platform_desktop::{WebView, desktop};
use std::{cell::{Cell, RefCell}, path::PathBuf, rc::Rc};

/// The mark of a message with a new theme (`web/desktop-bridge.js`).
const LOOK: &str = "desktop:look:";

fn themes() -> Option<PathBuf> {
    current_folder(&PathBuf::from(std::env::var_os("HOME")?))
}

fn theme() -> Option<Theme> {
    let mut theme = Theme::read(&themes()?)?;
    if let Some(rounding) = desktop::window_rounding() {
        theme.look = theme.look.rounded(rounding);
    }
    Some(theme)
}

/// Gives the page what it needs for its first picture.
pub(super) fn before_the_page(web: &WebView) -> Result<(), String> {
    let theme = theme();
    if let Some(paper) = theme.as_ref().and_then(|theme| theme.look.color("paper")) {
        web.start_on([paper.r, paper.g, paper.b]);
    }
    let known = serde_json::json!({ "tiles": desktop::tiles(), "look": theme.map(|theme| theme.message()) });
    web.add_script(&format!("window.__dnacalcHostDesktop = {known};"))
}

/// Sends each new theme to the page, for as long as the answer is held.
pub(super) fn follow(app: &Rc<App>) -> Option<desktop::FolderWatch> {
    let app = Rc::downgrade(app);
    let windows_of = app.clone();
    let last = RefCell::new(theme());
    let look = Rc::new(move || {
        // A theme that is being replaced is not there for a moment.
        let Some(now) = theme() else { return };
        if last.borrow().as_ref() != Some(&now)
            && let Some(app) = app.upgrade()
        {
            for window in app.open_windows() {
                let _for = app.serving(&window);
                app.post(&format!("{LOOK}{}", now.message()), None);
            }
            *last.borrow_mut() = Some(now);
        }
    });
    let anew = look.clone();
    let leaves_bar = Cell::new(desktop::draw_own_title_bar());
    let bars = move |leaves_bar: bool| {
        for window in windows_of.upgrade().iter().flat_map(|app| app.open_windows()) {
            window.shell.look_at_desktop(leaves_bar);
        }
    };
    bars(leaves_bar.get());
    desktop::on_change(move |change| {
        if change == desktop::Change::Settings {
            leaves_bar.set(desktop::draw_own_title_bar());
            anew();
        }
        bars(leaves_bar.get());
    });
    desktop::watch_folder(&themes()?, move || look())
        .inspect_err(|why| eprintln!("dna-calc-desktop: the desktop's theme is not followed: {why}"))
        .ok()
}

/// What the program knows of its desktop, for `--desktop`.
pub(crate) fn describe() -> String {
    let rows = [
        ("Session", if std::env::var_os("WAYLAND_DISPLAY").is_some() { "Wayland" } else { "X11" }.to_owned()),
        ("Desktop", std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into())),
        ("Tiles windows", if desktop::tiles() { "yes" } else { "no" }.into()),
        ("Window corners", desktop::window_rounding().map_or("DNA Calc's own".into(), |pixels| format!("{pixels} px"))),
        ("Theme", theme().map_or("DNA Calc's own".into(), |theme| {
            let kind = if theme.look.base == dna_strand::Theme::CockpitDark { "dark" } else { "light" };
            format!("{} ({kind}), from {}", theme.name, themes().unwrap_or_default().display())
        })),
    ];
    rows.map(|(name, value)| format!("{name:<16}{value}\n")).concat()
}
