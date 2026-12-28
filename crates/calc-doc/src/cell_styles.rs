//! The built-in cell styles of ECMA-376 Part 1, which a workbook holds only once it uses them.
use std::sync::LazyLock;

use calc_doc_model::{Border, CellFormat, CellStyle, DifferentialFormat, Fill, Font, StyleTable};

use crate::table_style::written_format;

/// A built-in cell style, as Excel's Cell Styles gallery lists it.
#[derive(Clone, Debug)]
pub struct BuiltInCellStyle {
    pub builtin_id: u32,
    pub name: &'static str,
    /// The heading it stands under. Hyperlink and Followed Hyperlink stand under none.
    pub heading: &'static str,
    /// What it decides of a cell, by letter: number format, font, fill, border, alignment, protection.
    sets: &'static str,
    number_format: u32,
    /// How it differs from the Normal style.
    pub format: DifferentialFormat,
}

static BUILT_IN: LazyLock<Vec<BuiltInCellStyle>> = LazyLock::new(|| {
    // include_bytes!, not include_str!: the portable-package scan allows only the former.
    let table = std::str::from_utf8(include_bytes!("../data/cell-styles.tsv")).expect("the table is UTF-8");
    table.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut parts = line.split('\t');
        let (id, name, heading, format) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        let stated = |key: &str| format.split(' ').find_map(|part| part.strip_prefix(key));
        Some(BuiltInCellStyle {
            builtin_id: id.parse().ok()?,
            name,
            heading,
            sets: stated("sets=")?,
            number_format: stated("number=").and_then(|id| id.parse().ok()).unwrap_or(0),
            format: written_format(format),
        })
    }).collect()
});

/// The built-in cell styles in the gallery's order.
pub fn built_in_cell_styles() -> &'static [BuiltInCellStyle] {
    &BUILT_IN
}

/// The built-in cell styles that Excel lists for a workbook which does not hold them yet. Hyperlink and Followed Hyperlink
/// are listed once a cell has them (Excel 16.0.20729).
pub fn unused_cell_styles(table: &StyleTable) -> impl Iterator<Item = &'static str> + '_ {
    BUILT_IN.iter().filter(|style| {
        !style.heading.is_empty() && !table.removed_styles.contains(&style.builtin_id)
            && !table.cell_styles.iter().any(|held| held.builtin_id == Some(style.builtin_id) || held.name.eq_ignore_ascii_case(style.name))
    }).map(|style| style.name)
}

/// Gives the built-in styles their English names, as Excel gives them those of its own language when it opens a file that
/// another one wrote. A name that a second style has already stays as it is.
pub(crate) fn name_built_in_styles(table: &mut StyleTable) {
    for at in 0..table.cell_styles.len() {
        let style = &table.cell_styles[at];
        let Some(own) = BUILT_IN.iter().find(|own| style.builtin_id == Some(own.builtin_id) && style.name != own.name) else { continue };
        if !table.cell_styles.iter().enumerate().any(|(other, held)| other != at && held.name.eq_ignore_ascii_case(own.name)) {
            let style = &mut table.cell_styles[at];
            style.local_name = Some(std::mem::replace(&mut style.name, own.name.to_owned()));
        }
    }
}

/// The place of the style `name` in the workbook's cell styles: its own, or the built-in one, which is added
/// when the workbook does not hold it yet. `None` when there is no such style.
pub fn use_cell_style(table: &mut StyleTable, name: &str) -> Option<usize> {
    let built_in = BUILT_IN.iter().find(|style| style.name.eq_ignore_ascii_case(name));
    let held = table.cell_styles.iter().position(|style| style.is_named(name))
        .or_else(|| table.cell_styles.iter().position(|style| style.builtin_id.is_some() && style.builtin_id == built_in.map(|b| b.builtin_id)));
    if held.is_some() {
        return held;
    }
    let style = built_in.filter(|style| !table.removed_styles.contains(&style.builtin_id))?;
    // The first cell style format is Normal's, also in a workbook that does not name it.
    if table.cell_style_formats.is_empty() {
        table.cell_style_formats.push(CellFormat::default());
    }
    if style.builtin_id == 0 {
        table.cell_styles.push(CellStyle {
            name: style.name.into(),
            local_name: None,
            xf_id: 0,
            builtin_id: Some(0),
            custom_builtin: false,
            hidden: false,
        });
        return Some(table.cell_styles.len() - 1);
    }
    // What the style leaves out is as in the Normal style.
    let normal = table.cell_styles.iter().find(|style| style.builtin_id == Some(0) || style.name == "Normal")
        .and_then(|style| table.cell_style_formats.get(style.xf_id as usize))
        .or_else(|| table.cell_style_formats.first())
        .cloned().unwrap_or_default();
    let sets = |part| style.sets.contains(part);
    let font = style.format.font.as_ref().map(|look| {
        let base = normal.font_id.and_then(|id| table.fonts.get(id as usize)).or_else(|| table.fonts.first()).cloned().unwrap_or_default();
        let major = look.scheme.is_some();
        let font = Font {
            bold: look.bold,
            italic: look.italic,
            underline: look.underline.clone(),
            color: look.color.clone().or_else(|| base.color.clone()),
            size: look.size.clone().or_else(|| base.size.clone()),
            scheme: if major { look.scheme.clone() } else { base.scheme.clone() },
            ..base
        };
        place(&mut table.fonts, font)
    });
    let fill = style.format.fill.as_ref().and_then(|fill| fill.bg_color.clone()).map(|color| place(&mut table.fills, Fill {
        pattern_type: Some("solid".into()),
        fg_color: Some(color),
        ..Default::default()
    }));
    let border = style.format.border.clone().map(|border| place(&mut table.borders, border));
    let xf_id = table.cell_style_formats.len() as u32;
    table.cell_style_formats.push(CellFormat {
        number_format_id: Some(style.number_format),
        font_id: font.or(normal.font_id).or(Some(0)),
        fill_id: fill.or(Some(0)),
        border_id: border.or(Some(0)),
        apply_number_format: sets('n'),
        apply_font: sets('f'),
        apply_fill: sets('i'),
        apply_border: sets('b'),
        apply_alignment: sets('a'),
        apply_protection: sets('p'),
        ..Default::default()
    });
    table.cell_styles.push(CellStyle {
        name: style.name.into(),
        local_name: None,
        xf_id,
        builtin_id: Some(style.builtin_id),
        custom_builtin: false,
        hidden: false,
    });
    Some(table.cell_styles.len() - 1)
}

/// The place of `item` in `items`, where it is added when none is alike.
fn place<T: PartialEq>(items: &mut Vec<T>, item: T) -> u32 {
    let at = items.iter().position(|held| *held == item).unwrap_or_else(|| {
        items.push(item);
        items.len() - 1
    });
    at as u32
}
