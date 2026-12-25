//! Charts as pictures and sheets as PDF files, for `Chart.Export` and `ExportAsFixedFormat` of macros and add-ins.

/// Brings this computer's fonts and clock.
pub(crate) fn install() {
    calc_chart_render::install();
    calc_page_export::install(
        || calc_page_export::Fonts::new(calc_platform_desktop::fonts::system("Carlito", &calc_chart_render::FONTS)),
        || calc_host_vba::files::native_vba_clock()().unwrap_or_default(),
    );
}
