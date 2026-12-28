//! Portable Range geometry, shared by all projections. Evidence: the X19 Excel traces in
//! `calc-xll-reference/traces/2026-11-11-x19-com` and the measured `projection.cpp` they replaced.
//! Relative R1C1, RelativeTo, defaults and Union normalization follow the three identical
//! E6/E11 runs in `calc-xll-reference/traces/2026-11-14-om-probes/`.

use crate::{AutoError, AutoValue, Call};
use calc_value::{CellKey, GridArea, ReferenceLike};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
/// Axis whose items a range view exposes.
pub enum RangeAxis {
    #[default]
    /// Count cells across all areas.
    Cells,
    /// Count rows in the first area.
    Rows,
    /// Count columns in the first area.
    Columns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Reference notation used when formatting a range address.
pub enum ReferenceStyle {
    /// Lettered columns and numbered rows with dollar signs on absolute coordinates.
    A1,
    /// Numbered row and column coordinates with brackets around relative offsets.
    R1C1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Options for formatting a Range address.
pub struct AddressOptions {
    /// Whether row coordinates are absolute.
    pub row_absolute: bool,
    /// Whether column coordinates are absolute.
    pub column_absolute: bool,
    /// The notation used to represent the coordinates.
    pub style: ReferenceStyle,
    /// Whether to include the workbook and sheet qualifier.
    pub external: bool,
    /// Origin for relative R1C1 coordinates, when supplied by the host.
    pub relative_to: Option<CellKey>,
}
impl Default for AddressOptions {
    fn default() -> Self {
        Self {
            row_absolute: true,
            column_absolute: true,
            style: ReferenceStyle::A1,
            external: false,
            relative_to: None,
        }
    }
}

/// Coerce an Automation value to an optional Boolean argument, or return a type mismatch.
pub fn boolean(value: &AutoValue) -> Result<bool, AutoError> {
    match value {
        AutoValue::Bool(v) => Ok(*v),
        AutoValue::Empty => Ok(false),
        AutoValue::I2(v) => Ok(*v != 0),
        AutoValue::I4(v) => Ok(*v != 0),
        AutoValue::R4(v) => Ok(*v != 0.),
        AutoValue::R8(v) => Ok(*v != 0.),
        AutoValue::Text(_) => match value.as_text().unwrap().to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(type_mismatch()),
        },
        _ => Err(type_mismatch()),
    }
}
/// An optional Boolean argument: `default` when it is left out, otherwise as [`boolean`] reads it (`Close 0`).
pub fn flag(value: &AutoValue, default: bool) -> Result<bool, AutoError> {
    match value {
        AutoValue::Missing | AutoValue::Empty => Ok(default),
        value => boolean(value),
    }
}
/// Return the Automation `DISP_E_TYPEMISMATCH` status.
pub fn type_mismatch() -> AutoError {
    AutoError::Status(0x8002_0005u32 as i32)
}
/// Return the Automation `DISP_E_BADPARAMCOUNT` status.
pub fn bad_count() -> AutoError {
    AutoError::Status(0x8002_000Eu32 as i32)
}

impl AddressOptions {
    /// Parse scalar arguments. The host binds RelativeTo's Range to its top-left CellKey
    /// when relative R1C1 needs it; A1 and absolute R1C1 ignore RelativeTo (E11).
    pub fn from_call(call: &Call<'_>) -> Result<Self, AutoError> {
        if call.args.len() > 5 {
            return Err(bad_count());
        }
        let mut options = Self::default();
        if !address_default(call.arg(0)) {
            options.row_absolute = boolean(call.arg(0))?;
        }
        if !address_default(call.arg(1)) {
            options.column_absolute = boolean(call.arg(1))?;
        }
        if !address_default(call.arg(2)) {
            let number = match call.arg(2) {
                AutoValue::I2(v) => f64::from(*v),
                AutoValue::I4(v) => f64::from(*v),
                AutoValue::R8(v) => *v,
                AutoValue::R4(v) => f64::from(*v),
                _ => return Err(type_mismatch()),
            };
            options.style = match number {
                1. => ReferenceStyle::A1,
                -4150. => ReferenceStyle::R1C1,
                _ => {
                    return Err(AutoError::not_modelled(
                        "Range.Address ReferenceStyle",
                        "dc-1nbp.6",
                    ));
                }
            };
        }
        if !address_default(call.arg(3)) {
            options.external = boolean(call.arg(3))?;
        }
        Ok(options)
    }
}

/// `qualifier` is the workbook binder's escaped `[Book]Sheet` prefix, without `!`.
pub fn address(
    reference: &ReferenceLike,
    options: AddressOptions,
    qualifier: Option<&str>,
) -> Result<String, AutoError> {
    address_of_view(reference, options, qualifier, RangeAxis::Cells)
}

/// [`address`] for a Rows or Columns view: an area that is a whole sheet spells as rows (`$1:$1048576`) for
/// Cells and Rows and as columns (`$A:$XFD`) for Columns, as Excel's `Columns.Address` does.
pub fn address_of_view(
    reference: &ReferenceLike,
    options: AddressOptions,
    qualifier: Option<&str>,
    view: RangeAxis,
) -> Result<String, AutoError> {
    fn axis(tag: char, coordinate: u32, origin: u32, absolute: bool) -> String {
        if absolute {
            return format!("{tag}{coordinate}");
        }
        let offset = i64::from(coordinate) - i64::from(origin);
        if offset == 0 {
            tag.to_string()
        } else {
            format!("{tag}[{offset}]")
        }
    }
    let cell = |at: CellKey| {
        if options.style == ReferenceStyle::R1C1 {
            return format!(
                "{}{}",
                axis(
                    'R',
                    at.row(),
                    options.relative_to.map_or(1, |base| base.row()),
                    options.row_absolute
                ),
                axis(
                    'C',
                    at.column(),
                    options.relative_to.map_or(1, |base| base.column()),
                    options.column_absolute
                )
            );
        }
        let mut column = at.column();
        let mut name = Vec::new();
        while column > 0 {
            column -= 1;
            name.push(b'A' + (column % 26) as u8);
            column /= 26;
        }
        name.reverse();
        format!(
            "{}{}{}{}",
            if options.column_absolute { "$" } else { "" },
            String::from_utf8(name).expect("ASCII column"),
            if options.row_absolute { "$" } else { "" },
            at.row()
        )
    };
    let mut text = String::new();
    if options.external {
        text.push_str(
            qualifier
                .ok_or_else(|| AutoError::not_modelled("Range.Address External", "dc-oxh8w"))?,
        );
        text.push('!');
    }
    for (index, area) in reference.areas().iter().enumerate() {
        if index != 0 {
            text.push(',');
        }
        if area.column_count() == 16_384 || area.row_count() == 1_048_576 {
            let rows = area.column_count() == 16_384 && !(view == RangeAxis::Columns && area.row_count() == 1_048_576);
            let coordinate = |at: CellKey| {
                if options.style == ReferenceStyle::R1C1 {
                    if rows {
                        axis(
                            'R',
                            at.row(),
                            options.relative_to.map_or(1, |b| b.row()),
                            options.row_absolute,
                        )
                    } else {
                        axis(
                            'C',
                            at.column(),
                            options.relative_to.map_or(1, |b| b.column()),
                            options.column_absolute,
                        )
                    }
                } else if rows {
                    format!(
                        "{}{}",
                        if options.row_absolute { "$" } else { "" },
                        at.row()
                    )
                } else {
                    // Reuse the cell formatter's column spelling; its numeric row is suffix-only.
                    let label = cell(at);
                    label
                        .trim_end_matches(|c: char| c.is_ascii_digit())
                        .trim_end_matches('$')
                        .to_owned()
                }
            };
            text.push_str(&coordinate(area.first()));
            text.push(':');
            text.push_str(&coordinate(area.last()));
            continue;
        }
        text.push_str(&cell(area.first()));
        if area.cell_count() != 1 {
            text.push(':');
            text.push_str(&cell(area.last()));
        }
    }
    Ok(text)
}

/// Address's omitted/Null/Error arguments use their defaults (E6).
pub fn address_default(value: &AutoValue) -> bool {
    matches!(
        value,
        AutoValue::Missing | AutoValue::Null | AutoValue::Error(_)
    )
}

/// E11: keep argument order and distinct overlap multiplicity; drop identical areas and
/// merge vertically adjacent areas of the same width. No bounding-box union of overlaps.
pub fn union(references: &[ReferenceLike]) -> Result<ReferenceLike, AutoError> {
    if references.len() < 2 || references.len() > 30 {
        return Err(bad_count());
    }
    let reference = ReferenceLike::from_areas(
        references
            .iter()
            .flat_map(|r| r.areas().iter().copied())
            .collect(),
    )
    .map_err(|_| AutoError::excel(1004, "Union method of Application class failed"))?;
    let mut areas: Vec<GridArea> = Vec::new();
    for area in reference.areas().iter().copied() {
        if areas.contains(&area) {
            continue;
        }
        let adjacent = areas.iter_mut().find(|previous| {
            previous.first().column() == area.first().column()
                && previous.last().column() == area.last().column()
                && (previous.last().row().checked_add(1) == Some(area.first().row())
                    || area.last().row().checked_add(1) == Some(previous.first().row()))
        });
        if let Some(previous) = adjacent {
            let first = if previous.first().row() < area.first().row() {
                previous.first()
            } else {
                area.first()
            };
            let last = if previous.last().row() > area.last().row() {
                previous.last()
            } else {
                area.last()
            };
            *previous = GridArea::new(first, last).expect("valid adjacent areas on one sheet");
        } else {
            areas.push(area);
        }
    }
    Ok(ReferenceLike::from_areas(areas).expect("nonempty areas from one sheet"))
}
/// Return the one-based row of the first area's top-left cell.
pub fn row(reference: &ReferenceLike) -> u32 {
    reference.areas()[0].first().row()
}
/// Return the one-based column of the first area's top-left cell.
pub fn column(reference: &ReferenceLike) -> u32 {
    reference.areas()[0].first().column()
}
/// Count cells across all areas or count one axis of the first area.
pub fn count(reference: &ReferenceLike, axis: RangeAxis) -> u64 {
    match axis {
        RangeAxis::Cells => reference.areas().iter().map(|a| a.cell_count()).sum(),
        RangeAxis::Rows => u64::from(reference.areas()[0].row_count()),
        RangeAxis::Columns => u64::from(reference.areas()[0].column_count()),
    }
}
/// Return a count as a 32-bit Automation integer when it fits, otherwise as a double.
pub fn count_value(count: u64) -> AutoValue {
    match i32::try_from(count) {
        Ok(n) => AutoValue::I4(n),
        Err(_) => AutoValue::R8(count as f64),
    }
}

/// The number that `text` writes, as Automation reads one for a member that wants a number: `" 255 "`, `"255.0"`, `"&HFF"`.
pub fn text_number(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.get(..2) {
        Some("&H" | "&h") => u32::from_str_radix(&text[2..], 16).ok().map(f64::from),
        _ => text.parse().ok().filter(|number: &f64| number.is_finite()),
    }
}

/// A bounded grid integer. A half goes to the even number, as in Excel: `Range("B2:D9")(2.5)` is the second cell.
/// `True` is -1, as Automation converts it: the macro recorder writes `SummaryBelowData:=True` for an enum.
pub fn integer(value: &AutoValue) -> Result<i64, AutoError> {
    let n = match value {
        AutoValue::I2(v) => f64::from(*v),
        AutoValue::I4(v) => f64::from(*v),
        AutoValue::R4(v) => f64::from(*v),
        AutoValue::R8(v) => *v,
        AutoValue::Empty | AutoValue::Bool(false) => 0.,
        AutoValue::Bool(true) => -1.,
        AutoValue::Text(v) => text_number(&v.to_string_lossy()).ok_or_else(type_mismatch)?,
        _ => return Err(type_mismatch()),
    };
    if !n.is_finite() || n.abs() > i32::MAX as f64 {
        return Err(AutoError::excel(1004, ""));
    }
    Ok(n.round_ties_even() as i64)
}

fn rectangle(
    sheet: calc_value::SheetId,
    row: i64,
    column: i64,
    rows: i64,
    columns: i64,
) -> Result<GridArea, AutoError> {
    let cell = |r, c| {
        CellKey::new(
            sheet,
            u32::try_from(r).unwrap_or(0),
            u32::try_from(c).unwrap_or(0),
        )
        .map_err(|_| AutoError::excel(1004, ""))
    };
    if rows <= 0 || columns <= 0 {
        return Err(AutoError::excel(1004, ""));
    }
    GridArea::new(
        cell(row, column)?,
        cell(row + rows - 1, column + columns - 1)?,
    )
    .map_err(|_| AutoError::excel(1004, ""))
}

fn lettered_column(text: &str) -> Result<Option<i64>, AutoError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Ok(None);
    }
    let index = text.bytes().try_fold(0i64, |index, byte| {
        index.checked_mul(26)?.checked_add(i64::from(byte.to_ascii_uppercase() - b'A' + 1))
    });
    index.filter(|index| *index <= i64::from(calc_value::MAX_COLUMNS))
        .map(Some)
        .ok_or_else(|| AutoError::excel(1004, ""))
}

fn column_index(value: &AutoValue) -> Result<i64, AutoError> {
    if let AutoValue::Text(text) = value
        && let Some(index) = lettered_column(&text.to_string_lossy())?
    {
        return Ok(index);
    }
    integer(value)
}

fn column_indices(value: &AutoValue) -> Result<(i64, i64), AutoError> {
    if let AutoValue::Text(text) = value
        && let Some((first, last)) = text.to_string_lossy().split_once(':')
    {
        let first = lettered_column(first)?.ok_or_else(type_mismatch)?;
        let last = lettered_column(last)?.ok_or_else(type_mismatch)?;
        return Ok((first.min(last), first.max(last)));
    }
    let index = column_index(value)?;
    Ok((index, index))
}

/// `Rows(2)`, `Rows("2")` and `Rows("2:5")`.
fn row_indices(value: &AutoValue) -> Result<(i64, i64), AutoError> {
    if let AutoValue::Text(text) = value {
        let text = text.to_string_lossy();
        let number = |part: &str| part.trim().trim_start_matches('$').parse::<i64>().map_err(|_| type_mismatch());
        if let Some((first, last)) = text.split_once(':') {
            let (first, last) = (number(first)?, number(last)?);
            return Ok((first.min(last), first.max(last)));
        }
        if let Ok(row) = number(&text) {
            return Ok((row, row));
        }
    }
    let index = integer(value)?;
    Ok((index, index))
}

/// Range.Item indexes relative to the first area's top-left; Cells resets Rows/Columns views.
pub fn item(
    reference: &ReferenceLike,
    axis: RangeAxis,
    row: &AutoValue,
    column: &AutoValue,
) -> Result<ReferenceLike, AutoError> {
    let a = reference.areas()[0];
    let (r, c, rows, columns) = if !column.is_missing() {
        let index = integer(row)?;
        if axis != RangeAxis::Cells {
            return Err(AutoError::excel(1004, ""));
        }
        (index - 1, column_index(column)? - 1, 1, 1)
    } else {
        match axis {
            RangeAxis::Cells => {
                let index = integer(row)?;
                let width = i64::from(a.column_count());
                (
                    (index - 1).div_euclid(width),
                    (index - 1).rem_euclid(width),
                    1,
                    1,
                )
            }
            RangeAxis::Rows => {
                let (first, last) = row_indices(row)?;
                (first - 1, 0, last - first + 1, i64::from(a.column_count()))
            }
            RangeAxis::Columns => {
                let (first, last) = column_indices(row)?;
                (0, first - 1, i64::from(a.row_count()), last - first + 1)
            }
        }
    };
    rectangle(
        a.sheet(),
        i64::from(a.first().row()) + r,
        i64::from(a.first().column()) + c,
        rows,
        columns,
    )
    .map(ReferenceLike::area)
}

fn transform_areas(
    reference: &ReferenceLike,
    mut transform: impl FnMut(GridArea) -> Result<GridArea, AutoError>,
) -> Result<ReferenceLike, AutoError> {
    let areas = reference
        .areas()
        .iter()
        .copied()
        .map(&mut transform)
        .collect::<Result<Vec<_>, _>>()?;
    ReferenceLike::from_areas(areas).map_err(|_| AutoError::excel(1004, ""))
}

/// Shift a single-area range by row and column offsets. Omitted offsets are zero.
pub fn offset(
    reference: &ReferenceLike,
    row: &AutoValue,
    column: &AutoValue,
) -> Result<ReferenceLike, AutoError> {
    if reference.area_count() != 1 {
        return Err(AutoError::not_modelled(
            "Range.Offset multi-area",
            "dc-1nbp.6",
        ));
    }
    transform_areas(reference, |a| {
        rectangle(
            a.sheet(),
            i64::from(a.first().row()) + if row.is_missing() { 0 } else { integer(row)? },
            i64::from(a.first().column())
                + if column.is_missing() {
                    0
                } else {
                    integer(column)?
                },
            i64::from(a.row_count()),
            i64::from(a.column_count()),
        )
    })
}

/// Set a single-area range's height and width from its top-left cell. Omitted dimensions keep their sizes.
pub fn resize(
    reference: &ReferenceLike,
    row: &AutoValue,
    column: &AutoValue,
) -> Result<ReferenceLike, AutoError> {
    if reference.area_count() != 1 {
        return Err(AutoError::not_modelled(
            "Range.Resize multi-area",
            "dc-1nbp.6",
        ));
    }
    transform_areas(reference, |a| {
        rectangle(
            a.sheet(),
            i64::from(a.first().row()),
            i64::from(a.first().column()),
            if row.is_missing() {
                i64::from(a.row_count())
            } else {
                integer(row)?
            },
            if column.is_missing() {
                i64::from(a.column_count())
            } else {
                integer(column)?
            },
        )
    })
}

/// Expand each area to full rows using the supplied last column.
pub fn entire_row(
    reference: &ReferenceLike,
    _: &AutoValue,
    _: &AutoValue,
) -> Result<ReferenceLike, AutoError> {
    transform_areas(reference, |a| {
        rectangle(
            a.sheet(),
            i64::from(a.first().row()),
            1,
            i64::from(a.row_count()),
            16_384,
        )
    })
}

/// Expand each area to full columns using the supplied last row.
pub fn entire_column(
    reference: &ReferenceLike,
    _: &AutoValue,
    _: &AutoValue,
) -> Result<ReferenceLike, AutoError> {
    transform_areas(reference, |a| {
        rectangle(
            a.sheet(),
            1,
            i64::from(a.first().column()),
            1_048_576,
            i64::from(a.column_count()),
        )
    })
}
