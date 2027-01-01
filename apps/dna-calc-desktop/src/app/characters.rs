//! The worksheet's characters: Windows' own there, elsewhere drawn from this computer's font files.

#[cfg(windows)]
pub(super) fn draw(wanted: &calc_glyphs::Wanted) -> Option<calc_glyphs::Set> {
    calc_platform_desktop::characters::draw(wanted, &calc_chart_render::BROUGHT)
}

#[cfg(not(windows))]
pub(super) fn draw(wanted: &calc_glyphs::Wanted) -> Option<calc_glyphs::Set> {
    use std::sync::Mutex;
    static FONTS: Mutex<Option<calc_grid_draw::Fonts>> = Mutex::new(None);
    let mut fonts = FONTS.lock().ok()?;
    if fonts.is_none() {
        *fonts = calc_grid_draw::Fonts::new(calc_platform_desktop::fonts::system(&calc_chart_render::BROUGHT)).ok();
    }
    fonts.as_ref()?.characters(wanted)
}
