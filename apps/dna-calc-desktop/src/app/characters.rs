//! The worksheet's characters, drawn from this computer's font files. On Windows they are the system's own
//! (`calc_platform_desktop::characters`).
use std::sync::Mutex;

pub(super) fn draw(wanted: &calc_glyphs::Wanted) -> Option<calc_glyphs::Set> {
    static FONTS: Mutex<Option<calc_grid_draw::Fonts>> = Mutex::new(None);
    let mut fonts = FONTS.lock().ok()?;
    if fonts.is_none() {
        *fonts = calc_grid_draw::Fonts::new(calc_platform_desktop::fonts::system("Carlito", &calc_chart_render::FONTS)).ok();
    }
    fonts.as_ref()?.characters(wanted)
}
