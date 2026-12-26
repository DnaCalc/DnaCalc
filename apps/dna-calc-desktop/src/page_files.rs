//! Charts as pictures, sheets as PDF files and the sizes of texts, for `Chart.Export`, `ExportAsFixedFormat` and
//! `Range.AutoFit` of macros and add-ins.
use calc_host::value::{CellKey, SheetId};
use calc_page_export::Fonts;

fn fonts() -> Result<Fonts, String> {
    Fonts::new(calc_platform_desktop::fonts::system("Carlito", &calc_chart_render::FONTS))
}

/// Brings this computer's fonts and clock.
pub(crate) fn install() {
    calc_chart_render::install();
    calc_page_export::install(
        fonts,
        || calc_host_vba::files::native_vba_clock()().unwrap_or_default(),
    );
    calc_host::automation::set_autofit_measurement(sizes);
}

/// The size of each row (in points) or column (in characters) that holds one of `cells`, as its bits (dc-igr0p). A client
/// outside this program can't wait for the page to measure them.
fn sizes(host: &calc_host::HostState, axis: calc_host::Axis, sheet: SheetId, cells: Vec<CellKey>) -> Result<Vec<(u32, u64)>, String> {
    thread_local!(static FONTS: std::cell::OnceCell<Result<Fonts, String>> = const { std::cell::OnceCell::new() });
    let rows = axis == calc_host::Axis::Rows;
    let contents = calc_skin_host::autofit_contents(host, sheet, rows, cells)?;
    FONTS.with(|held| {
        // A column fits only where the Normal digit is seven pixels wide (`Range.AutoFit` refuses the others).
        let sizes = held.get_or_init(fonts).as_ref().map_err(Clone::clone)?.fit(&contents, rows, 7.);
        Ok(sizes.into_iter().map(|(band, size)| (band, size.to_bits())).collect())
    })
}

#[cfg(test)]
mod tests {
    use calc_host::value::CellKey;

    #[test]
    fn dc_igr0p__the_program_measures_a_text_without_its_page() {
        let mut book = calc_host::HostSession::open(
            std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        let at = CellKey::new(book.host().model().sheets()[0].id(), 1, 1).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::EnterCell { at, text: "Instrument identifier".into() }).accepted());
        let sizes = super::sizes(book.host(), calc_host::Axis::Columns, at.sheet(), vec![at]).unwrap();
        let [(1, width)] = sizes[..] else { panic!("{sizes:?}") };
        assert!((15.0..25.0).contains(&f64::from_bits(width)), "{}", f64::from_bits(width));
    }
}
