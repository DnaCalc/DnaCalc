//! The width that a column of the standard width gets when a number in it needs more room for its format (dc-edciq). The
//! page does so for an entry and for Format Cells, a macro for `Range.NumberFormat`.
use crate::{CellEdit, HostState, ProjectedValue, ProjectionRequest};
use calc_doc_model::value::CellKey;
use calc_session_types::metrics;
use calc_value::CoreRef;

/// The number that the cell shows now. Nothing is calculated for a width.
fn shown_number(host: &HostState, at: CellKey) -> Option<crate::value::CalcValue> {
    let request = ProjectionRequest { cells: vec![at] };
    let value = match crate::project_values(host, &request).ok()?.next()? {
        ProjectedValue::Literal(value) | ProjectedValue::Calculated { value, .. } => value,
        _ => return None,
    };
    let value = match value.core_ref() {
        CoreRef::Array(array) => array.get(0, 0)?.clone(),
        _ => value,
    };
    value.as_number().is_some().then_some(value)
}

/// The width that the number in `at` needs once `code` is its format. Of a formula's cell the shown result counts.
pub(crate) fn widen_for_format(host: &HostState, at: CellKey, code: &str) -> Vec<CellEdit> {
    if code.eq_ignore_ascii_case("general") {
        return Vec::new();
    }
    shown_number(host, at).map(|value| widen_for_number(host, at, &value, code, None)).unwrap_or_default()
}

/// Estimate the space a freshly applied number format needs in default-font characters.
/// The grid checks actual glyph widths at paint time. Never resize a user-sized column,
/// expose a hidden one, or change the width of one part of a merged cell.
pub fn widen_for_number(host: &HostState, at: CellKey, value: &crate::value::CalcValue, code: &str, shrink: Option<bool>) -> Vec<CellEdit> {
    let (sheet, column) = (at.sheet(), at.column());
    let axis = host.model().definitions().axis_layouts().get(sheet, calc_doc_model::Axis::Columns, column);
    if axis.hidden() || host.sheet_contents_protected(sheet)
        || host.merged_areas(sheet).iter().any(|area| area.contains(at))
        || shrink.unwrap_or_else(|| host.cell_alignment(at).is_some_and(|alignment| alignment.shrink_to_fit))
    {
        return Vec::new();
    }
    let digit = host.default_digit_px();
    let geometry = host.loaded().sheet(sheet).map(|sheet| sheet.geometry());
    let pixels = |width: Option<f64>| metrics::sheet_metrics(Some(metrics::SheetBands {
        default_column_width: width.or_else(|| geometry.and_then(|g| g.default_column_width)),
        base_column_width: geometry.and_then(|g| g.base_column_width),
        default_digit_px: Some(digit),
        ..Default::default()
    })).col_width;
    let current = pixels(axis.size());
    // Excel still reports UseStandardWidth after explicitly assigning the
    // standard width. Compare screen pixels after the file width conversion.
    if axis.custom() && !axis.best_fit() && current != pixels(None) {
        return Vec::new();
    }
    let text = if code.eq_ignore_ascii_case("general") && host.number_format(at).is_none() {
        calc_formula_kernel::result::shown(value, host.options().locale.as_ref())
    } else {
        sample_text(host, Some(value), code)
    };
    // dc-edciq, Excel 16.0.20625, 96 dpi. Estimate the run in whole
    // pixels before deciding to grow. The date and currency controls
    // fit a four-pixel punctuation advance and four extra pixels on
    // growth, in addition to the five already included by axis sizing.
    let mark = (digit / 2.).ceil();
    // A date like 18-May-03 needs more room than seven digits and two
    // dashes. It takes the advances and the padding that AutoFit uses.
    let month_name = digit == 7. && code.to_ascii_lowercase().contains("mmm");
    let mut ink = text.chars().map(|ch| match ch {
        ch if month_name =>
            u8::try_from(ch).ok().and_then(metrics::normal_label_advance).map(f64::from).unwrap_or(digit),
        '.' | ',' | '-' | '/' | ':' | ' ' => mark,
        '+' => digit + 1.,
        _ => digit,
    }).sum::<f64>();
    if ink + 5. <= current {
        return Vec::new();
    }
    // Reserve space for two-digit days, months and hours when sizing
    // a live entry. The sample clock can be in a single-digit field.
    if let Some(profile) = &host.options().locale
        && let Some(date) = code.strip_suffix(" h:mm").or_else(|| code.strip_suffix(" hh:mm"))
        && date.eq_ignore_ascii_case(profile.short_date_pattern)
    {
        ink += 12usize.saturating_sub(text.chars().filter(char::is_ascii_digit).count()) as f64 * digit;
    }
    // With those advances Excel leaves two more pixels, as in every fitted column
    // (52.5 pt for 18-May-03 at 96 dpi).
    let padding = if month_name { 2. } else { mark };
    let width = (ink + padding) / digit;
    if width > 255. {
        return Vec::new();
    }
    // A refusal to fit (for example a protected drawing) must not prevent the entry.
    // A fitted column has its own width (UseStandardWidth false) but
    // remains eligible for growth, e.g. when a phone format adds punctuation.
    let mut edits = crate::prepare_axis_sizes(host, sheet, false, &[(column, column)], width).unwrap_or_default();
    for edit in &mut edits {
        if let CellEdit::AxisFormat(band) = edit {
            let fitted = band.format().with_best_fit(true);
            *band = calc_doc_model::AxisFormatEdit::new(sheet, band.axis(), column, fitted)
                .expect("the prepared column is inside the worksheet");
        }
    }
    edits
}

/// `value` as a cell with this format shows it.
pub fn sample_text(host: &HostState, value: Option<&crate::value::CalcValue>, code: &str) -> String {
    let Some(value) = value else { return String::new() };
    let locale = host.options().locale.as_ref();
    let Some(profile) = locale else {
        return calc_formula_kernel::result::shown(value, locale);
    };
    let system = if host.declared_date1904() {
        calc_func::locale::DateSystem::System1904
    } else {
        calc_func::locale::DateSystem::System1900
    };
    match calc_func::cell_text(profile, system, value, code) {
        Ok(text) => text,
        Err(calc_func::CellFormatError::Unshowable) => "#####".into(),
        Err(calc_func::CellFormatError::NotModelled) => calc_formula_kernel::result::shown(value, locale),
    }
}
