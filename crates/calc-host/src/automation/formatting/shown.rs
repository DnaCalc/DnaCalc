//! `Range.DisplayFormat` of cells with conditional formats (dc-3zb90): what a rule gives a cell stands before the cell's
//! own format, as the grid draws it.
use super::*;
use crate::{CellLook, LookColor, LookUnderline, StyleColor};

/// The most cells whose rules one property reads.
const MAX_CELLS: u64 = 65_536;

/// What the rules give the cell for this member of `Interior`, `Font` or `DisplayFormat`. `None`: the cell's own counts.
fn ruled(host: &HostState, look: &CellLook, class: &str, call: &Call<'_>) -> Result<Option<AutoValue>, AutoError> {
    let member = call.member.name.as_str();
    let color = |color: &LookColor| -> Result<AutoValue, AutoError> {
        let hex = match color {
            LookColor::Rgb(text) => text.get(text.len().saturating_sub(6)..).unwrap_or_default().to_owned(),
            LookColor::Indexed(index) => {
                let indexed = StyleColor { indexed: Some(index.to_string()), ..StyleColor::default() };
                host.resolved_style_color(&indexed).ok_or_else(format_error)?.trim_start_matches('#').to_owned()
            }
        };
        if member == "ColorIndex" {
            return super::super::chart_format::palette_index(&hex).map(AutoValue::I4);
        }
        let rgb = u32::from_str_radix(&hex, 16).map_err(|_| format_error())?;
        Ok(AutoValue::I4((rgb >> 16 | rgb & 0xFF00 | (rgb & 0xFF) << 16) as i32))
    };
    let unknown = || AutoError::not_modelled(format!("DisplayFormat.{class}.{member} of cells with conditional formats"), "dc-3zb90");
    Ok(match (class, member) {
        ("Interior", _) => match (&look.fill, member) {
            (None, _) => None,
            (Some(fill), "Color" | "ColorIndex") => Some(color(fill)?),
            // xlSolid.
            (Some(_), "Pattern") => Some(AutoValue::I4(1)),
            _ => return Err(unknown()),
        },
        ("Font", "Color" | "ColorIndex") => look.font_color.as_ref().map(color).transpose()?,
        ("Font", "ThemeColor" | "TintAndShade") if look.font_color.is_some() => return Err(unknown()),
        ("Font", "Bold") => look.bold.map(AutoValue::Bool),
        ("Font", "Italic") => look.italic.map(AutoValue::Bool),
        ("Font", "FontStyle") if look.bold.is_some() || look.italic.is_some() => return Err(unknown()),
        ("Font", "Strikethrough") => look.strike.map(AutoValue::Bool),
        // XlUnderlineStyle: none, single, double.
        ("Font", "Underline") => look.underline.map(|line| AutoValue::I4(match line {
            LookUnderline::None => -4142,
            LookUnderline::Single => 2,
            LookUnderline::Double => -4119,
        })),
        ("DisplayFormat", "NumberFormat") => look.number_format.as_deref().map(AutoValue::text),
        ("DisplayFormat", "Borders") if look.border.is_some() => return Err(unknown()),
        _ => None,
    })
}

impl WorkbookAutomation {
    /// A property of `DisplayFormat`, or of its interior or font: Null where the cells differ.
    pub(in crate::automation) fn shown_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let class = Descriptor::get().ty(call.interface).name.trim_start_matches('_').to_owned();
        let mut given: Vec<(GridArea, Option<AutoValue>)> = Vec::new();
        self.with_range(target, |access, _, range, _| {
            let host = Self::session_of(access, call)?.host();
            let sheet = range.areas()[0].sheet();
            let formats = host.conditional_formats(sheet);
            let ruled_areas: Vec<GridArea> = host.model().definitions().conditional_rules(sheet).iter().flat_map(|rule| rule.areas.clone()).collect();
            for area in range.areas() {
                if !ruled_areas.iter().any(|own| own.intersection(*area).is_some()) {
                    given.push((*area, None));
                    continue;
                }
                if area.cell_count() > MAX_CELLS {
                    return Err(AutoError::not_modelled("DisplayFormat of so many cells with conditional formats", "dc-3zb90"));
                }
                let (first, last) = (area.first(), area.last());
                let cells = (first.row()..=last.row()).flat_map(|row| (first.column()..=last.column()).map(move |column| (row, column)));
                for (row, column) in cells {
                    let at = CellKey::new(sheet, row, column).map_err(|_| format_error())?;
                    let own = GridArea::new(at, at).map_err(|_| format_error())?;
                    let value = formats.look(host, at).map(|look| ruled(host, &look, &class, call)).transpose()?.flatten();
                    given.push((own, value));
                }
            }
            Ok(AutoValue::Empty)
        })?;
        let mut shown: Option<AutoValue> = None;
        for (area, value) in given {
            let value = match value {
                Some(value) => value,
                None => {
                    let reference = ReferenceLike::from_areas(vec![area]).map_err(|_| format_error())?;
                    let AutoValue::Object(cells) = self.with_target(target, |access, _| self.acquire(access, &reference, RangeAxis::Cells))? else {
                        return Err(format_error());
                    };
                    let holder = match class.as_str() {
                        "Interior" | "Font" => match self.invoke_named(&cells, &class, InvokeKind::Get, &[])? {
                            AutoValue::Object(holder) => holder,
                            _ => return Err(format_error()),
                        },
                        _ => cells,
                    };
                    self.invoke_named(&holder, &call.member.name, InvokeKind::Get, &[])?
                }
            };
            if matches!(value, AutoValue::Null) || shown.as_ref().is_some_and(|shown| format!("{shown:?}") != format!("{value:?}")) {
                return Ok(AutoValue::Null);
            }
            shown = Some(value);
        }
        shown.ok_or_else(format_error)
    }
}
