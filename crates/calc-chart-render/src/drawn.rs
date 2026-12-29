//! A drawing object as the page draws it (dc-zjsg.2): the model's [`calc_host::Shape`] with its colours
//! resolved, its lengths in pixels at 100% and the style's defaults filled in where the file leaves
//! a field to the style.
//!
//! What the style gives is Excel's own for a shape inserted from the ribbon (`lnRef idx=2
//! accent1 shade 15%`, `fillRef idx=1 accent1`, `fontRef lt1`): the fill is accent 1, the outline
//! accent 1 shaded, a point wide, the text white. A text box has no style: no fill, no outline,
//! black text. Scheme colours come from the workbook's theme, or the Office theme's where it gives none.

use calc_host::shape_colour::{self, Resolved, resolve, scheme, style_line_weight};
use calc_host::{LineEnd, ParagraphLook, Shape, ShapeColour, ShapeFill, ShapeKind, TextSpace, ShapeShadow as FileShadow};
use calc_skin::{
    DrawnChild, DrawnEffects, DrawnPicture, DrawnReflection, DrawnShape, ShapeArrow, ShapeGradient, ShapeParagraph, ShapeParagraphRun,
    ShapePattern, ShapeShadow, ShapeStroke, ShapeText, drawn_geometry,
};

const EMU_PER_PIXEL: f64 = 9_525.0;

fn css(colour: &ShapeColour, theme: &[String]) -> Option<String> {
    resolve(colour, theme).map(shape_colour::css)
}

/// A point wide, the weight of a style's `lnRef idx=2`; a connector's `idx=1` is 0.75 pt.
const STYLE_LINE_WEIGHT: i64 = 12_700;
const STYLE_CONNECTOR_WEIGHT: i64 = 9_525;

/// What a ribbon shape's style gives: accent 1 as the fill, accent 1 shaded to 15% as the outline; a
/// connector's outline is accent 1 itself.
fn style_fill(theme: &[String]) -> String {
    shape_colour::css(Resolved { rgb: scheme("accent1", theme).unwrap_or(0x156082), alpha: 1.0 })
}

fn style_line(theme: &[String], connector: bool) -> String {
    if connector {
        return style_fill(theme);
    }
    let modifiers = [("shade".to_owned(), 15_000)];
    shape_colour::css(shape_colour::modify(scheme("accent1", theme).unwrap_or(0x156082), &modifiers))
}

/// A gradient's stops and direction as the page draws them; `None` for one with a colour not resolved.
fn gradient(g: &calc_host::ShapeGradient, theme: &[String]) -> Option<ShapeGradient> {
    let mut stops = g
        .stops
        .iter()
        .map(|(pos, colour)| Some((*pos as f64 / 100_000.0, css(colour, theme)?)))
        .collect::<Option<Vec<_>>>()?;
    // A file may have them in any order.
    stops.sort_by(|one, other| one.0.total_cmp(&other.0));
    // The focus of a path gradient is the middle of its fill-to rectangle.
    let focus = g.focus.map_or([0.5, 0.5], |[l, t, r, b]| {
        [(l + 100_000 - r) as f64 / 200_000.0, (t + 100_000 - b) as f64 / 200_000.0]
    });
    Some(ShapeGradient {
        stops,
        angle: g.angle.unwrap_or(0) as f64 / 60_000.0,
        scaled: g.scaled,
        path: g.path.clone(),
        focus,
    })
}

/// The other effects with their lengths in pixels; `None` for a shape without one.
fn effects(held: &calc_host::ShapeEffects, theme: &[String]) -> Option<DrawnEffects> {
    let pixels = |length: i64| length as f64 / EMU_PER_PIXEL;
    let share = |part: i64| part as f64 / 100_000.0;
    let drawn = DrawnEffects {
        glow: held.glow.as_ref().and_then(|glow| Some((pixels(glow.radius), css(&glow.colour, theme)?))),
        soft_edge: held.soft_edge.map(pixels),
        reflection: held.reflection.map(|mirror| DrawnReflection {
            start: share(mirror.start),
            end: share(mirror.end),
            size: share(mirror.size),
            distance: pixels(mirror.distance),
            blur: pixels(mirror.blur),
        }),
    };
    (drawn != DrawnEffects::default()).then_some(drawn)
}

/// An outer shadow with its lengths in pixels; `None` for a colour not resolved.
fn shadow(s: &FileShadow, theme: &[String]) -> Option<ShapeShadow> {
    let angle = (s.direction as f64 / 60_000.0).to_radians();
    let distance = s.distance as f64 / EMU_PER_PIXEL;
    Some(ShapeShadow {
        dx: distance * angle.cos(),
        dy: distance * angle.sin(),
        blur: s.blur as f64 / EMU_PER_PIXEL,
        scale: [s.scale.0 as f64 / 100_000.0, s.scale.1 as f64 / 100_000.0],
        align: s.align.clone().unwrap_or_else(|| "b".into()),
        rotate: s.rotate_with_shape,
        colour: css(&s.colour, theme)?,
    })
}

fn arrow(end: &Option<LineEnd>) -> Option<ShapeArrow> {
    let end = end.as_ref().filter(|e| e.kind != "none")?;
    Some(ShapeArrow {
        kind: end.kind.clone(),
        width: end.width.clone().unwrap_or_else(|| "med".into()),
        length: end.length.clone().unwrap_or_else(|| "med".into()),
    })
}

/// Give text the typeface that `face` says for its own: none, one of the theme's (`+mj-lt`) or a name.
pub fn name_typeface(shape: &mut DrawnShape, face: &dyn Fn(Option<&str>) -> String) {
    if let Some(text) = &mut shape.text {
        text.face = Some(face(text.face.as_deref()));
        for run in text.paragraphs.iter_mut().flat_map(|paragraph| &mut paragraph.runs) {
            run.face = Some(face(run.face.as_deref()));
        }
    }
    for child in &mut shape.children {
        name_typeface(&mut child.shape, face);
    }
}

/// Hundredths of a point in pixels.
fn pixels_of(hundredths: i64) -> f64 {
    hundredths as f64 / 100.0 * 96.0 / 72.0
}

/// A paragraph as drawn. `size` is that of its letters where `runs` name none.
fn paragraph(text: &str, align: String, runs: Vec<ShapeParagraphRun>, look: Option<&ParagraphLook>, size: f64) -> ShapeParagraph {
    let look = look.cloned().unwrap_or_default();
    let largest = runs.iter().map(|run| run.size).fold(0.0, f64::max);
    let size = if largest > 0.0 { largest } else { size };
    let room = |space: Option<TextSpace>| match space {
        Some(TextSpace::Lines(share)) => share as f64 / 100_000.0 * 1.2 * size,
        Some(TextSpace::Points(points)) => pixels_of(points),
        None => 0.0,
    };
    ShapeParagraph {
        // Capitals are other letters than the text's own.
        text: if runs.is_empty() { text.to_owned() } else { runs.iter().map(|run| run.text.as_str()).collect() },
        align,
        runs,
        indents: [look.left, look.right, look.first].map(|length| length.unwrap_or(0) as f64 / EMU_PER_PIXEL),
        room: [room(look.before), room(look.after)],
        line_share: match look.within {
            Some(TextSpace::Lines(share)) if share != 100_000 => Some(share as f64 / 100_000.0),
            _ => None,
        },
        line_pixels: match look.within {
            Some(TextSpace::Points(points)) => Some(pixels_of(points)),
            _ => None,
        },
    }
}

/// The size of small capitals, as a share of the others'.
const SMALL_CAPITALS: f64 = 0.8;

/// The parts of a run as drawn: small capitals are smaller letters than the capitals beside them.
fn lettered(run: &calc_host::ShapeTextRun, colour: &str) -> Vec<ShapeParagraphRun> {
    let size = pixels_of(run.size);
    let part = |text: String, size: f64| ShapeParagraphRun {
        text, face: run.face.clone(), size, bold: run.bold, italic: run.italic,
        underline: run.underline || run.look.underline.is_some(), colour: colour.to_owned(),
        strike: run.look.strike.as_deref().is_some_and(|strike| strike != "noStrike"),
        raise: run.look.baseline.filter(|share| *share != 0).map(|share| share as f64 / 100_000.0),
        spacing: run.look.spacing.filter(|spacing| *spacing != 0).map(pixels_of),
        math: None,
    };
    match run.look.caps.as_deref() {
        Some("all") => vec![part(run.text.to_uppercase(), size)],
        Some("small") => {
            let mut parts: Vec<(bool, String)> = Vec::new();
            for letter in run.text.chars() {
                let small = letter.is_lowercase();
                if parts.last().is_none_or(|(last, _)| *last != small) {
                    parts.push((small, String::new()));
                }
                parts.last_mut().expect("one was just added").1.extend(letter.to_uppercase());
            }
            parts.into_iter().map(|(small, text)| part(text, if small { size * SMALL_CAPITALS } else { size })).collect()
        }
        _ => vec![part(run.text.clone(), size)],
    }
}

/// If `equation` is all that its paragraph holds.
fn alone(shape: &Shape, equation: &calc_host::ShapeEquation) -> bool {
    shape.equations.iter().filter(|own| own.paragraph == equation.paragraph).count() == 1
        && shape.text.as_ref().and_then(|text| text.get(equation.paragraph)).is_none_or(String::is_empty)
}

/// The runs of the paragraph `index` with its equations between them.
fn with_equations(shape: &Shape, index: usize, runs: Vec<calc_host::ShapeTextRun>, color: &dyn Fn(Option<&calc_host::ShapeColour>) -> String) -> Vec<ShapeParagraphRun> {
    let letters = |run: &calc_host::ShapeTextRun| lettered(run, &color(run.colour.as_ref()));
    let mut out = Vec::new();
    let mut at = 0;
    let mut runs = runs.into_iter();
    let mut open = runs.next();
    for equation in shape.equations.iter().filter(|own| own.paragraph == index) {
        while let Some(run) = open.take() {
            let left = equation.at.saturating_sub(at);
            if left < run.text.len() && run.text.is_char_boundary(left) {
                let (before, after) = run.text.split_at(left);
                if !before.is_empty() {
                    out.extend(letters(&calc_host::ShapeTextRun { text: before.to_owned(), ..run.clone() }));
                }
                at += left;
                open = Some(calc_host::ShapeTextRun { text: after.to_owned(), ..run });
                break;
            }
            at += run.text.len();
            out.extend(letters(&run));
            open = runs.next();
        }
        out.push(ShapeParagraphRun {
            text: equation.linear.clone(),
            face: Some("Cambria Math".into()),
            size: pixels_of(equation.size.or(shape.body.size).unwrap_or(calc_host::DEFAULT_TEXT_SIZE)),
            bold: false,
            italic: false,
            underline: false,
            colour: color(equation.colour.as_ref()),
            strike: false,
            raise: None,
            spacing: None,
            math: crate::omml::convert(&equation.markup, alone(shape, equation)),
        });
    }
    out.extend(open.iter().chain(runs.as_slice()).flat_map(letters));
    out
}

/// The object as drawn, with the workbook theme's colours and line style widths (`lines`, EMU). `None` for one
/// not drawn: a hidden object, or a geometry no definition gives. A group carries its children, each as a box
/// inside the group's.
pub fn drawn(shape: &Shape, theme: &[String], lines: &[i64]) -> Option<DrawnShape> {
    if shape.hidden {
        return None;
    }
    let (kind, default_geometry, styled) = match shape.kind {
        ShapeKind::Shape => ("shape", "rect", true),
        ShapeKind::TextBox => ("textbox", "rect", false),
        ShapeKind::Connector => ("connector", "line", true),
        ShapeKind::Group => ("group", "", false),
        ShapeKind::Picture => ("picture", "rect", false),
        // Its buttons are drawn from what it shows (`DrawingObject::slicer`).
        ShapeKind::Slicer => return None,
    };
    let mut geometry = shape.geometry.as_deref().unwrap_or(default_geometry);
    // A custom geometry, or a preset the model's own paths do not draw, from its ECMA-376 definition (a picture
    // keeps its rectangle).
    let custom_geometry = match shape.custom_geometry.as_ref() {
        Some(g) if shape.geometry.is_none() && kind != "group" => Some(g.clone()),
        _ if kind != "group" && kind != "picture" && !drawn_geometry(geometry) => {
            crate::custom_geometry::preset(geometry, &shape.adjust)
        }
        _ => None,
    };
    if custom_geometry.is_some() {
        geometry = "custom";
    }
    if kind == "picture" && !drawn_geometry(geometry) {
        // A picture cropped to a shape this module does not draw is drawn as a rectangle.
        geometry = "rect";
    }
    if kind != "group" && !drawn_geometry(geometry) {
        return None;
    }
    // A picture's image, or the image a shape is filled with (dc-zjsg.9). A kept
    // object the page cannot show names its kind in the placeholder.
    let picture = shape
        .media
        .as_ref()
        .filter(|_| kind == "picture" || matches!(shape.fill, ShapeFill::Picture(_)))
        .map(|media| DrawnPicture {
            crop: media.crop.map(|v| v as f64 / 100_000.0),
            placeholder: crate::picture::source(media).err().map(|label| match &shape.kept {
                Some(kept) => format!("{kept}: {label}"),
                None => label,
            }),
            description: shape.description.clone(),
        });
    let degrees = shape.rotation as f64 / 60_000.0;
    let (custom, custom_text) = match custom_geometry.as_ref() {
        Some(g) => {
            let (paths, text) = crate::custom_geometry::custom_paths(g, shape.extent.0 as f64, shape.extent.1 as f64);
            (paths, Some(text))
        }
        // A preset the model draws takes its text rectangle from the standard's definition too.
        None if kind == "shape" || kind == "textbox" => (
            Vec::new(),
            crate::custom_geometry::preset(geometry, &shape.adjust)
                .map(|g| crate::custom_geometry::custom_paths(&g, shape.extent.0 as f64, shape.extent.1 as f64).1),
        ),
        None => (Vec::new(), None),
    };
    let mut children = Vec::new();
    if kind == "group" {
        // The children's boxes as fractions of the group's frame, through the group's child space; a group
        // flipped mirrors them and each child's own flip and turn with it.
        let (cx, cy) = (shape.child_offset.0 as f64, shape.child_offset.1 as f64);
        let (cw, ch) = (shape.child_extent.0 as f64, shape.child_extent.1 as f64);
        for child in &shape.children {
            let Some(mut part) = drawn(child, theme, lines) else {
                continue;
            };
            let fraction = |value: f64, origin: f64, whole: f64| if whole > 0.0 { (value - origin) / whole } else { 0.0 };
            let size = |value: f64, whole: f64| if whole > 0.0 { value / whole } else { 1.0 };
            let mut rel = [
                fraction(child.offset.0 as f64, cx, cw),
                fraction(child.offset.1 as f64, cy, ch),
                size(child.extent.0 as f64, cw),
                size(child.extent.1 as f64, ch),
            ];
            if shape.flip_horizontal {
                rel[0] = 1.0 - rel[0] - rel[2];
                part.flip_horizontal = !part.flip_horizontal;
                part.rotation = -part.rotation;
            }
            if shape.flip_vertical {
                rel[1] = 1.0 - rel[1] - rel[3];
                part.flip_vertical = !part.flip_vertical;
                part.rotation = -part.rotation;
            }
            children.push(DrawnChild { rel, shape: part, runs: child.macro_name.is_some().then_some(child.id) });
        }
    }
    let connector = shape.kind == ShapeKind::Connector;
    // The file's `xdr:style` decides what the shape's own properties leave out: a reference of index 0 is
    // none, another takes the reference's colour (the theme's fill styles are drawn as that colour, solid;
    // its line styles give the width). Without one, what Excel's ribbon gives (see the module's head).
    let style = shape.style.as_ref();
    let fill = match &shape.fill {
        ShapeFill::None => None,
        ShapeFill::Solid(colour) => css(colour, theme),
        // A gradient and a pattern are drawn from their own fields; a picture fill is not drawn: a shape
        // with one draws as if it had none.
        ShapeFill::Gradient(_) | ShapeFill::Pattern(_) | ShapeFill::Picture(_) | ShapeFill::Other => None,
        ShapeFill::Style => match style {
            Some(style) if style.fill.index != 0 => style.fill.colour.as_ref().and_then(|c| css(c, theme)),
            Some(_) => None,
            None => styled.then(|| style_fill(theme)).filter(|_| !connector),
        }
        .filter(|_| !connector),
    };
    let line = if shape.line.hidden {
        None
    } else {
        let colour = match (&shape.line.colour, style) {
            (Some(colour), _) => css(colour, theme),
            (None, Some(style)) if style.line.index != 0 => style.line.colour.as_ref().and_then(|c| css(c, theme)),
            (None, Some(_)) => None,
            (None, None) => styled.then(|| style_line(theme, connector)),
        };
        // A shape or a line made here gets the theme's second line, as Excel's own style for it says.
        let index = style.map(|s| s.line.index).or((matches!(shape.kind, calc_host::ShapeKind::Shape | calc_host::ShapeKind::Connector) && (shape.made || !lines.is_empty())).then_some(2));
        let weight = shape.line.weight.or_else(|| index.and_then(|index| style_line_weight(index, lines))).unwrap_or(if connector {
            STYLE_CONNECTOR_WEIGHT
        } else {
            STYLE_LINE_WEIGHT
        });
        // A text box without an outline of its own has none; an `a:ln` with a width and no colour
        // takes the style's, which a text box lacks.
        colour.map(|colour| ShapeStroke {
            width: weight as f64 / EMU_PER_PIXEL,
            colour,
            dash: shape.line.dash.clone().unwrap_or_else(|| "solid".into()),
            head: arrow(&shape.line.head),
            tail: arrow(&shape.line.tail),
        })
    };
    let body = &shape.body;
    // Text whose runs are unfilled is not drawn.
    let text = shape.text.as_ref().filter(|p| !body.text_hidden && (p.iter().any(|t| !t.is_empty()) || !shape.equations.is_empty())).map(|paragraphs| {
        let inset = |value: Option<i64>, default: i64| value.unwrap_or(default) as f64 / EMU_PER_PIXEL;
        let looks = body.rich_runs_for(paragraphs).is_some() || body.look != Default::default() || !shape.equations.is_empty();
        let rich_runs = looks.then(|| body.all_runs(paragraphs));
        let default_colour = || {
            if let Some(colour) = style.and_then(|s| s.font.as_ref()).and_then(|c| css(c, theme)) {
                return colour;
            }
            let name = if styled && style.is_none() { "lt1" } else { "dk1" };
            shape_colour::css(Resolved { rgb: scheme(name, theme).unwrap_or(0), alpha: 1.0 })
        };
        ShapeText {
            face: body.face.clone(),
            paragraphs: paragraphs
                .iter()
                .enumerate()
                .map(|(i, text)| {
                    let runs = rich_runs.as_ref().and_then(|runs| runs.get(i)).map_or_else(Vec::new, |runs| {
                        with_equations(shape, i, runs.clone(), &|colour| colour.and_then(|c| css(c, theme)).unwrap_or_else(default_colour))
                    });
                    // An equation with a line to itself says how it stands in it.
                    let own = shape.equations.iter()
                        .find(|own| own.paragraph == i && (own.markup.local == "oMathPara" && text.is_empty() || alone(shape, own)))
                        .map(|own| crate::omml::alignment(&own.markup));
                    let align = own.map(str::to_owned).or_else(|| body.alignment.get(i).cloned().flatten()).unwrap_or_else(|| "l".into());
                    paragraph(text, align, runs, body.paragraphs.get(i), pixels_of(body.size.unwrap_or(calc_host::DEFAULT_TEXT_SIZE)))
                })
                .collect(),
            inset: [
                inset(body.left_inset, 91_440),
                inset(body.top_inset, 45_720),
                inset(body.right_inset, 91_440),
                inset(body.bottom_inset, 45_720),
            ],
            anchor: body.anchor.clone().unwrap_or_else(|| "t".into()),
            centred: body.anchor_centre,
            wrap: body.wrap.as_deref() != Some("none"),
            clip: body.vertical_overflow.as_deref().is_some_and(|overflow| overflow != "overflow"),
            clip_across: body.horizontal_overflow.as_deref() == Some("clip"),
            // 11 pt, Excel's default, at 96 dots per inch.
            size: body.size.map_or(11.0, |s| s as f64 / 100.0) * 96.0 / 72.0,
            bold: body.bold,
            italic: body.italic,
            underline: body.underline && rich_runs.is_none(),
            colour: body
                .colour
                .as_ref()
                .and_then(|c| css(c, theme))
                .unwrap_or_else(default_colour),
        }
    });
    Some(DrawnShape {
        kind: kind.to_owned(),
        geometry: geometry.to_owned(),
        flip_horizontal: shape.flip_horizontal,
        flip_vertical: shape.flip_vertical,
        fill,
        gradient: match &shape.fill {
            ShapeFill::Gradient(g) => gradient(g, theme),
            _ => None,
        },
        line,
        text,
        rotation: degrees,
        pattern: match &shape.fill {
            ShapeFill::Pattern(p) => Some(ShapePattern {
                preset: p.preset.clone(),
                foreground: p.foreground.as_ref().and_then(|c| css(c, theme)).unwrap_or_else(|| "#000000".into()),
                background: p.background.as_ref().and_then(|c| css(c, theme)).unwrap_or_else(|| "#FFFFFF".into()),
            }),
            _ => None,
        },
        custom,
        custom_text,
        adjust: shape.adjust.clone(),
        children,
        id: shape.id,
        picture,
        shadow: shape.shadow.as_ref().and_then(|s| shadow(s, theme)),
        effects: effects(&shape.effects, theme),
    })
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use calc_host::ShapeLine;

    fn shape(kind: ShapeKind) -> Shape {
        let anchor = calc_doc::ChartAnchor::Absolute { x: 0, y: 0, width: 95_250, height: 95_250 };
        Shape::new(2, "S".into(), kind, anchor)
    }

    /// The pictures of the Shapes menu are the shapes themselves. `DNACALC_WRITE_SHAPES=1` writes them anew.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dc_sei2d__the_shapes_menu_shows_each_shape_as_the_sheet_draws_it() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/dna-kit/data/shapes.tsv");
        let listed = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        let mut heading = "";
        let mut made = String::new();
        for line in listed.lines() {
            let mut fields = line.split('\t');
            let (preset, caption) = (fields.next().unwrap(), fields.next());
            let Some(caption) = caption else {
                heading = line;
                made += &format!("{line}\n");
                continue;
            };
            let flat = ["# Rectangles", "# Flowchart", "# Callouts"].contains(&heading);
            let (width, height) = (13.0, if flat { 9.0 } else { 13.0 });
            let mut s = shape(ShapeKind::Shape);
            s.geometry = Some(preset.into());
            s.extent = ((width * EMU_PER_PIXEL) as i64, (height * EMU_PER_PIXEL) as i64);
            s.fill = ShapeFill::None;
            let drawn = drawn(&s, &[], &[]).unwrap_or_else(|| panic!("{preset} is not drawn"));
            let markup = calc_skin::shape_markup(&drawn, width, height, 1.0, "i", &|_| None).unwrap();
            let paths: Vec<&str> = markup.split(" d=\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
            assert!(!paths.is_empty(), "{preset}: {markup}");
            // One decimal is enough at this size.
            let mut path = String::new();
            let mut number = String::new();
            for part in paths.join(" ").chars().chain([' ']) {
                if part.is_ascii_digit() || part == '.' || part == '-' {
                    number.push(part);
                    continue;
                }
                if !number.is_empty() {
                    path += &format!("{}", (number.parse::<f64>().unwrap() * 10.0).round() / 10.0);
                    number.clear();
                }
                path.push(part);
            }
            made += &format!("{preset}\t{caption}\t{}\t{}\n", if flat { "3.5" } else { "1.5" }, path.trim_end());
        }
        if std::env::var_os("DNACALC_WRITE_SHAPES").is_some() {
            std::fs::write(&file, &made).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n"), made);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__a_stated_fill_outline_dash_and_text_are_drawn() {
        let mut s = shape(ShapeKind::Shape);
        s.geometry = Some("roundRect".into());
        s.fill = ShapeFill::Solid(ShapeColour::Rgb(0xFF8000));
        s.line = ShapeLine {
            weight: Some(19_050),
            hidden: false,
            colour: Some(ShapeColour::Scheme("accent2".into())),
            dash: Some("dash".into()),
            ..Default::default()
        };
        s.text = Some(vec!["Hello shape".into(), String::new()]);
        s.body.anchor = Some("ctr".into());
        s.body.alignment = vec![Some("ctr".into()), None];
        s.body.size = Some(1100);
        s.body.face = Some("Arial".into());
        s.body.bold = true;
        s.body.underline = true;
        let d = drawn(&s, &[], &[]).unwrap();
        assert_eq!(d.fill.as_deref(), Some("#FF8000"));
        let line = d.line.unwrap();
        assert_eq!((line.width, line.colour.as_str(), line.dash.as_str()), (2.0, "#E97132", "dash"));
        let text = d.text.unwrap();
        assert_eq!(text.inset, [9.6, 4.8, 9.6, 4.8]);
        assert_eq!(text.anchor, "ctr");
        assert_eq!(text.paragraphs[0].align, "ctr");
        assert_eq!(text.paragraphs[1].align, "l");
        assert!((text.size - 11.0 * 96.0 / 72.0).abs() < 1e-9);
        assert!(text.bold && text.wrap);
        assert_eq!(text.face.as_deref(), Some("Arial"));
        assert!(text.underline);
        // A ribbon shape's text is white.
        assert_eq!(text.colour, "#FFFFFF");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn explicit_rich_runs_reach_the_shape_renderer() {
        use calc_host::ShapeTextRun;
        let mut s = shape(ShapeKind::TextBox);
        s.text = Some(vec!["AB".into()]); s.body.size = Some(1200); s.body.bold = true;
        s.body.colour = Some(ShapeColour::Rgb(0xff0000));
        s.body.underline = true;
        s.body.runs = vec![vec![
            ShapeTextRun { text: "A".into(), face: None, size: 1200, bold: true, italic: false, underline: true, colour: Some(ShapeColour::Rgb(0xff0000)), look: Default::default() },
            ShapeTextRun { text: "B".into(), face: Some("Courier".into()), size: 900, bold: false, italic: true, underline: false, colour: None, look: Default::default() },
        ]];
        let d = drawn(&s, &[], &[]).unwrap();
        let text = d.text.as_ref().unwrap();
        assert_eq!(text.paragraphs[0].runs.len(), 2);
        assert_eq!(text.paragraphs[0].runs[0].colour, "#FF0000");
        assert_eq!(text.paragraphs[0].runs[1].colour, "#000000");
        assert_eq!(text.paragraphs[0].runs[1].face.as_deref(), Some("Courier"));
        assert!(!text.underline && text.paragraphs[0].runs[0].underline && !text.paragraphs[0].runs[1].underline);
        let markup = calc_skin::shape_markup(&d, 100.0, 60.0, 1.0, "s", &|_| None).unwrap();
        assert!(markup.contains("font-weight:bold;font-style:normal;color:#FF0000;text-decoration:underline\">A</span>"), "{markup}");
        assert!(markup.contains("font-weight:normal;font-style:italic;color:#000000;font-family:'\\43 \\6f \\75 \\72 \\69 \\65 \\72 ',Calibri,Carlito,'Segoe UI',sans-serif\">B</span>"), "{markup}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__what_the_file_leaves_to_the_style_takes_the_ribbon_shapes_style() {
        let d = drawn(&shape(ShapeKind::Shape), &[], &[]).unwrap();
        assert_eq!(d.fill.as_deref(), Some("#156082"));
        let line = d.line.unwrap();
        assert_eq!((line.colour.as_str(), line.width), ("#042433", 12_700.0 / 9_525.0));
        // A text box has no style: nothing is drawn but its text, in black.
        let mut b = shape(ShapeKind::TextBox);
        b.text = Some(vec!["a".into()]);
        let d = drawn(&b, &[], &[]).unwrap();
        assert_eq!((d.fill, d.line), (None, None));
        assert_eq!(d.text.unwrap().colour, "#000000");
        // A connector has no fill.
        let c = drawn(&shape(ShapeKind::Connector), &[], &[]).unwrap();
        assert_eq!(c.fill, None);
        assert_eq!(c.line.map(|line| (line.colour, line.width)), Some(("#156082".into(), 1.0)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__hidden_objects_and_other_geometries_are_not_drawn() {
        let mut hidden = shape(ShapeKind::Shape);
        hidden.hidden = true;
        assert!(drawn(&hidden, &[], &[]).is_none());
        // A preset the model's paths lack is drawn from its ECMA-376 definition; a name no standard defines is not.
        let mut star = shape(ShapeKind::Shape);
        star.geometry = Some("star5".into());
        star.extent = (100, 100);
        let d = drawn(&star, &[], &[]).unwrap();
        assert_eq!((d.geometry.as_str(), d.custom.len()), ("custom", 1));
        star.geometry = Some("noSuchShape".into());
        assert!(drawn(&star, &[], &[]).is_none());
        // A pattern or picture fill is not drawn, and the outline still is.
        let mut pattern = shape(ShapeKind::Shape);
        pattern.fill = ShapeFill::Other;
        let d = drawn(&pattern, &[], &[]).unwrap();
        assert_eq!((d.fill, d.gradient), (None, None));
    }

    fn theme() -> Vec<String> {
        // A workbook theme that is not Office's: dk1 000000, lt1 FFFFFF, dk2 112233, lt2 EEEEEE, accents 1 to 6, links.
        ["000000", "FFFFFF", "112233", "EEEEEE", "C00000", "00B050", "0070C0", "7030A0", "0F9ED5", "92D050", "467886", "96607D"]
            .iter()
            .map(|c| (*c).to_owned())
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__the_workbooks_theme_colours_replace_the_fixed_office_ones() {
        let mut s = shape(ShapeKind::Shape);
        s.fill = ShapeFill::Solid(ShapeColour::Scheme("accent2".into()));
        // Without a theme part the Office accent 2; with the workbook's theme its own.
        assert_eq!(drawn(&s, &[], &[]).unwrap().fill.as_deref(), Some("#E97132"));
        assert_eq!(drawn(&s, &theme(), &[]).unwrap().fill.as_deref(), Some("#00B050"));
        // tx1 and bg1 are the theme's dk1 and lt1; the shape's style takes accent 1 (red here) and its shade for the outline.
        let styled = drawn(&shape(ShapeKind::Shape), &theme(), &[]).unwrap();
        assert_eq!(styled.fill.as_deref(), Some("#C00000"));
        assert_ne!(styled.line.as_ref().unwrap().colour, "#042433");
        assert_eq!(styled.text, None);
        // A theme part short of a colour falls back to Office's for that one.
        let short: Vec<String> = vec![String::new(); 12];
        assert_eq!(drawn(&s, &short, &[]).unwrap().fill.as_deref(), Some("#E97132"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_2__modified_colours_and_shadows_resolve() {
        let mut s = shape(ShapeKind::Shape);
        let lighter = ShapeColour::Modified(
            Box::new(ShapeColour::Scheme("accent1".into())),
            vec![("lumMod".into(), 60_000), ("lumOff".into(), 40_000)],
        );
        s.fill = ShapeFill::Solid(lighter.clone());
        s.line = ShapeLine {
            weight: Some(9_525),
            colour: Some(ShapeColour::Modified(Box::new(ShapeColour::Rgb(0xFF0000)), vec![("alpha".into(), 50_000)])),
            ..Default::default()
        };
        s.shadow = Some(FileShadow {
            blur: 50_800,
            distance: 76_200,
            direction: 5_400_000,
            scale: (90_000, 100_000),
            align: None,
            rotate_with_shape: false,
            colour: ShapeColour::Modified(Box::new(ShapeColour::Rgb(0)), vec![("alpha".into(), 40_000)]),
        });
        // Excel's "Accent 1, Lighter 40%" of the 2013 theme.
        let theme = ["000000", "FFFFFF", "44546A", "E7E6E6", "4472C4"].map(str::to_owned);
        let d = drawn(&s, &theme, &[]).unwrap();
        assert_eq!(d.fill.as_deref(), Some("#8FAADC"));
        assert_eq!(d.line.unwrap().colour, "rgba(255,0,0,0.5)");
        let shadow = d.shadow.unwrap();
        assert!(shadow.dx.abs() < 1e-9 && (shadow.dy - 8.0).abs() < 1e-9 && (shadow.blur - 5.333_333).abs() < 1e-5);
        assert_eq!((shadow.scale, shadow.align.as_str(), shadow.rotate, shadow.colour.as_str()), ([0.9, 1.0], "b", false, "rgba(0,0,0,0.4)"));
        // A modified colour in a gradient stop and in text resolves too.
        let mut g = shape(ShapeKind::Shape);
        g.fill = ShapeFill::Gradient(calc_host::ShapeGradient { stops: vec![(0, lighter.clone()), (100_000, ShapeColour::Rgb(0))], angle: Some(0), ..Default::default() });
        g.body.colour = Some(lighter);
        g.text = Some(vec!["t".into()]);
        let d = drawn(&g, &theme, &[]).unwrap();
        assert_eq!(d.gradient.unwrap().stops[0].1, "#8FAADC");
        assert_eq!(d.text.unwrap().colour, "#8FAADC");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_3__a_picture_in_a_group_keeps_its_image_and_its_flips() {
        let mut group = shape(ShapeKind::Group);
        group.child_extent = (100, 100);
        let mut picture = shape(ShapeKind::Picture);
        picture.id = 5;
        picture.extent = (50, 50);
        picture.flip_vertical = true;
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
        picture.media = Some(calc_host::ShapePicture {
            image: Some(calc_host::PictureMedia {
                part: String::new(),
                content_type: "image/png".into(),
                size: png.len() as u64,
                bytes: png.to_vec().into(),
            }),
            ..Default::default()
        });
        group.children = vec![picture];
        let d = drawn(&group, &[], &[]).unwrap();
        let child = &d.children[0].shape;
        // No typed placeholder: the page draws the image, flipped.
        assert_eq!(child.picture.as_ref().unwrap().placeholder, None);
        assert!(child.flip_vertical && !child.flip_horizontal);
        // A group flipped horizontally mirrors the picture inside it.
        group.flip_horizontal = true;
        let d = drawn(&group, &[], &[]).unwrap();
        assert!(d.children[0].shape.flip_horizontal);
    }
}
