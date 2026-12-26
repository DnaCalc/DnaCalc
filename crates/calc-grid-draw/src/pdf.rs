//! Writes drawing lists as a PDF: text as text, lines and drawings as lines.

use crate::list::{Color, DrawingList, Face, Item, Matrix, Rect, Text, blend_ellipse, blend_line, reach};
use crate::marks::GradientShape;
use crate::picture;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, Pattern, RadialGradient, SpreadMethod, Stop, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::Document;
use resvg::usvg::{self, tiny_skia_path::PathSegment};
use skrifa::MetadataProvider;
use std::collections::HashMap;
use std::sync::Arc;

/// The resolution of a drawing that PDF has no lines for, such as one with a shadow.
const PICTURE_DPI: f32 = 200.;

/// The pages in their order, each asked for when the one before it is written.
pub fn write(title: &str, pages: impl IntoIterator<Item = Result<DrawingList, String>>) -> Result<Vec<u8>, String> {
    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(title.to_owned()).creator("DNA Calc".to_owned()));
    let mut fonts = Fonts::default();
    for list in pages {
        let list = list?;
        let point = 72. / list.dpi;
        let settings = PageSettings::from_wh(list.width * point, list.height * point)
            .ok_or_else(|| format!("A page of {} by {} pixels cannot be printed.", list.width, list.height))?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        surface.push_transform(&Transform::from_scale(point, point));
        draw(&list, &mut surface, &mut fonts)?;
        surface.pop();
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|error| error.to_string())
}

/// The fonts in the document. A face's data stays where it is as long as the entry holds it.
#[derive(Default)]
struct Fonts {
    own: HashMap<(usize, u32), (Arc<Vec<u8>>, Font)>,
    drawn: HashMap<usvg::fontdb::ID, Option<(Font, f32)>>,
}

impl Fonts {
    fn face(&mut self, face: &Face) -> Result<Font, String> {
        let key = (Arc::as_ptr(&face.data) as usize, face.index);
        if let Some((_, font)) = self.own.get(&key) {
            return Ok(font.clone());
        }
        let font = Font::new(face.data.clone().into(), face.index).ok_or("A font of the page cannot be put into a PDF.")?;
        self.own.insert(key, (face.data.clone(), font.clone()));
        Ok(font)
    }

    /// The font of a drawing's text and its units in an em.
    fn drawn(&mut self, tree: &usvg::Tree, id: usvg::fontdb::ID) -> Option<(Font, f32)> {
        self.drawn.entry(id).or_insert_with(|| {
            let (data, index) = tree.fontdb().with_face_data(id, |data, index| (data.to_vec(), index))?;
            // A variable font is drawn at the weight the text asks for, which only its outlines have here.
            if !skrifa::FontRef::from_index(&data, index).ok()?.axes().is_empty() {
                return None;
            }
            let font = Font::new(data.into(), index)?;
            let units = font.units_per_em();
            Some((font, units))
        }).clone()
    }
}

fn paint([red, green, blue]: Color) -> Paint {
    rgb::Color::new(red, green, blue).into()
}

fn solid(color: Color) -> Option<Fill> {
    Some(Fill { paint: paint(color), ..Fill::default() })
}

fn matrix([a, b, c, d, e, f]: Matrix) -> Transform {
    Transform::from_row(a, b, c, d, e, f)
}

fn part(value: f32) -> NormalizedF32 {
    NormalizedF32::new(value.clamp(0., 1.)).unwrap_or(NormalizedF32::ONE)
}

fn boxes(rects: &[Rect]) -> Option<Path> {
    let mut path = PathBuilder::new();
    for rect in rects.iter().filter(|rect| !rect.is_empty()) {
        path.push_rect(krilla::geom::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h)?);
    }
    path.finish()
}

fn fill(surface: &mut Surface<'_>, rects: &[Rect], with: Option<Fill>) {
    if let Some(path) = boxes(rects) {
        surface.set_stroke(None);
        surface.set_fill(with);
        surface.draw_path(&path);
    }
}

fn draw(list: &DrawingList, surface: &mut Surface<'_>, fonts: &mut Fonts) -> Result<(), String> {
    let mut items = list.items.iter().peekable();
    while let Some(item) = items.next() {
        match item {
            Item::Fill { rect, color } => {
                // Neighbours of one colour are one path: a grid is hundreds of lines.
                let mut rects = vec![*rect];
                while let Some(Item::Fill { rect, .. }) = items.next_if(|next| matches!(next, Item::Fill { color: other, .. } if other == color)) {
                    rects.push(*rect);
                }
                fill(surface, &rects, solid(*color));
            }
            Item::Dashes { rect, down, dashes, phase, color } => {
                let mut path = PathBuilder::new();
                let (x, y) = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
                let (from, to) = if *down { ((x, rect.y), (x, rect.bottom())) } else { ((rect.x, y), (rect.right(), y)) };
                path.move_to(from.0, from.1);
                path.line_to(to.0, to.1);
                surface.set_fill(None);
                surface.set_stroke(Some(Stroke {
                    paint: paint(*color), width: if *down { rect.w } else { rect.h },
                    dash: Some(StrokeDash { array: dashes.clone(), offset: *phase }), ..Stroke::default()
                }));
                if let Some(path) = path.finish() {
                    surface.draw_path(&path);
                }
            }
            Item::Dots { rect, tile, dot, origin, ink, paper } => {
                if let Some(paper) = paper {
                    fill(surface, &[*rect], solid(*paper));
                }
                dots(surface, *rect, tile, *dot, *origin, *ink);
            }
            Item::Blend { rect, shape, stops } => {
                let stops = stops.iter().map(|&(at, [red, green, blue])| Stop {
                    offset: part(at), color: rgb::Color::new(red, green, blue).into(), opacity: NormalizedF32::ONE,
                }).collect();
                let paint: Paint = match *shape {
                    GradientShape::Linear { degrees } => {
                        let [x1, y1, x2, y2] = blend_line(*rect, degrees);
                        LinearGradient { x1, y1, x2, y2, transform: Transform::identity(), spread_method: SpreadMethod::Pad, stops, anti_alias: false }.into()
                    }
                    GradientShape::Path { left, top } => {
                        let [x, y, across, down] = blend_ellipse(*rect, left, top);
                        if !(across > 0. && down > 0.) {
                            continue;
                        }
                        // A circle as wide as the ellipse, pressed to its height.
                        let transform = Transform::from_row(1., 0., 0., down / across, 0., y);
                        RadialGradient { fx: x, fy: 0., fr: 0., cx: x, cy: 0., cr: across, transform, spread_method: SpreadMethod::Pad, stops, anti_alias: false }.into()
                    }
                };
                fill(surface, &[*rect], Some(Fill { paint, ..Fill::default() }));
            }
            Item::Text(text) => write_text(surface, text, fonts.face(&list.faces[text.face])?),
            Item::Art { tree, place, clip, gray } => {
                let reach = reach(tree, *place, *clip);
                let Some(edge) = boxes(&[reach]) else { continue };
                if lines(tree, tree.root(), *gray) {
                    surface.push_clip_path(&edge, &FillRule::NonZero);
                    surface.push_transform(&matrix(*place));
                    let gray = *gray;
                    group(surface, &mut Drawing { tree, fonts, gray }, tree.root());
                    surface.pop();
                    surface.pop();
                    continue;
                }
                // Less sharp where the whole would take too much memory.
                let sharp = (PICTURE_DPI / list.dpi).min((0.9 * picture::MOST_PIXELS / (reach.w * reach.h)).sqrt());
                if let Some((part, x, y)) = picture::art(tree, *place, reach, *gray, sharp) {
                    let (wide, high) = (part.width(), part.height());
                    let image = Image::from_rgba8(part.take_demultiplied(), wide, high);
                    let scale = 1. / sharp;
                    if let Some(size) = Size::from_wh(wide as f32 * scale, high as f32 * scale) {
                        surface.push_transform(&Transform::from_translate(x as f32 * scale, y as f32 * scale));
                        surface.draw_image(image, size);
                        surface.pop();
                    }
                }
            }
        }
    }
    Ok(())
}

fn dots(surface: &mut Surface<'_>, rect: Rect, tile: &[&str], dot: f32, origin: (f32, f32), ink: Color) {
    let mut squares = Vec::new();
    for (row, line) in tile.iter().enumerate() {
        for (column, _) in line.bytes().enumerate().filter(|&(_, byte)| byte == b'#') {
            squares.push(Rect { x: column as f32 * dot, y: row as f32 * dot, w: dot, h: dot });
        }
    }
    let mut stream = surface.stream_builder();
    let mut inner = stream.surface();
    fill(&mut inner, &squares, solid(ink));
    inner.finish();
    let pattern = Pattern {
        stream: stream.finish(), transform: Transform::from_translate(origin.0, origin.1),
        width: tile.first().map_or(1, |line| line.len()) as f32 * dot, height: tile.len() as f32 * dot,
    };
    fill(surface, &[rect], Some(Fill { paint: pattern.into(), ..Fill::default() }));
}

fn write_text(surface: &mut Surface<'_>, text: &Text, font: Font) {
    if !(text.size > 0. && text.size.is_finite()) {
        return;
    }
    let clip = text.clip.filter(|clip| text.turn.is_some() || !clip.contains(text.extent())).and_then(|clip| boxes(&[clip]));
    if let Some(clip) = &clip {
        surface.push_clip_path(clip, &FillRule::NonZero);
    }
    if let Some(turn) = text.turn {
        surface.push_transform(&matrix(turn));
    }
    let mut at = 0.;
    let glyphs: Vec<_> = text.glyphs.iter().map(|glyph| {
        let start = at;
        at += glyph.advance;
        KrillaGlyph {
            glyph_id: GlyphId::new(glyph.id), text_range: glyph.from..glyph.to, x_advance: glyph.advance / text.size,
            x_offset: (glyph.x - start) / text.size, y_offset: -glyph.y / text.size, y_advance: 0., location: None,
        }
    }).collect();
    surface.set_stroke(None);
    surface.set_fill(solid(text.color));
    surface.draw_glyphs(Point::from_xy(text.at.0, text.at.1), &glyphs, font, &text.text, text.size, false);
    let rules: Vec<_> = text.rules.iter().map(|rule| rule.moved(text.at)).collect();
    fill(surface, &rules, solid(text.color));
    if text.turn.is_some() {
        surface.pop();
    }
    if clip.is_some() {
        surface.pop();
    }
}

struct Drawing<'a> {
    tree: &'a usvg::Tree,
    fonts: &'a mut Fonts,
    gray: bool,
}

/// Whether PDF can state all of a drawing. What it cannot becomes a picture.
fn lines(tree: &usvg::Tree, group: &usvg::Group, gray: bool) -> bool {
    let plain = |paint: &usvg::Paint| !matches!(paint, usvg::Paint::Pattern(_));
    group.mask().is_none() && group.filters().is_empty() && group.blend_mode() == usvg::BlendMode::Normal
        && group.clip_path().is_none_or(|clip| edge(clip).is_some())
        && group.children().iter().all(|node| match node {
            usvg::Node::Group(group) => lines(tree, group, gray),
            usvg::Node::Path(path) => path.fill().is_none_or(|fill| plain(fill.paint())) && path.stroke().is_none_or(|stroke| plain(stroke.paint())),
            usvg::Node::Image(image) => match image.kind() {
                usvg::ImageKind::SVG(tree) => lines(tree, tree.root(), gray),
                kind => !gray && image_of(kind).is_some(),
            },
            usvg::Node::Text(text) => lines(tree, text.flattened(), gray),
        })
}

/// A clip that is one outline.
fn edge(clip: &usvg::ClipPath) -> Option<(Path, FillRule)> {
    if clip.clip_path().is_some() {
        return None;
    }
    let mut place = clip.transform();
    let mut group = clip.root();
    loop {
        if group.clip_path().is_some() || group.mask().is_some() {
            return None;
        }
        match group.children() {
            [usvg::Node::Group(inner)] => {
                place = place.pre_concat(inner.transform());
                group = inner;
            }
            [usvg::Node::Path(path)] => {
                let rule = path.fill().map_or(FillRule::NonZero, |fill| rule(fill.rule()));
                return Some((outline(&path.data().clone().transform(place)?)?, rule));
            }
            _ => return None,
        }
    }
}

fn rule(rule: usvg::FillRule) -> FillRule {
    match rule {
        usvg::FillRule::NonZero => FillRule::NonZero,
        usvg::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

fn outline(path: &usvg::tiny_skia_path::Path) -> Option<Path> {
    let mut out = PathBuilder::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => out.move_to(p.x, p.y),
            PathSegment::LineTo(p) => out.line_to(p.x, p.y),
            PathSegment::QuadTo(a, p) => out.quad_to(a.x, a.y, p.x, p.y),
            PathSegment::CubicTo(a, b, p) => out.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y),
            PathSegment::Close => out.close(),
        }
    }
    out.finish()
}

fn place(at: usvg::Transform) -> Transform {
    Transform::from_row(at.sx, at.ky, at.kx, at.sy, at.tx, at.ty)
}

fn image_of(kind: &usvg::ImageKind) -> Option<Image> {
    match kind {
        usvg::ImageKind::JPEG(data) => Image::from_jpeg(data.clone().into(), true),
        usvg::ImageKind::PNG(data) => Image::from_png(data.clone().into(), true),
        usvg::ImageKind::GIF(data) => Image::from_gif(data.clone().into(), true),
        usvg::ImageKind::WEBP(data) => Image::from_webp(data.clone().into(), true),
        usvg::ImageKind::SVG(_) => return None,
    }.ok()
}

impl Drawing<'_> {
    fn color(&self, color: usvg::Color) -> Color {
        if self.gray {
            [picture::shade(color.red, color.green, color.blue); 3]
        } else {
            [color.red, color.green, color.blue]
        }
    }

    fn paint(&self, from: &usvg::Paint) -> Paint {
        let blend = |gradient: &usvg::BaseGradient| {
            let stops: Vec<_> = gradient.stops().iter().map(|stop| {
                let [red, green, blue] = self.color(stop.color());
                Stop { offset: part(stop.offset().get()), color: rgb::Color::new(red, green, blue).into(), opacity: part(stop.opacity().get()) }
            }).collect();
            let spread = match gradient.spread_method() {
                usvg::SpreadMethod::Pad => SpreadMethod::Pad,
                usvg::SpreadMethod::Reflect => SpreadMethod::Reflect,
                usvg::SpreadMethod::Repeat => SpreadMethod::Repeat,
            };
            (place(gradient.transform()), spread, stops)
        };
        match from {
            usvg::Paint::Color(color) => paint(self.color(*color)),
            usvg::Paint::LinearGradient(g) => {
                let (transform, spread_method, stops) = blend(g);
                LinearGradient { x1: g.x1(), y1: g.y1(), x2: g.x2(), y2: g.y2(), transform, spread_method, stops, anti_alias: false }.into()
            }
            usvg::Paint::RadialGradient(g) => {
                let (transform, spread_method, stops) = blend(g);
                RadialGradient {
                    fx: g.fx(), fy: g.fy(), fr: g.fr().get(), cx: g.cx(), cy: g.cy(), cr: g.r().get(), transform, spread_method, stops, anti_alias: false,
                }.into()
            }
            // `lines` keeps these out.
            usvg::Paint::Pattern(_) => paint([0; 3]),
        }
    }

    fn fill(&self, fill: &usvg::Fill) -> Fill {
        Fill { paint: self.paint(fill.paint()), opacity: part(fill.opacity().get()), rule: rule(fill.rule()) }
    }
}

fn group(surface: &mut Surface<'_>, drawing: &mut Drawing<'_>, from: &usvg::Group) {
    surface.push_transform(&place(from.transform()));
    let edge = from.clip_path().and_then(edge);
    if let Some((path, rule)) = &edge {
        surface.push_clip_path(path, rule);
    }
    let faint = from.opacity().get() < 1.;
    if faint {
        surface.push_opacity(part(from.opacity().get()));
    }
    for node in from.children() {
        match node {
            usvg::Node::Group(inner) => group(surface, drawing, inner),
            usvg::Node::Path(path) => draw_path(surface, drawing, path),
            usvg::Node::Image(image) if image.is_visible() => match image.kind() {
                usvg::ImageKind::SVG(tree) => {
                    let whole = Rect { x: 0., y: 0., w: tree.size().width(), h: tree.size().height() };
                    let Some(edge) = boxes(&[whole]) else { continue };
                    surface.push_clip_path(&edge, &FillRule::NonZero);
                    group(surface, &mut Drawing { tree, fonts: drawing.fonts, gray: drawing.gray }, tree.root());
                    surface.pop();
                }
                kind => {
                    if let Some((image, size)) = image_of(kind).zip(Size::from_wh(image.size().width(), image.size().height())) {
                        surface.draw_image(image, size);
                    }
                }
            },
            usvg::Node::Image(_) => {}
            usvg::Node::Text(text) => {
                if words(surface, drawing, text).is_none() {
                    group(surface, drawing, text.flattened());
                }
            }
        }
    }
    if faint {
        surface.pop();
    }
    if edge.is_some() {
        surface.pop();
    }
    surface.pop();
}

fn draw_path(surface: &mut Surface<'_>, drawing: &Drawing<'_>, path: &usvg::Path) {
    let Some(line) = outline(path.data()).filter(|_| path.is_visible()) else { return };
    let fill = path.fill().map(|fill| drawing.fill(fill));
    let stroke = path.stroke().map(|stroke| Stroke {
        paint: drawing.paint(stroke.paint()), width: stroke.width().get(), miter_limit: stroke.miterlimit().get(),
        line_cap: match stroke.linecap() {
            usvg::LineCap::Butt => LineCap::Butt,
            usvg::LineCap::Round => LineCap::Round,
            usvg::LineCap::Square => LineCap::Square,
        },
        line_join: match stroke.linejoin() {
            usvg::LineJoin::Round => LineJoin::Round,
            usvg::LineJoin::Bevel => LineJoin::Bevel,
            _ => LineJoin::Miter,
        },
        opacity: part(stroke.opacity().get()),
        dash: stroke.dasharray().map(|array| StrokeDash { array: array.to_vec(), offset: stroke.dashoffset() }),
    });
    if path.paint_order() == usvg::PaintOrder::StrokeAndFill && fill.is_some() {
        surface.set_fill(None);
        surface.set_stroke(stroke);
        surface.draw_path(&line);
        surface.set_stroke(None);
        surface.set_fill(fill);
    } else {
        surface.set_fill(fill);
        surface.set_stroke(stroke);
    }
    surface.draw_path(&line);
}

/// The text of a drawing as text. `None`, with nothing drawn, for one that is more than filled characters.
fn words(surface: &mut Surface<'_>, drawing: &mut Drawing<'_>, text: &usvg::Text) -> Option<()> {
    struct Stretch {
        font: Font,
        size: f32,
        turn: usvg::Transform,
        text: String,
        glyphs: Vec<(u32, f32, std::ops::Range<usize>)>,
    }
    let mut parts: Vec<(Fill, Vec<Stretch>, &usvg::layout::Span)> = Vec::new();
    for span in text.layouted().iter().filter(|span| span.visible) {
        if span.stroke.is_some() {
            return None;
        }
        let mut stretches: Vec<Stretch> = Vec::new();
        for glyph in &span.positioned_glyphs {
            let (font, units) = drawing.fonts.drawn(drawing.tree, glyph.font)?;
            let at = glyph.transform();
            // The size and the direction of the characters, apart.
            let size = at.sx.hypot(at.ky) * units;
            if size <= 0. {
                return None;
            }
            let unit = units / size;
            let turn = usvg::Transform::from_row(at.sx * unit, at.ky * unit, at.kx * unit, at.sy * unit, at.tx, at.ty);
            let near = |a: f32, b: f32| (a - b).abs() < 1e-3 * a.abs().max(1.);
            let same = |last: &Stretch| last.font == font && near(last.size, size)
                && near(last.turn.sx, turn.sx) && near(last.turn.ky, turn.ky) && near(last.turn.kx, turn.kx) && near(last.turn.sy, turn.sy);
            let along = stretches.last().filter(|last| same(last)).and_then(|last| {
                let mut origin = usvg::tiny_skia_path::Point::from_xy(at.tx, at.ty);
                last.turn.invert()?.map_point(&mut origin);
                (origin.y.abs() < 0.01 * size).then_some(origin.x)
            });
            if along.is_none() {
                stretches.push(Stretch { font, size, turn, text: String::new(), glyphs: Vec::new() });
            }
            let last = stretches.last_mut()?;
            let from = last.text.len();
            last.text.push_str(&glyph.text);
            last.glyphs.push((glyph.id.0.into(), along.unwrap_or(0.), from..last.text.len()));
        }
        parts.push((drawing.fill(span.fill.as_ref()?), stretches, span));
    }
    for (fill, stretches, span) in parts {
        for line in [&span.underline, &span.overline].into_iter().flatten() {
            draw_path(surface, drawing, line);
        }
        surface.set_stroke(None);
        surface.set_fill(Some(fill));
        for stretch in stretches {
            let next = stretch.glyphs.iter().skip(1).map(|(_, x, _)| *x).chain([stretch.glyphs.last().map_or(0., |(_, x, _)| *x)]);
            let glyphs: Vec<_> = stretch.glyphs.iter().zip(next).map(|((id, x, range), next)| KrillaGlyph {
                glyph_id: GlyphId::new(*id), text_range: range.clone(), x_advance: (next - x) / stretch.size,
                x_offset: 0., y_offset: 0., y_advance: 0., location: None,
            }).collect();
            surface.push_transform(&place(stretch.turn));
            surface.draw_glyphs(Point::from_xy(0., 0.), &glyphs, stretch.font, &stretch.text, stretch.size, false);
            surface.pop();
        }
        if let Some(line) = &span.line_through {
            draw_path(surface, drawing, line);
        }
    }
    Some(())
}
