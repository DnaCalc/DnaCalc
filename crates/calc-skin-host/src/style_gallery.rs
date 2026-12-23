//! What Format as Table and Cell Styles offer: the workbook's own styles, then the built-in ones, each with a
//! sample in the workbook's colours (dc-s9mzo).
use calc_doc::cell_styles::built_in_cell_styles;
use calc_doc::look::{Appearance, CellLook, LookColor, appearance};
use calc_doc::table_style::{TableDress, TableRow, TableShape, built_in_table_styles};
use calc_doc_model::{Border, BorderEdge, CellStyle, DifferentialFormat, StyleTable, TableStyle};
use calc_host::HostState;
use calc_host::value::CellKey;
use calc_skin::{StyleChoice, StyleChoices, StyleSample};

const CUSTOM: &str = "Custom";

fn rgb(host: &HostState, color: &LookColor) -> Option<[u8; 3]> {
    match color {
        LookColor::Rgb(rgb) => crate::query::rgb_channels(rgb),
        LookColor::Indexed(index) => host.indexed_color(*index).as_deref().and_then(crate::query::rgb_channels),
    }
}

fn line(host: &HostState, edge: Option<&BorderEdge>) -> Option<[u8; 3]> {
    let edge = edge.filter(|edge| edge.style.as_deref().is_some_and(|line| line != "none"))?;
    let color = edge.color.as_ref().and_then(|color| host.resolved_style_color(color));
    Some(color.as_deref().and_then(crate::query::rgb_channels).unwrap_or_default())
}

/// The workbook's table styles for the table at `at`, or for a new one.
pub(crate) fn tables(host: &HostState, at: CellKey) -> StyleChoices {
    let table = host.model().definitions().tables().iter().find(|table| table.area.contains(at));
    let own = host.styles().table_styles.iter().flat_map(|styles| &styles.custom).filter(|style| style.table);
    let named = own.map(|style| (style.name.clone(), style.name.clone(), CUSTOM.to_owned()))
        .chain(built_in_table_styles().filter_map(|name| {
            // `TableStyleMedium2` is Table Style Medium 2, under Medium.
            let place = name.strip_prefix("TableStyle")?;
            let digit = place.find(|letter: char| letter.is_ascii_digit())?;
            let (kind, number) = place.split_at(digit);
            Some((name.to_owned(), format!("Table Style {kind} {number}"), kind.to_owned()))
        }));
    StyleChoices {
        chosen: table.and_then(|table| table.style.name.clone()),
        styles: named.map(|(name, label, heading)| {
            let style = TableStyle { name: Some(name.clone()), row_stripes: true, ..Default::default() };
            let dress = TableDress::new(&style, host.styles(), host.theme_colours());
            let shape = TableShape { header: true, data_rows: 4, totals: false, columns: 3 };
            let rows = std::iter::once(TableRow::Header).chain((0..4).map(TableRow::Data));
            let samples = rows.map(|row| dress.as_ref().map_or_else(StyleSample::default, |dress| sample(host, &dress.look(shape, row, 1)))).collect();
            StyleChoice { name, label, heading, samples }
        }).collect(),
    }
}

/// The styles of the Sparkline Style gallery, with the one that the sparkline at `at` has.
pub(crate) fn sparklines(host: &HostState, at: CellKey) -> StyleChoices {
    let group = host.sparklines_in(at.sheet(), &[calc_host::value::GridArea::cell(at)]).into_iter().map(|(group, _)| group).next();
    StyleChoices {
        chosen: group.and_then(calc_host::sparkline_style_of).map(|place| place.to_string()),
        styles: calc_host::sparkline_styles().into_iter().enumerate().map(|(place, style)| StyleChoice {
            name: (place + 1).to_string(),
            label: style.name,
            heading: String::new(),
            samples: style.colors.iter().map(|color| StyleSample {
                ink: host.sparkline_colour(color).and_then(|color| rgb(host, &color)), ..StyleSample::default()
            }).collect(),
        }).collect(),
    }
}

fn sample(host: &HostState, look: &CellLook) -> StyleSample {
    let border = look.border.as_ref();
    StyleSample {
        fill: look.fill.as_ref().and_then(|color| rgb(host, color)),
        ink: look.font_color.as_ref().and_then(|color| rgb(host, color)),
        bold: look.bold == Some(true),
        italic: look.italic == Some(true),
        underline: look.underline.is_some(),
        above: border.and_then(|border| line(host, border.top.as_ref())),
        below: border.and_then(|border| line(host, border.bottom.as_ref())),
        beside: border.and_then(|border| line(host, border.right.as_ref())),
    }
}

/// The workbook's cell styles, with the one of the cell at `at`.
pub(crate) fn cells(host: &HostState, at: CellKey) -> StyleChoices {
    let styles = host.styles();
    let shown = |format: &DifferentialFormat| {
        let look: Appearance = appearance(format, host.theme_colours());
        sample(host, &CellLook {
            fill: look.fill, font_color: look.font_color, bold: look.bold, italic: look.italic,
            underline: look.underline, border: look.border, ..Default::default()
        })
    };
    let held = |id: u32| styles.cell_styles.iter().find(|style| style.builtin_id == Some(id));
    let own = styles.cell_styles.iter().filter(|style| style.builtin_id.is_none() && !style.hidden)
        .map(|style| StyleChoice {
            name: style.name.clone(), label: style.name.clone(), heading: CUSTOM.into(),
            samples: vec![shown(&held_format(styles, style))],
        });
    let built_in = built_in_cell_styles().iter()
        .filter(|style| !style.heading.is_empty() || held(style.builtin_id).is_some())
        .map(|style| {
            let own = held(style.builtin_id);
            StyleChoice {
                name: own.map_or_else(|| style.name.to_owned(), |own| own.name.clone()),
                label: style.name.into(),
                heading: if style.heading.is_empty() { "Data and Model".into() } else { style.heading.into() },
                samples: vec![shown(&own.map_or_else(|| style.format.clone(), |own| held_format(styles, own)))],
            }
        });
    let mut choices: Vec<StyleChoice> = own.collect();
    for choice in built_in {
        // The two hyperlink styles stand at the end of Data and Model once the workbook has them.
        let at = choices.iter().rposition(|other| other.heading == choice.heading).map_or(choices.len(), |at| at + 1);
        choices.insert(at, choice);
    }
    let format = styles.cell_formats.get(host.cell_style(at) as usize).and_then(|format| format.xf_id).unwrap_or(0);
    StyleChoices {
        chosen: styles.cell_styles.iter().find(|style| style.xf_id == format).map(|style| style.name.clone()),
        styles: choices,
    }
}

/// What a style that the workbook holds gives a cell.
fn held_format(styles: &StyleTable, style: &CellStyle) -> DifferentialFormat {
    let Some(format) = styles.cell_style_formats.get(style.xf_id as usize) else { return DifferentialFormat::default() };
    let record = |id: Option<u32>| id.unwrap_or(0) as usize;
    DifferentialFormat {
        font: styles.fonts.get(record(format.font_id)).filter(|_| format.apply_font).cloned(),
        fill: styles.fills.get(record(format.fill_id)).filter(|_| format.apply_fill)
            .filter(|fill| fill.pattern_type.as_deref() == Some("solid"))
            .map(|fill| calc_doc_model::Fill { bg_color: fill.fg_color.clone(), ..fill.clone() }),
        border: styles.borders.get(record(format.border_id)).filter(|_| format.apply_border).cloned().filter(|border| *border != Border::default()),
        ..Default::default()
    }
}
