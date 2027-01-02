//! The page's title bar as the window's own (dc-c6lku): what `title-bar.js` in the page and the window
//! (`calc_platform_desktop::Shell::draw_title_bar`) tell each other.
use super::{App, window::Window};

const MARK: &str = "desktop:title-bar:";

impl App {
    /// What the page asks of its window.
    pub(super) fn title_bar(&self, asked: &str) {
        let window = self.window();
        if asked.starts_with("here ") {
            // A new page shows itself as active until it hears otherwise.
            window.bar_active.set(None);
            #[cfg(target_os = "macos")]
            window.bar_room.set(None);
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
        let Some(active) = self.shell.title_bar_active() else { return };
        #[cfg(target_os = "macos")]
        {
            let room = self.shell.title_bar_room();
            if self.bar_room.replace(Some(room)) != Some(room)
                && let Some(web) = &self.web
                && let Err(why) = web.post(&format!("{MARK}room {room}"), None)
            {
                eprintln!("dna-calc-desktop: {why}");
            }
        }
        if self.bar_active.replace(Some(active)) != Some(active)
            && let Some(web) = &self.web
            && let Err(why) = web.post(&format!("{MARK}{}", if active { "active" } else { "inactive" }), None)
        {
            eprintln!("dna-calc-desktop: {why}");
        }
    }
}
