//! `Range.AutoFit` in `dnacalc run`: the displayed texts measured in this computer's fonts, as printing uses them (dc-igr0p).
use calc_grid_draw::Fonts;
use calc_host::{Axis, HostState, value::{CellKey, SheetId}};
use std::cell::OnceCell;

thread_local! {
    static FONTS: OnceCell<Result<Fonts, String>> = const { OnceCell::new() };
}

/// The size of each row (in points) or column (in characters) that holds one of `cells`, as its bits.
pub(crate) fn sizes(host: &HostState, axis: Axis, sheet: SheetId, cells: Vec<CellKey>) -> Result<Vec<(u32, u64)>, String> {
    let rows = axis == Axis::Rows;
    let contents = calc_skin_host::autofit_contents(host, sheet, rows, cells)?;
    FONTS.with(|fonts| {
        let fonts = fonts.get_or_init(|| crate::print::fonts().map_err(|failure| failure.message));
        // A column fits only where the Normal digit is seven pixels wide (`Range.AutoFit` refuses the others).
        let sizes = fonts.as_ref().map_err(Clone::clone)?.fit(&contents, rows, 7.);
        Ok(sizes.into_iter().map(|(band, size)| (band, size.to_bits())).collect())
    })
}
