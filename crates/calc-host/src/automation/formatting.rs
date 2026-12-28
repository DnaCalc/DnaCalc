//! Worksheet formatting uses the authored Format Cells command and style table.
use super::*;
use crate::{
    Axis, AxisFormat, FiniteNumber, FormatPatch, HostState, SessionCommand, WorkbookCommand,
    format_samples, style_alignment,
};

pub(super) mod auto_format;
pub(in crate::automation) mod borders;
mod condition_rules;
pub(super) use condition_rules::ICON_SETS;
mod conditions;
pub(super) mod font;
mod gradient;
pub(super) mod interior;
mod shown;
mod merge;
pub(super) use conditions::{is_condition_part, subtract_areas};
pub(super) use interior::{color_bgr, color_index};
mod styles;

/// The class of the conditional format rule at that position of the sheet's list.
pub(super) fn condition_rule_class(session: &HostSession, sheet: SheetId, index: u32) -> Result<&'static str, AutoError> {
    conditions::rule_at(session, sheet, index).map(|(_, rule)| condition_rules::class_of(&rule.kind))
}

const OWNER: &str = "dc-oxh8w.2";
const AUTOFIT_OWNER: &str = "dc-igr0p";

type FitMeasurement<'a> = dyn Fn(&HostState, Axis, SheetId, Vec<CellKey>) -> Result<Vec<(u32, u64)>, String> + 'a;

scoped_tls_hkt::scoped_thread_local!(static AUTOFIT_MEASUREMENT: for<'a> &'a FitMeasurement<'a>);

/// What measures where neither the request nor the page does, such as for a COM add-in that can't wait for the page.
static PROGRAM_MEASUREMENT: std::sync::OnceLock<fn(&HostState, Axis, SheetId, Vec<CellKey>) -> Result<Vec<(u32, u64)>, String>> =
    std::sync::OnceLock::new();

/// Supply the text measurement of this program, once.
pub fn set_autofit_measurement(measure: fn(&HostState, Axis, SheetId, Vec<CellKey>) -> Result<Vec<(u32, u64)>, String>) {
    let _ = PROGRAM_MEASUREMENT.set(measure);
}

/// Supply text measurement for the workbook commands issued by an application request.
pub fn with_autofit_measurement<R>(measure: &FitMeasurement<'_>, command: impl FnOnce() -> R) -> R {
    AUTOFIT_MEASUREMENT.set(measure, command)
}

// Excel's XlHAlign and XlVAlign values paired with their OOXML spellings.
const HORIZONTAL: &[(i32, &str)] = &[
    (1, "general"),
    (-4131, "left"),
    (-4108, "center"),
    (-4152, "right"),
    (5, "fill"),
    (-4130, "justify"),
    (7, "centerContinuous"),
    (-4117, "distributed"),
];
const VERTICAL: &[(i32, &str)] = &[
    (-4107, "bottom"),
    (-4160, "top"),
    (-4108, "center"),
    (-4130, "justify"),
    (-4117, "distributed"),
];
const XL_VERTICAL_TEXT: i32 = -4166;
/// The numbers of Excel 4 that still name an alignment, and today's number (Excel 16.0.20729, 28 December 2026, dc-3zb90).
const OLD_HORIZONTAL: &[(i32, i32)] = &[(2, -4131), (3, -4108), (4, -4152), (6, -4130), (8, -4117)];
const OLD_VERTICAL: &[(i32, i32)] = &[(1, -4160), (2, -4108), (3, -4107), (4, -4130), (5, -4117)];

impl WorkbookAutomation {
    pub(super) fn register_formatting(handlers: &mut Handlers<Self>) {
        Self::register_range_font(handlers);
        Self::register_range_interior(handlers);
        Self::register_range_merge(handlers);
        Self::register_range_borders(handlers);
        Self::register_auto_format(handlers);
        Self::register_range_styles(handlers);
        Self::register_conditions(handlers);
        Self::register_condition_rules(handlers);
        handlers.on(
            "Range",
            "NumberFormat",
            InvokeKind::Get,
            Self::number_format,
        );
        handlers.on(
            "Range",
            "NumberFormat",
            InvokeKind::Put,
            Self::put_number_format,
        );
        handlers.on(
            "Range",
            "HorizontalAlignment",
            InvokeKind::Get,
            Self::horizontal_alignment,
        );
        handlers.on(
            "Range",
            "HorizontalAlignment",
            InvokeKind::Put,
            Self::put_horizontal_alignment,
        );
        handlers.on(
            "Range",
            "VerticalAlignment",
            InvokeKind::Get,
            Self::vertical_alignment,
        );
        handlers.on(
            "Range",
            "VerticalAlignment",
            InvokeKind::Put,
            Self::put_vertical_alignment,
        );
        handlers.on("Range", "Locked", InvokeKind::Get, Self::locked);
        handlers.on("Range", "PrefixCharacter", InvokeKind::Get, Self::prefix_character);
        handlers.on("Range", "Locked", InvokeKind::Put, Self::put_locked);
        handlers.on("Range", "FormulaHidden", InvokeKind::Get, Self::locked);
        handlers.on("Range", "FormulaHidden", InvokeKind::Put, Self::put_locked);
        for kind in [InvokeKind::Get, InvokeKind::Put] {
            handlers.on("Range", "NumberFormatLocal", kind, Self::number_format_local);
            handlers.on("Range", "ReadingOrder", kind, Self::reading_order);
        }
        handlers.on("Range", "Hidden", InvokeKind::Get, Self::range_hidden);
        handlers.on("Range", "Hidden", InvokeKind::Put, Self::put_range_hidden);
        handlers.on("Range", "AutoFit", InvokeKind::Method, Self::range_autofit);
        handlers.on("Range", "WrapText", InvokeKind::Get, Self::wrap_text);
        handlers.on("Range", "WrapText", InvokeKind::Put, Self::put_wrap_text);
        handlers.on("Range", "ShrinkToFit", InvokeKind::Get, Self::shrink_to_fit);
        handlers.on("Range", "ShrinkToFit", InvokeKind::Put, Self::put_shrink_to_fit);
        handlers.on("Range", "AddIndent", InvokeKind::Get, Self::add_indent);
        handlers.on("Range", "AddIndent", InvokeKind::Put, Self::put_add_indent);
        handlers.on("Range", "IndentLevel", InvokeKind::Get, Self::indent_level);
        handlers.on(
            "Range",
            "IndentLevel",
            InvokeKind::Put,
            Self::put_indent_level,
        );
        handlers.on("Range", "Orientation", InvokeKind::Get, Self::orientation);
        handlers.on(
            "Range",
            "Orientation",
            InvokeKind::Put,
            Self::put_orientation,
        );
        handlers.on(
            "Range",
            "ColumnWidth",
            InvokeKind::Get,
            |host, target, call| host.dimension(target, call, Axis::Columns),
        );
        handlers.on(
            "Range",
            "ColumnWidth",
            InvokeKind::Put,
            |host, target, call| host.put_dimension(target, call, Axis::Columns),
        );
        handlers.on(
            "Range",
            "RowHeight",
            InvokeKind::Get,
            |host, target, call| host.dimension(target, call, Axis::Rows),
        );
        handlers.on(
            "Range",
            "RowHeight",
            InvokeKind::Put,
            |host, target, call| host.put_dimension(target, call, Axis::Rows),
        );
        handlers.on(
            "Worksheet",
            "StandardHeight",
            InvokeKind::Get,
            Self::standard_height,
        );
    }

    fn horizontal_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::I4, |alignment| {
            format_enum_value(
                HORIZONTAL,
                alignment.and_then(|a| a.horizontal.as_deref()),
                call,
            )
        })
    }

    fn vertical_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::I4, |alignment| {
            format_enum_value(
                VERTICAL,
                alignment.and_then(|a| a.vertical.as_deref()),
                call,
            )
        })
    }

    fn wrap_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::Bool, |alignment| {
            Ok(alignment.is_some_and(|a| a.wrap_text))
        })
    }

    fn shrink_to_fit(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::Bool, |alignment| {
            Ok(alignment.is_some_and(|a| a.shrink_to_fit))
        })
    }

    fn put_shrink_to_fit(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            let shrink = &bool_format_arg(call, "Range.ShrinkToFit")?;
            Ok(FormatPatch {
                shrink: Some(*shrink),
                ..Default::default()
            })
        })
    }

    fn add_indent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::Bool, |alignment| {
            Ok(alignment.is_some_and(|a| a.justify_last_line))
        })
    }

    fn put_add_indent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            let indent = &bool_format_arg(call, "Range.AddIndent")?;
            Ok(FormatPatch {
                justify_last_line: Some(*indent),
                ..Default::default()
            })
        })
    }

    /// `Range.Locked`: True, False, or Null when the cells differ.
    fn locked(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_format(target, call, AutoValue::Bool, |host, style| {
            Ok(match call.member.name.as_str() {
                "Locked" => super::protection::style_locked(host, style),
                _ => super::protection::style_formula_hidden(host, style),
            })
        })
    }

    /// `NumberFormatLocal`: the number format as the region writes it.
    fn number_format_local(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let mut profile = None;
        self.with_range(target, |_, meta, _, _| {
            profile = meta.formats.profile;
            Ok(AutoValue::Empty)
        })?;
        if call.member.invoke == InvokeKind::Get {
            let held = self.number_format(target, call)?;
            return local_format_code(&held, profile, true, call);
        }
        let args = call.args.iter().map(|code| local_format_code(code, profile, false, call)).collect::<Result<Vec<_>, _>>()?;
        self.put_number_format(target, &call.with(args))
    }

    /// Reads or writes the object's `NumberFormat` in the region's form.
    pub(in crate::automation) fn format_code_local(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        profile: Option<crate::FormatProfile>,
    ) -> Reply {
        let translated = |code: &AutoValue, local: bool| local_format_code(code, profile, local, call);
        if call.member.invoke == InvokeKind::Get {
            return translated(&self.invoke_named(target, "NumberFormat", InvokeKind::Get, &call.args)?, true);
        }
        let args = call.args.iter().map(|code| translated(code, false)).collect::<Result<Vec<_>, _>>()?;
        self.invoke_named(target, "NumberFormat", call.member.invoke, &args)
    }

    /// `ReadingOrder`: xlContext, the only one a cell has here, reads from its text.
    /// `Range.ReadingOrder`. The grid draws every text by its own direction.
    fn reading_order(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.member.invoke == InvokeKind::Get {
            return self.read_alignment(target, call, AutoValue::I4, |alignment| {
                Ok(reading_order_value(alignment.and_then(|a| a.reading_order)))
            });
        }
        let order = reading_order_arg(call)?;
        self.put_format(target, call, || Ok(FormatPatch { reading_order: Some(order), ..Default::default() }))
    }

    /// `Range.PrefixCharacter`: the apostrophe a text was entered with, or an empty text
    /// (docs/research/ww36-2026-12-06/FINDINGS.md 6e). Null where the cells differ is assumed, as for formats.
    fn prefix_character(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = |quoted: bool| AutoValue::text(if quoted { "'" } else { "" });
        self.read_format(target, call, text, |host, style| Ok(host.style_quote_prefix(style)))
    }

    /// `Range.Locked = ...`: on a protected sheet only under `UserInterfaceOnly`; AllowFormattingCells does not cover it
    /// (mvf1 protection matrix, dc-irelq).
    fn put_locked(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let on = bool_format_arg(call, &call.label())?;
        let guard = |session: &HostSession, area: GridArea| {
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sheet, || {
                AutoError::excel(1004, format!("Unable to set the {} property of the Range class", call.member.name))
            })
        };
        self.mutate_areas_guarded(target, call, OWNER, guard, |_, range| {
            Ok(SessionCommand::Command(WorkbookCommand::FormatCells {
                areas: range.areas().to_vec(),
                patch: match call.member.name.as_str() {
                    "Locked" => FormatPatch { locked: Some(on), ..Default::default() },
                    _ => FormatPatch { hidden: Some(on), ..Default::default() },
                },
            }))
        })
    }

    fn indent_level(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::I4, |alignment| {
            let indent = alignment.and_then(|a| a.indent.as_deref()).unwrap_or("0");
            indent.parse().map_err(|_| {
                AutoError::not_modelled(format!("Range.IndentLevel stored as {indent}"), OWNER)
            })
        })
    }

    fn put_indent_level(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            Ok(FormatPatch {
                indent: Some(indent_arg(call)?),
                ..Default::default()
            })
        })
    }

    fn orientation(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.read_alignment(target, call, AutoValue::I4, |alignment| {
            let rotation = alignment
                .and_then(|a| a.text_rotation.as_deref())
                .unwrap_or("0");
            match rotation.parse::<i32>() {
                Ok(0) => Ok(XL_HORIZONTAL),
                Ok(90) => Ok(XL_UPWARD),
                Ok(180) => Ok(XL_DOWNWARD),
                Ok(n @ 1..=89) => Ok(n),
                Ok(n @ 91..=180) => Ok(90 - n),
                Ok(255) => Ok(XL_VERTICAL_TEXT),
                _ => Err(AutoError::not_modelled(
                    format!("Range.Orientation stored as {rotation}"),
                    OWNER,
                )),
            }
        })
    }

    fn put_orientation(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            Ok(FormatPatch {
                rotation: Some(rotation_arg(call)?),
                ..Default::default()
            })
        })
    }

    fn standard_height(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let ObjectKey::Worksheet { sheet, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Worksheet.StandardHeight inside a worksheet invocation",
                    OWNER,
                ));
            };
            Ok(AutoValue::R8(session.host().default_row_points(sheet)))
        })
    }

    fn dimension(&self, target: &ObjectRef, call: &Call<'_>, axis: Axis) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    OWNER,
                ));
            };
            let host = session.host();
            let sheet = range.sheet();
            check_dimension_font(host, axis, call)?;
            let size = |format| match axis {
                Axis::Rows => host.row_points_of(sheet, format),
                Axis::Columns => host.column_characters_of(sheet, format),
            };
            let definitions = host.model().definitions();
            // A row that a filter hides has no height either (Excel 16.0.20729).
            let filtered = axis == Axis::Rows && range.areas().iter().any(|area| {
                let (first, last) = axis_span(*area, axis);
                definitions.hidden_rows(sheet, first, last).next().is_some()
            });
            let visible = filtered.then(|| definitions.visible_axis_layouts_for(sheet));
            let layouts = visible.as_ref().unwrap_or(definitions.axis_layouts());
            let mut uniform = None;
            for area in range.areas() {
                let (first, last) = axis_span(*area, axis);
                let mut explicit = 0;
                for (_, format) in layouts
                    .bands(sheet, axis)
                    .skip_while(|(index, _)| *index < first)
                    .take_while(|(index, _)| *index <= last)
                {
                    let current = size(format);
                    if *uniform.get_or_insert(current) != current {
                        return Ok(AutoValue::Null);
                    }
                    explicit += 1;
                }
                if explicit < last - first + 1 {
                    let default = size(AxisFormat::default());
                    if *uniform.get_or_insert(default) != default {
                        return Ok(AutoValue::Null);
                    }
                }
            }
            Ok(AutoValue::R8(
                uniform.unwrap_or_else(|| size(AxisFormat::default())),
            ))
        })
    }

    fn range_hidden(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |_, meta, range, view| {
            let area = range.areas()[0];
            let axis = hidden_axis(area, view, "get")?;
            let (first, _) = axis_span(area, axis);
            // Excel reads the visibility of the first band in a mixed range.
            Ok(AutoValue::Bool(meta.model.definitions().band_hidden(area.sheet(), axis, first)))
        })
    }

    fn put_range_hidden(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let hidden = &bool_format_arg(call, "Range.Hidden")?;
        if let Some(areas) = self.several_areas(target)? {
            for area in areas {
                self.put_range_hidden(&area, call)?;
            }
            return Ok(AutoValue::Empty);
        }
        let view = match target.key {
            ObjectKey::RangeView { axis, .. } => axis,
            _ => RangeAxis::Cells,
        };
        let guard = |session: &HostSession, area: GridArea| {
            let rows = hidden_axis(area, view, "set")? == Axis::Rows;
            self.guard_dimension(session, area.sheet(), rows, "Hidden")
        };
        self.mutate_range_guarded(target, call, OWNER, guard, |_, range| {
            let area = range.areas()[0];
            let axis = hidden_axis(area, view, "set")?;
            let (first, last) = axis_span(area, axis);
            Ok(SessionCommand::Command(WorkbookCommand::AxisFormat {
                sheet: area.sheet(),
                rows: axis == Axis::Rows,
                first,
                count: last - first + 1,
                size_bits: None,
                hidden: Some(*hidden),
            }))
        })
    }

    fn put_dimension(&self, target: &ObjectRef, call: &Call<'_>, axis: Axis) -> Reply {
        format_arity(call, 1)?;
        let size = number_format_arg(call)?;
        let rows = axis == Axis::Rows;
        let limit = if rows { 409.5 } else { 255.0 };
        if !(0.0..=limit).contains(&size) {
            return Err(format_error());
        }
        if let Some(areas) = self.several_areas(target)? {
            for area in areas {
                self.put_dimension(&area, call, axis)?;
            }
            return Ok(AutoValue::Empty);
        }
        let property = if rows { "RowHeight" } else { "ColumnWidth" };
        let guard = |session: &HostSession, area: GridArea| self.guard_dimension(session, area.sheet(), rows, property);
        self.mutate_range_guarded(target, call, OWNER, guard, |session, range| {
            let area = range.areas()[0];
            if !rows && size > 0.0 {
                check_dimension_font(session.host(), axis, call)?;
            }
            let (first, last) = axis_span(area, axis);
            Ok(SessionCommand::Command(WorkbookCommand::AxisFormat {
                sheet: area.sheet(),
                rows,
                first,
                count: last - first + 1,
                size_bits: Some(size.to_bits()),
                hidden: None,
            }))
        })
    }

    fn range_autofit(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        if let Some(areas) = self.several_areas(target)? {
            for area in areas {
                self.range_autofit(&area, call)?;
            }
            return Ok(AutoValue::Bool(true));
        }
        let view = match target.key {
            ObjectKey::RangeView { axis, .. } => axis,
            _ => RangeAxis::Cells,
        };
        let failure = || AutoError::excel(1004, "AutoFit method of Range class failed");
        let axis_for = |area| band_axis(area, view).ok_or_else(failure);
        let guard = |session: &HostSession, area: GridArea| {
            let edit = match axis_for(area)? {
                Axis::Rows => crate::ProtectedEdit::Rows,
                Axis::Columns => crate::ProtectedEdit::Columns,
            };
            self.guard_edit_as(session, area.sheet(), edit, failure)
        };
        self.mutate_range_guarded(target, call, AUTOFIT_OWNER, guard, |session, range| {
            let area = range.areas()[0];
            let axis = axis_for(area)?;
            let host = session.host();
            let sheet = area.sheet();
            let unavailable = |reason: &str| AutoError::not_modelled(
                format!("Range.AutoFit: {reason}"), AUTOFIT_OWNER,
            );
            let own = AUTOFIT_MEASUREMENT.is_set() || PROGRAM_MEASUREMENT.get().is_some();
            let served = self.host.fit_contents(area, axis == Axis::Rows)
                .filter(|sizes| !(own && matches!(sizes, Err(AutoError::NotModelled { .. }))));
            if let Some(sizes) = served {
                return Ok(SessionCommand::Command(WorkbookCommand::FitContents {
                    sheet,
                    rows: axis == Axis::Rows,
                    revision: host.revision().get(),
                    sizes: sizes?.into_iter().map(|(band, size)| (band, size.to_bits())).collect(),
                }));
            }
            if !own {
                return Err(unavailable("no displayed text measurement is available"));
            }
            if axis == Axis::Columns
                && crate::facts::maximum_digit_width_at(host.styles(), 96.0) != Some(7.0)
            {
                return Err(unavailable("the Normal font needs a different character width"));
            }
            let layouts = host.model().definitions().visible_axis_layouts_for(sheet);
            // A column is fitted to the texts of hidden rows too, also when it is hidden itself (Excel 16.0.20729).
            let keys = crate::presentation_commands::autofit_samples(host, area, axis == Axis::Rows, |at| {
                axis == Axis::Columns
                    || !layouts.get(sheet, Axis::Rows, at.row()).hidden() && !layouts.get(sheet, Axis::Columns, at.column()).hidden()
            }).map_err(|reason| unavailable(&reason))?;
            let bands: std::collections::BTreeSet<_> = keys.iter().map(|at| match axis {
                Axis::Rows => at.row(),
                Axis::Columns => at.column(),
            }).collect();
            let sizes = if keys.is_empty() {
                Vec::new()
            } else {
                match PROGRAM_MEASUREMENT.get() {
                    Some(measure) if !AUTOFIT_MEASUREMENT.is_set() => measure(host, axis, sheet, keys),
                    _ => AUTOFIT_MEASUREMENT.with(|measure| measure(host, axis, sheet, keys)),
                }.map_err(|reason| unavailable(&reason))?
            };
            if sizes.len() > bands.len() || sizes.iter().any(|(index, _)| !bands.contains(index)) {
                return Err(unavailable("the measurement included an unrequested band"));
            }
            Ok(SessionCommand::Command(WorkbookCommand::FitContents {
                sheet,
                rows: axis == Axis::Rows,
                revision: host.revision().get(),
                sizes,
            }))
        })
    }

    fn read_alignment<T: PartialEq>(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        value: impl Fn(T) -> AutoValue,
        property: impl Fn(Option<&calc_doc_model::Alignment>) -> Result<T, AutoError>,
    ) -> Reply {
        self.read_format(target, call, value, |host, style| {
            property(style_alignment(host.styles(), style))
        })
    }

    fn read_format<T: PartialEq>(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        value: impl Fn(T) -> AutoValue,
        property: impl Fn(&HostState, u32) -> Result<T, AutoError>,
    ) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    OWNER,
                ));
            };
            let host = session.host();
            let samples = format_samples(host, range.areas())
                .map_err(|reason| AutoError::not_modelled(reason, OWNER))?;
            let mut values = samples
                .into_iter()
                .map(|at| property(host, host.cell_style(at)));
            let first = values.next().ok_or_else(format_error)??;
            for current in values {
                if current? != first {
                    return Ok(AutoValue::Null);
                }
            }
            Ok(value(first))
        })
    }

    fn put_horizontal_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            Ok(FormatPatch {
                horizontal: Some(format_enum_keyword(HORIZONTAL, OLD_HORIZONTAL, call)?),
                ..Default::default()
            })
        })
    }

    fn put_vertical_alignment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            Ok(FormatPatch {
                vertical: Some(format_enum_keyword(VERTICAL, OLD_VERTICAL, call)?),
                ..Default::default()
            })
        })
    }

    fn put_wrap_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_format(target, call, || {
            let wrap = &bool_format_arg(call, "Range.WrapText")?;
            Ok(FormatPatch {
                wrap: Some(*wrap),
                ..Default::default()
            })
        })
    }

    fn number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Range.NumberFormat inside a worksheet invocation",
                    OWNER,
                ));
            };
            let host = session.host();
            let samples = format_samples(host, range.areas())
                .map_err(|reason| AutoError::not_modelled(reason, OWNER))?;
            let mut uniform = None;
            for at in samples {
                let code = host
                    .style_number_format(host.styles(), host.cell_style(at))
                    .ok_or_else(|| {
                        AutoError::not_modelled(
                            "Range.NumberFormat for an unknown format ID",
                            OWNER,
                        )
                    })?;
                if uniform.is_some_and(|prior| prior != code) {
                    return Ok(AutoValue::Null);
                }
                uniform = Some(code);
            }
            let code = uniform.unwrap_or("General");
            if call.member.name != "NumberFormat" || !in_american(call) {
                return Ok(AutoValue::text(code));
            }
            let first = host.styles().cell_formats.get(host.cell_style(range.areas()[0].first()) as usize);
            let id = first.and_then(|format| format.number_format_id);
            // A format of the region that a file names by number: 44 has the dollar and parentheses for negative numbers.
            if let Some(id) = id.filter(|id| *id != 0) && host.builtin_format(id) == Some(code) {
                return Ok(AutoValue::text(calc_doc_model::builtin_number_format(id).unwrap_or(code)));
            }
            Ok(AutoValue::text(&american_code(host.entry_environment().profile, id, code)))
        })
    }

    fn put_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 1)?;
        let code = match call.arg(0) {
            AutoValue::Text(text) => String::from_utf16(text.utf16_code_units())
                .map_err(|_| AutoError::not_modelled("Range.NumberFormat with unpaired UTF-16", OWNER))?,
            // `NumberFormat = 0` for "0".
            value => super::report_draw::number(value).map(|number| number.to_string())
                .map_err(|_| format_error())?,
        };
        // An empty text is General, and a bracket has to be closed (Excel 16.0.20729).
        let code = if code.is_empty() { "General".to_owned() } else { code };
        if bracket_stays_open(&code) {
            return Err(format_error());
        }
        let profile = self.metadata()?.formats.profile.filter(|_| call.member.name == "NumberFormat" && in_american(call));
        let code = profile.map_or(code.clone(), |profile| code_of_region(&profile, &code));
        let patch = FormatPatch { number_format: Some(code.clone()), ..Default::default() };
        self.mutate_format_areas(target, call, OWNER, |session, range| {
            patch.validate().map_err(|_| format_error())?;
            let areas = range.areas().to_vec();
            // As in the page, the column of one cell grows with its number.
            if let [cell] = areas.as_slice() && cell.cell_count() == 1 {
                let host = session.host();
                let widths = crate::number_width::widen_for_format(host, cell.first(), &code);
                if !widths.is_empty() {
                    let mut edits = crate::prepare_format_cells(host, &areas, &patch, &Default::default())
                        .map_err(|reason| AutoError::not_modelled(reason, OWNER))?;
                    edits.extend(widths);
                    return Ok(SessionCommand::Edit { edits });
                }
            }
            Ok(SessionCommand::Command(WorkbookCommand::FormatCells { areas, patch: patch.clone() }))
        })
    }

    fn put_format(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        patch: impl Fn() -> Result<FormatPatch, AutoError>,
    ) -> Reply {
        format_arity(call, 1)?;
        self.mutate_format_areas(target, call, OWNER, |_, range| {
            let patch = patch()?;
            patch.validate().map_err(|_| format_error())?;
            Ok(SessionCommand::Command(WorkbookCommand::FormatCells {
                areas: range.areas().to_vec(),
                patch,
            }))
        })
    }
}

/// A format code in the region's form (`local`) or in that of US English.
fn local_format_code(code: &AutoValue, profile: Option<crate::FormatProfile>, local: bool, call: &Call<'_>) -> Reply {
    match code.as_text() {
        Some(text) => format_code_separators(&text, profile, local)
            .map(|code| AutoValue::text(&code))
            .ok_or_else(|| AutoError::not_modelled(format!("{} for this language", call.label()), OWNER)),
        None => Ok(code.clone()),
    }
}

/// Whether the caller speaks US English: VBA always does. A COM client says its locale with each call, and one in the
/// region's own reads and writes format codes as the region has them (Excel 16.0.20625, en-ZA, dc-xepkm).
fn in_american(call: &Call<'_>) -> bool {
    matches!(call.lcid, 0 | 0x409)
}

/// The currency symbol before the amount, for a region that writes it there in place of the dollar.
fn own_currency(profile: &crate::FormatProfile) -> Option<&'static str> {
    use calc_func::locale::{CurrencyPlacement, CurrencySpacing};
    (profile.currency_symbol != "$" && !profile.currency_symbol.contains('$')
        && profile.currency_placement == CurrencyPlacement::Before && profile.currency_spacing == CurrencySpacing::None)
        .then_some(profile.currency_symbol)
}

/// `code` with each symbol `from` before a digit as `to`. Texts, brackets and escaped letters stay.
fn with_currency(code: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let (mut rest, mut within, mut escaped) = (code, None, false);
    while let Some(c) = rest.chars().next() {
        if within.is_none() && !escaped
            && let Some(after) = rest.strip_prefix(from).filter(|after| after.starts_with(['#', '0', '?']))
        {
            out.push_str(to);
            rest = after;
            continue;
        }
        match within {
            Some(end) if c == end => within = None,
            None if !escaped => within = match c { '"' => Some('"'), '[' => Some(']'), _ => None },
            _ => {}
        }
        escaped = within.is_none() && !escaped && matches!(c, '\\' | '_' | '*');
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The format code that `NumberFormat = code` gives a cell: `$#,##0` is the region's currency, which Excel shows as `R1,234`
/// in South Africa (Excel 16.0.20729).
fn code_of_region(profile: &crate::FormatProfile, code: &str) -> String {
    own_currency(profile).map_or_else(|| code.to_owned(), |symbol| with_currency(code, "$", symbol))
}

/// `NumberFormat` of a cell whose format is `code`, the number `id`: the built-in formats and the region's currency as US English
/// writes them.
fn american_code(profile: Option<crate::FormatProfile>, id: Option<u32>, code: &str) -> String {
    let Some(profile) = profile else { return code.to_owned() };
    match id {
        Some(id @ (14..=16 | 20..=22)) => calc_doc_model::builtin_number_format(id).unwrap_or(code).to_owned(),
        Some(id @ (6 | 8)) if crate::format::regional_currency(&profile, id == 8).as_deref() == Some(code) => {
            if id == 8 { "$#,##0.00_);[Red]($#,##0.00)" } else { "$#,##0_);[Red]($#,##0)" }.to_owned()
        }
        _ => own_currency(&profile).map_or_else(|| code.to_owned(), |symbol| with_currency(code, symbol, "$")),
    }
}

fn check_dimension_font(host: &HostState, axis: Axis, call: &Call<'_>) -> Result<(), AutoError> {
    if axis == Axis::Columns && crate::facts::maximum_digit_width_at(host.styles(), 96.0).is_none()
    {
        return Err(AutoError::not_modelled(
            format!("{} with an unmeasured Normal font", call.label()),
            OWNER,
        ));
    }
    Ok(())
}

/// xlContext, xlLTR or xlRTL for the direction that a file holds.
fn reading_order_value(order: Option<u8>) -> i32 {
    match order { Some(1) => -5003, Some(2) => -5004, _ => -5002 }
}

fn reading_order_arg(call: &Call<'_>) -> Result<u8, AutoError> {
    match integral_format_arg(call)? {
        -5002 | 1 => Ok(0),
        -5003 | 2 => Ok(1),
        -5004 => Ok(2),
        _ => Err(format_error()),
    }
}

fn hidden_axis(area: GridArea, view: RangeAxis, verb: &str) -> Result<Axis, AutoError> {
    band_axis(area, view).ok_or_else(|| AutoError::excel(
        1004,
        format!("Unable to {verb} the Hidden property of the Range class"),
    ))
}

fn band_axis(area: GridArea, view: RangeAxis) -> Option<Axis> {
    match view {
        RangeAxis::Rows => Some(Axis::Rows),
        RangeAxis::Columns => Some(Axis::Columns),
        RangeAxis::Cells => match (
            area.column_count() == calc_value::MAX_COLUMNS,
            area.row_count() == calc_value::MAX_ROWS,
        ) {
            (true, false) => Some(Axis::Rows),
            (false, true) => Some(Axis::Columns),
            _ => None,
        },
    }
}

fn axis_span(area: GridArea, axis: Axis) -> (u32, u32) {
    match axis {
        Axis::Rows => (area.first().row(), area.last().row()),
        Axis::Columns => (area.first().column(), area.last().column()),
    }
}

fn format_arity(call: &Call<'_>, expected: usize) -> Result<(), AutoError> {
    if call.args.len() != expected {
        return Err(format_error());
    }
    Ok(())
}

/// A Boolean format argument as Excel takes it: True or False, or a number (non-zero is True), so `.ShrinkToFit = 1`
/// and `Rows(2).Hidden = 1` work as Strikethrough's already did (mvr1 finding 11). Other types stay refused.
fn bool_format_arg(call: &Call<'_>, member: &str) -> Result<bool, AutoError> {
    match call.arg(0) {
        AutoValue::Bool(_) | AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R4(_) | AutoValue::R8(_) => {
            geometry::boolean(call.arg(0))
        }
        AutoValue::Text(text) => match text.to_string_lossy().trim().to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            text => geometry::text_number(text).map(|number| number != 0.0).ok_or_else(geometry::type_mismatch),
        },
        _ => Err(AutoError::not_modelled(format!("{member} coercion"), OWNER)),
    }
}

/// What Excel says of a `ColorIndex` that no palette entry has (16.0.20729, 26 December 2026, dc-jiaqa).
fn index_error() -> AutoError {
    AutoError::excel(9, "Subscript out of range")
}

fn format_error() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// The file's theme index for XlThemeColor `value` (1..=12): `value - 1`, with no swap
/// (dc-kkbny). The file index already counts lt1 before dk1, which calc-doc's resolver swaps
/// against the scheme's dk1-first order; so xlThemeColorDark1 (1) is Background 1, white.
fn theme_index(value: i32) -> Option<i32> {
    (1..=12).contains(&value).then(|| value - 1)
}

/// Excel raises 9 "Subscript out of range" for a ThemeColor outside 1..=12 (Windows answer
/// mac1-answers-2 step 10: 0 and 13).
fn theme_color_arg(call: &Call<'_>) -> Result<u8, AutoError> {
    theme_index(integral_format_arg(call)?)
        .map(|index| index as u8)
        .ok_or_else(|| AutoError::excel(9, "Subscript out of range"))
}

fn read_theme_color(color: Option<&calc_doc_model::StyleColor>) -> Option<i32> {
    color
        .and_then(|color| color.theme.as_deref())
        .and_then(|index| index.trim().parse::<i32>().ok())
        .filter(|index| (0..12).contains(index))
        .map(|index| index + 1)
}

fn tint_arg(call: &Call<'_>) -> Result<FiniteNumber, AutoError> {
    FiniteNumber::new(tint_value(call)?).ok_or_else(format_error)
}

/// A tint as Excel keeps it, in whole parts of 32,767: 0.4 becomes 0.399975585192419 (Excel 16.0.20729).
fn tint_value(call: &Call<'_>) -> Result<f64, AutoError> {
    const PARTS: f64 = 32_767.0;
    // A text and a number beyond 1 give this error, not 1004 (Excel 16.0.20729).
    let wrong = || AutoError::excel(5, "Invalid procedure call or argument");
    let value = super::report_draw::number(call.arg(0)).map_err(|_| wrong())?;
    if !(-1.0..=1.0).contains(&value) {
        return Err(wrong());
    }
    let parts = value * PARTS;
    let whole = if (parts - parts.round()).abs() < 1e-3 { parts.round() } else { parts.trunc() };
    Ok(whole / PARTS + 0.0)
}

fn read_style_tint(color: Option<&calc_doc_model::StyleColor>) -> Result<f64, AutoError> {
    let Some(tint) = color.and_then(|color| color.tint.as_deref()) else {
        return Ok(0.0);
    };
    tint.trim()
        .parse::<f64>()
        .ok()
        .filter(|number| (-1.0..=1.0).contains(number))
        .ok_or_else(|| AutoError::not_modelled("A stored TintAndShade value outside its range", OWNER))
}

/// The number of a color. `Color` is a Double, its index and theme color are Longs (Excel 16.0.20729).
fn color_number(member: &str, value: i32) -> AutoValue {
    if member == "Color" { AutoValue::R8(f64::from(value)) } else { AutoValue::I4(value) }
}

/// A number, also as text: `Interior.Color = "16777215"`, `Font.Size = "12"`.
fn number_format_arg(call: &Call<'_>) -> Result<f64, AutoError> {
    match call.arg(0) {
        AutoValue::Text(text) => geometry::text_number(&text.to_string_lossy()).ok_or_else(geometry::type_mismatch),
        value => super::report_draw::number(value).map_err(|_| format_error()),
    }
}

/// A whole number. A part of one is rounded: `ColorIndex = 3.4` is 3 (Excel 16.0.20729).
fn integral_format_arg(call: &Call<'_>) -> Result<i32, AutoError> {
    let value = number_format_arg(call)?.round_ties_even();
    let integer = value as i32;
    if f64::from(integer) != value {
        return Err(format_error());
    }
    Ok(integer)
}

/// A color as a number: more than a Long holds is an overflow (Excel 16.0.20729).
fn color_arg(call: &Call<'_>) -> Result<i32, AutoError> {
    match call.arg(0) {
        AutoValue::Bool(_) => Err(format_error()),
        _ if number_format_arg(call)?.abs() > f64::from(i32::MAX) => Err(AutoError::excel(6, "Overflow")),
        _ => integral_format_arg(call),
    }
}

/// The color that a member of another object is given as a number.
pub(super) fn color_of(call: &Call<'_>) -> Result<crate::FillColor, AutoError> {
    Ok(borders::rgb_color(color_arg(call)?))
}

/// A number of one of Excel's lists, where the numbers of Excel 4 count too and True is 1.
fn listed_format_arg(old: &[(i32, i32)], call: &Call<'_>) -> Result<i32, AutoError> {
    let value = match call.arg(0) {
        AutoValue::Bool(on) => i32::from(*on),
        _ => integral_format_arg(call)?,
    };
    Ok(old.iter().find(|(number, _)| *number == value).map_or(value, |(_, now)| *now))
}

/// An indentation: a part of one is cut off, and less than none is the most there is (Excel 16.0.20729).
fn indent_arg(call: &Call<'_>) -> Result<u16, AutoError> {
    const MOST: f64 = 250.0;
    match number_format_arg(call)?.trunc() {
        level if level < 0.0 => Ok(MOST as u16),
        level if level <= MOST => Ok(level as u16),
        _ => Err(format_error()),
    }
}

const XL_HORIZONTAL: i32 = -4128;
const XL_UPWARD: i32 = -4171;
const XL_DOWNWARD: i32 = -4170;

/// The direction of a text in degrees, 255 for letters below each other.
fn rotation_arg(call: &Call<'_>) -> Result<i16, AutoError> {
    match integral_format_arg(call)? {
        degrees @ -90..=90 => Ok(degrees as i16),
        XL_HORIZONTAL => Ok(0),
        XL_UPWARD => Ok(90),
        XL_DOWNWARD => Ok(-90),
        XL_VERTICAL_TEXT | 255 => Ok(255),
        _ => Err(format_error()),
    }
}

/// Whether a number format opens a bracket and doesn't close it, outside its texts.
fn bracket_stays_open(code: &str) -> bool {
    let (mut open, mut quoted) = (false, false);
    let mut letters = code.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if !open => quoted = !quoted,
            '\\' | '_' | '*' if !quoted && !open => _ = letters.next(),
            '[' if !quoted => open = true,
            ']' if !quoted => open = false,
            _ => {}
        }
    }
    open
}

fn format_enum_value(
    values: &[(i32, &str)],
    keyword: Option<&str>,
    call: &Call<'_>,
) -> Result<i32, AutoError> {
    let Some(keyword) = keyword else {
        return Ok(values[0].0);
    };
    values
        .iter()
        .find(|(_, name)| *name == keyword)
        .map(|(value, _)| *value)
        .ok_or_else(|| {
            AutoError::not_modelled(format!("{} stored as {keyword}", call.label()), OWNER)
        })
}

fn format_enum_keyword(values: &[(i32, &str)], old: &[(i32, i32)], call: &Call<'_>) -> Result<String, AutoError> {
    let value = listed_format_arg(old, call)?;
    values
        .iter()
        .find(|(constant, _)| *constant == value)
        .map(|(_, name)| (*name).to_owned())
        .ok_or_else(format_error)
}

/// A number format code with its decimal and thousands separators as `profile` writes them, or, not `local`, back from
/// that. None where the language has its own letters for the parts of a date and the code holds letters.
fn format_code_separators(code: &str, profile: Option<crate::FormatProfile>, local: bool) -> Option<String> {
    let Some(profile) = profile else { return Some(code.to_owned()) };
    let (decimal, thousands) = (profile.decimal_separator.chars().next()?, profile.thousands_separator.chars().next()?);
    let english = profile.id.stable_name().starts_with("en-");
    let mut out = String::new();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            // Quoted text, a color or condition, and a character after a backslash stay.
            '"' | '[' => {
                let end = if c == '"' { '"' } else { ']' };
                out.push(c);
                for inside in chars.by_ref() {
                    out.push(inside);
                    if inside == end {
                        break;
                    }
                }
            }
            '\\' | '_' | '*' => {
                out.push(c);
                out.extend(chars.next());
            }
            c if !english && c.is_ascii_alphabetic() && c != 'E' => return None,
            '.' if local => out.push(decimal),
            ',' if local => out.push(thousands),
            c if !local && c == decimal => out.push('.'),
            c if !local && c == thousands => out.push(','),
            // A point or comma that separates nothing in this region is only a character.
            '.' | ',' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    Some(out)
}
