//! The galleries of a ribbon whose entries the workbook gives: Format as Table, PivotTable Styles, Cell Styles, Sparkline Style, Quick Layout, Chart Styles, Change Colors, Use in Formula,
//! Circular References and Switch Windows. A gallery is a menu with an entry of the gallery's command; while it is open, the workbook's styles or names stand in that entry's place.

use calc_skin::{StyleChoices, StyleSample};
use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gallery {
    Tables,
    Pivots,
    Cells,
    Sparklines,
    ChartLayouts,
    ChartStyles,
    ChartColors,
    Names,
    Circular,
    Windows,
}

/// Before the picture of a style in a node's icon, which is its samples.
const SAMPLES: &str = "styles:";
/// The same for the style that is there now.
const CHOSEN: &str = "chosen-styles:";

impl Gallery {
    /// The gallery that a menu is.
    pub fn of(node: &CommandNode) -> Option<Self> {
        node.children.iter().find_map(Self::entry)
    }

    fn entry(node: &CommandNode) -> Option<Self> {
        match node.command.as_deref()? {
            "grid.table-style" => Some(Self::Tables),
            "grid.pivot-style" => Some(Self::Pivots),
            "grid.cell-style" => Some(Self::Cells),
            "grid.sparkline-style" => Some(Self::Sparklines),
            "grid.chart-layout" => Some(Self::ChartLayouts),
            "grid.chart-style" => Some(Self::ChartStyles),
            "grid.chart-colors" => Some(Self::ChartColors),
            crate::dialogs::paste_name::USE => Some(Self::Names),
            crate::circular::GO => Some(Self::Circular),
            crate::windows::SWITCH => Some(Self::Windows),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Tables => "tables",
            Self::Pivots => "pivots",
            Self::Cells => "cells",
            Self::Sparklines => "sparklines",
            Self::ChartLayouts => "chart-layouts",
            Self::ChartStyles => "chart-styles",
            Self::ChartColors => "chart-colors",
            Self::Names => "names",
            Self::Circular => "circular-references",
            Self::Windows => "windows",
        }
    }
}

pub(crate) fn holds(tree: &[CommandNode]) -> bool {
    tree.iter().any(|node| Gallery::of(node).is_some() || holds(&node.children))
}

/// The tree with `styles` in the menus that are `gallery`, each under its heading.
pub(crate) fn with_styles(tree: &[CommandNode], gallery: Gallery, styles: &StyleChoices) -> Vec<CommandNode> {
    tree.iter().map(|node| {
        let mut node = node.clone();
        node.children = with_styles(&node.children, gallery, styles);
        let place = node.children.iter().position(|child| Gallery::entry(child) == Some(gallery));
        if let Some(place) = place.filter(|_| !styles.styles.is_empty()) {
            let command = node.children[place].command.clone();
            let mut heading = None;
            let mut entries = Vec::new();
            for style in &styles.styles {
                if heading != Some(&style.heading) && !style.heading.is_empty() {
                    entries.push(CommandNode::of(&format!("{}.heading.{}", node.id, style.heading), NodeKind::Separator, &style.heading));
                    heading = Some(&style.heading);
                }
                let mark = if styles.chosen.as_ref() == Some(&style.name) { CHOSEN } else { SAMPLES };
                entries.push(CommandNode {
                    icon: match (&style.picture, style.samples.is_empty()) {
                        (Some(picture), _) => Some(format!("{mark}{picture}")),
                        (None, true) => (mark == CHOSEN).then(|| CHOSEN.to_owned()),
                        (None, false) => serde_json::to_string(&style.samples).ok().map(|samples| format!("{mark}{samples}")),
                    },
                    command: command.clone(),
                    args: Value::String(style.name.clone()),
                    ..CommandNode::of(&format!("{}.style.{}", node.id, style.name), NodeKind::Button, &style.label)
                });
            }
            node.children.splice(place..=place, entries);
        }
        node
    }).collect()
}

fn rgb([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Whether an icon is the style that is there now.
pub(crate) fn is_chosen(icon: &str) -> bool {
    icon.starts_with(CHOSEN)
}

/// The sizes of the pictures of a cell style, of a table style or sparkline style, of a chart and of a palette, in points.
pub(crate) const CELL: (f64, f64) = (88.0, 15.0);
pub(crate) const TABLE: (f64, f64) = (43.0, 30.0);
pub(crate) const CHART: (f64, f64) = (90.0, 54.0);
pub(crate) const COLORS: (f64, f64) = (96.0, 16.0);

/// The size of a style's picture by its word.
pub(crate) fn size(word: &str) -> (f64, f64) {
    match word {
        "cell-style" => CELL,
        "chart-style" => CHART,
        "chart-colors" => COLORS,
        _ => TABLE,
    }
}

/// A style's picture as an SVG file: a small table, a line with its points, or the name of a cell style in its own look.
pub(crate) fn picture(node: &CommandNode) -> Option<(&'static str, String)> {
    let icon = node.icon.as_deref()?;
    let drawn = icon.strip_prefix(CHOSEN).or_else(|| icon.strip_prefix(SAMPLES))?;
    if drawn.starts_with('<') {
        return Some(("chart-style", drawn.to_owned()));
    }
    // An entry without samples is only marked as the one that is there now.
    let samples: Vec<StyleSample> = serde_json::from_str(drawn).ok()?;
    let file = |inside: String| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="70" viewBox="0 0 50 35" shape-rendering="crispEdges">{inside}</svg>"#);
    let paper = r##"<rect width="50" height="35" fill="#ffffff"/>"##;
    Some(match samples[..] {
        [cell] => ("cell-style", cell_look(&node.label, cell)),
        _ if samples.len() == 6 => ("chart-colors", palette(&samples)),
        _ if samples.len() == 8 => ("sparkline-style", file(paper.to_owned() + &sparkline(&samples)).replace("crispEdges", "auto")),
        _ => ("table-style", file(paper.to_owned() + &table(&samples))),
    })
}

/// The name of a cell style as a cell with it looks.
fn cell_look(name: &str, cell: StyleSample) -> String {
    let (width, height) = CELL;
    let mut drawn = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {width} {height}">"#, width * 2., height * 2.);
    drawn.push_str(&format!(r#"<rect width="{width}" height="{height}" fill="{}"/>"#, rgb(cell.fill.unwrap_or([255; 3]))));
    let mut line = |x: f64, y: f64, width: f64, height: f64, color: Option<[u8; 3]>| {
        if let Some(color) = color {
            drawn.push_str(&format!(r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="{}"/>"#, rgb(color)));
        }
    };
    line(0.0, 0.0, width, 0.75, cell.above);
    line(0.0, height - 0.75, width, 0.75, cell.below);
    line(width - 0.75, 0.0, 0.75, height, cell.beside);
    let looks = [(cell.bold, r#" font-weight="bold""#), (cell.italic, r#" font-style="italic""#), (cell.underline, r#" text-decoration="underline""#)];
    let looks: String = looks.iter().filter(|look| look.0).map(|look| look.1).collect();
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    drawn.push_str(&format!(
        r#"<text x="3" y="10.5" font-family="Segoe UI, Carlito, Arial, sans-serif" font-size="8.5" fill="{}"{looks}>{name}</text></svg>"#,
        rgb(cell.ink.unwrap_or_default())
    ));
    drawn
}

/// The six colors of a palette side by side.
fn palette(inks: &[StyleSample]) -> String {
    let (width, height) = COLORS;
    let boxes: String = inks.iter().enumerate().map(|(at, ink)| {
        format!(r#"<rect x="{}" y="1" width="14" height="{}" fill="{}"/>"#, at * 16 + 1, height - 2., rgb(ink.ink.unwrap_or_default()))
    }).collect();
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {width} {height}">{boxes}</svg>"#, width * 2., height * 2.)
}

/// A line with every kind of point that a sparkline can show apart, each in the style's color.
fn sparkline(inks: &[StyleSample]) -> String {
    let ink = |place: usize| rgb(inks[place].ink.unwrap_or_default());
    let (series, negative, markers, first, last, high, low) = (ink(0), ink(1), ink(3), ink(4), ink(5), ink(6), ink(7));
    let points = [(5, 20, first), (13, 12, markers.clone()), (21, 5, high), (29, 18, markers), (37, 30, low), (41, 24, negative), (46, 13, last)];
    let line: Vec<_> = points.iter().map(|(x, y, _)| format!("{x},{y}")).collect();
    let mut drawn = format!(r#"<polyline points="{}" fill="none" stroke="{series}" stroke-width="1.5"/>"#, line.join(" "));
    for (x, y, color) in points {
        drawn.push_str(&format!(r#"<circle cx="{x}" cy="{y}" r="2.2" fill="{color}"/>"#));
    }
    drawn
}

/// Five columns of each row, with a dash for what stands in a cell.
fn table(samples: &[StyleSample]) -> String {
    let mut fills = String::new();
    let mut lines = String::new();
    let mut line = |x: f64, y: f64, width: f64, height: f64, color| {
        lines.push_str(&format!(r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="{}"/>"#, rgb(color)));
    };
    for (row, sample) in samples.iter().enumerate() {
        let top = row as f64 * 7.0;
        if let Some(fill) = sample.fill {
            fills.push_str(&format!(r#"<rect x="0" y="{top}" width="50" height="7" fill="{}"/>"#, rgb(fill)));
        }
        for column in 0..5 {
            let left = f64::from(column) * 10.0;
            line(left + 2.5, top + 3.0, 5.0, 1.0, sample.ink.unwrap_or_default());
            if let Some(color) = sample.beside.filter(|_| column < 4) {
                line(left + 9.5, top, 1.0, 7.0, color);
            }
        }
        if let Some(color) = sample.above {
            line(0.0, if row == 0 { 0.0 } else { top - 0.5 }, 50.0, 1.0, color);
        }
        if let Some(color) = sample.below {
            line(0.0, if row + 1 == samples.len() { top + 6.0 } else { top + 6.5 }, 50.0, 1.0, color);
        }
    }
    fills + &lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::StyleChoice;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_s9mzo__the_workbooks_styles_stand_under_their_headings_before_the_other_entries() {
        let entry = |id: &str, command: &str| CommandNode {
            command: Some(command.to_owned()), ..CommandNode::of(id, NodeKind::Button, id)
        };
        let menu = CommandNode {
            children: vec![entry("first", "grid.table-style"), CommandNode::of("new", NodeKind::Button, "New Table Style...")],
            ..CommandNode::of("tables", NodeKind::Menu, "Format as Table")
        };
        let tree = vec![menu];
        assert!(holds(&tree));
        let style = |name: &str, heading: &str| StyleChoice {
            name: name.into(), label: name.into(), heading: heading.into(), samples: vec![StyleSample::default(); 5], picture: None,
        };
        let styles = StyleChoices { chosen: Some("B".into()), styles: vec![style("A", "Light"), style("B", "Light"), style("C", "Dark")] };
        let shown = with_styles(&tree, Gallery::Tables, &styles);
        let labels: Vec<_> = shown[0].children.iter().map(|node| node.label.as_str()).collect();
        assert_eq!(labels, ["Light", "A", "B", "Dark", "C", "New Table Style..."]);
        assert_eq!(shown[0].children[2].args, Value::String("B".into()));
        assert!(shown[0].children[2].icon.as_deref().is_some_and(|icon| icon.starts_with(CHOSEN)));
        let names = StyleChoices { chosen: None, styles: vec![StyleChoice { samples: Vec::new(), ..style("Rate", "") }] };
        let shown = with_styles(&tree, Gallery::Tables, &names);
        assert_eq!((shown[0].children[0].label.as_str(), shown[0].children[0].icon.as_ref()), ("Rate", None), "a name has no heading or picture");
        // Another gallery's answer, and none yet, change nothing.
        assert_eq!(with_styles(&tree, Gallery::Cells, &styles), tree);
        assert_eq!(with_styles(&tree, Gallery::Tables, &StyleChoices::default()), tree);
    }
}
