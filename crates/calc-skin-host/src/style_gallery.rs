//! What Format as Table and Cell Styles offer: the workbook's own styles, then the built-in ones, each with a
//! sample in the workbook's colours (dc-s9mzo).
use calc_doc::cell_styles::built_in_cell_styles;
use calc_doc::look::{Appearance, CellLook, LookColor, appearance};
use calc_doc::pivot_style::{built_in_pivot_styles, style_sample};
use calc_doc::table_style::{TableDress, TableRow, TableShape, built_in_table_styles};
use calc_doc_model::{Border, BorderEdge, CellStyle, DifferentialFormat, StyleColor, StyleTable, TableStyle};
use calc_host::value::{CellKey, SheetId};
use calc_host::{HostState, chart_laid_out, chart_layouts_of, chart_style_of, chart_styles_of, restyle_chart, shown_chart_colors};
use calc_skin::{Refusal, StyleChoice, StyleChoices, StyleSample};

use crate::query::QueryWork;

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
            let (kind, number) = kind_and_number(name.strip_prefix("TableStyle")?)?;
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
            StyleChoice { name, label, heading, samples, picture: None }
        }).collect(),
    }
}

/// `Medium2` is style 2 under Medium.
fn kind_and_number(place: &str) -> Option<(&str, &str)> {
    Some(place.split_at(place.find(|letter: char| letter.is_ascii_digit())?))
}

/// The workbook's PivotTable styles, with the one that the PivotTable at `at` has.
pub(crate) fn pivots(host: &HostState, at: CellKey) -> StyleChoices {
    let table = crate::pivot_facts::table_at(host, at);
    let own = host.styles().table_styles.iter().flat_map(|styles| &styles.custom).filter(|style| style.pivot);
    let named = own.map(|style| (style.name.clone(), style.name.clone(), CUSTOM.to_owned()))
        .chain(built_in_pivot_styles().filter_map(|name| {
            let (kind, number) = kind_and_number(name.strip_prefix("PivotStyle")?)?;
            Some((name.to_owned(), format!("Pivot Style {kind} {number}"), kind.to_owned()))
        }));
    StyleChoices {
        chosen: table.and_then(|table| table.style.as_ref()?.attributes.get("name").cloned()),
        styles: named.map(|(name, label, heading)| {
            let looks = style_sample(&name, host.styles(), host.theme_colours()).unwrap_or_default();
            let samples = looks.iter().map(|look| {
                let shown = |color: &StyleColor| host.resolved_style_color(color).as_deref().and_then(crate::query::rgb_channels);
                let [_, above, below, beside] = &look.borders;
                StyleSample {
                    fill: look.fill.as_ref().and_then(shown),
                    ink: look.font_color.as_ref().and_then(shown),
                    bold: look.bold == Some(true),
                    italic: look.italic == Some(true),
                    underline: false,
                    above: line(host, above.as_ref()),
                    below: line(host, below.as_ref()),
                    beside: line(host, beside.as_ref()),
                }
            }).collect();
            StyleChoice { name, label, heading, samples, picture: None }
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
            picture: None,
        }).collect(),
    }
}

fn chart<'a>(host: &'a HostState, sheet: SheetId, name: &str) -> Option<&'a calc_doc_model::Chart> {
    host.model().definitions().charts(sheet).iter().find(|chart| chart.name == name)
}

/// How many points of a series a style's picture shows.
const SHOWN_POINTS: usize = 100;

/// The chart as a small picture shows it.
fn drawn(host: &HostState, sheet: SheetId, chart: &calc_doc_model::Chart, meter: &mut QueryWork) -> Result<Option<String>, Refusal> {
    let Some(mut view) = host.chart_drawn_as(sheet, chart) else { return Ok(None) };
    for series in view.plots.iter_mut().flat_map(|plot| &mut plot.series) {
        meter.work(series.values.len() as u64, 1, 0)?;
        series.values.truncate(SHOWN_POINTS);
        series.categories.truncate(SHOWN_POINTS);
        series.sizes.truncate(SHOWN_POINTS);
    }
    let (width, height) = view.size.map_or((480., 288.), |(width, height)| (width * 96. / 72., height * 96. / 72.));
    let picture = calc_chart_render::chart_svg(&view, width, height);
    meter.charge_payload(picture.len() as u64)?;
    Ok(Some(picture))
}

/// What Quick Layout offers: the chart itself in each layout of its kind.
pub(crate) fn chart_layouts(host: &HostState, sheet: SheetId, name: &str, meter: &mut QueryWork) -> Result<StyleChoices, Refusal> {
    let Some(held) = chart(host, sheet, name) else { return Ok(StyleChoices::default()) };
    let titled = host.shown_chart_title(sheet, held).is_some();
    let mut styles = Vec::new();
    for number in chart_layouts_of(held) {
        let Ok(laid) = chart_laid_out(held, titled, number) else { continue };
        let Some(picture) = drawn(host, sheet, &laid, meter)? else { continue };
        styles.push(StyleChoice { name: number.to_string(), label: format!("Layout {number}"), picture: Some(picture), ..Default::default() });
    }
    Ok(StyleChoices { chosen: None, styles })
}

/// The styles that a chart can have, each as the chart looks in it.
pub(crate) fn chart_styles(host: &HostState, sheet: SheetId, name: &str, meter: &mut QueryWork) -> Result<StyleChoices, Refusal> {
    let Some(held) = chart(host, sheet, name) else { return Ok(StyleChoices::default()) };
    let mut styles = Vec::new();
    for (at, style) in chart_styles_of(held).into_iter().enumerate() {
        let mut dressed = held.clone();
        restyle_chart(&mut dressed, Some(style), None);
        let Some(picture) = drawn(host, sheet, &dressed, meter)? else { continue };
        styles.push(StyleChoice { name: style.to_string(), label: format!("Style {}", at + 1), picture: Some(picture), ..Default::default() });
    }
    Ok(StyleChoices { chosen: Some(chart_style_of(held).0.to_string()), styles })
}

/// The palettes of Change Colors, by the names Excel gives them.
pub(crate) fn chart_colors(host: &HostState, sheet: SheetId, name: &str) -> StyleChoices {
    let palettes = (10..=13_u8).map(|colors| (colors, "Colorful", colors - 9)).chain((14..=26).map(|colors| (colors, "Monochromatic", colors - 13)));
    StyleChoices {
        chosen: chart(host, sheet, name).map(|held| chart_style_of(held).1.to_string()),
        styles: palettes.map(|(colors, heading, number)| StyleChoice {
            name: colors.to_string(),
            label: format!("{heading} Palette {number}"),
            heading: heading.into(),
            samples: shown_chart_colors(host, colors).into_iter().map(|ink| StyleSample { ink, ..Default::default() }).collect(),
            ..Default::default()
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
            picture: None,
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
                picture: None,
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
