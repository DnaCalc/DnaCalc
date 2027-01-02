//! The page's title bar as the window's own (dc-c6lku): what `title-bar.js` in the page and the window
//! (`calc_platform_desktop::Shell::draw_title_bar` on Windows and a Mac, `look_at_desktop` on Linux) tell each other.
use super::{App, window::Window};

const MARK: &str = "desktop:title-bar:";

impl App {
    /// What the page asks of its window.
    pub(super) fn title_bar(&self, asked: &str) {
        let window = self.window();
        if asked.starts_with("here") {
            // A new page shows itself as active until it hears otherwise.
            window.bar_active.set(None);
            #[cfg(target_os = "macos")]
            window.bar_room.set(None);
            #[cfg(target_os = "linux")]
            window.bar_own.set(None);
            #[cfg(windows)]
            window.page_ended.set(false);
        }
        if !window.shell.title_bar(asked) {
            eprintln!("dna-calc-desktop: the title bar does not know {asked:?}");
        }
    }
}

impl Window {
    /// Once per tick: the page's part of the bar fades with the window's.
    pub(super) fn tell_bar_active(&self) {
        #[cfg(target_os = "linux")]
        {
            let own = self.shell.own_title_bar();
            if self.bar_own.replace(Some(own)) != Some(own) {
                self.tell_bar(if own { "own" } else { "desktop" });
            }
        }
        let Some(active) = self.shell.title_bar_active() else { return };
        #[cfg(target_os = "macos")]
        {
            let room = self.shell.title_bar_room();
            if self.bar_room.replace(Some(room)) != Some(room) {
                self.tell_bar(&format!("room {room}"));
            }
        }
        if self.bar_active.replace(Some(active)) != Some(active) {
            self.tell_bar(if active { "active" } else { "inactive" });
        }
    }

    fn tell_bar(&self, what: &str) {
        if let Some(web) = &self.web
            && let Err(why) = web.post(&format!("{MARK}{what}"), None)
        {
            eprintln!("dna-calc-desktop: {why}");
        }
    }
}
