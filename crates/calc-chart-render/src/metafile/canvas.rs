//! The drawing surface of a metafile (GDI's device context) as SVG: places, pens, brushes, fonts, clips, saved states
//! and the calls that use them. Both formats draw on it.

use super::bitmap::{Bitmap, Over};
use super::{Drawn, Limits, NotDrawn, symbol};
use std::fmt::Write as _;

pub(super) type Point = (f64, f64);

/// An affine map: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Map(pub [f64; 6]);

impl Map {
    pub const SAME: Self = Self([1., 0., 0., 1., 0., 0.]);

    /// First this one, then `next`.
    pub fn then(self, next: Self) -> Self {
        let ([a, b, c, d, e, f], [g, h, i, j, k, l]) = (self.0, next.0);
        Self([a * g + b * i, a * h + b * j, c * g + d * i, c * h + d * j, e * g + f * i + k, e * h + f * j + l])
    }
    pub fn at(self, (x, y): Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pen {
    /// `PS_SOLID` to `PS_INSIDEFRAME` in the low four bits, then the ends and the joins.
    pub style: u32,
    /// In the drawing's units, 0 for the thinnest.
    pub width: f64,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Brush {
    None,
    Solid(u32),
    /// `HS_HORIZONTAL` to `HS_DIAGCROSS`.
    Hatch(u32, u32),
    /// The name of a pattern among the drawing's definitions.
    Pattern(String),
    /// A pattern of two colors that are the text's and the ground's at the time of the drawing.
    TwoColors(std::rc::Rc<Bitmap>),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Font {
    /// Below zero the size of the letters, above it that of the line.
    pub height: f64,
    /// Tenths of a degree against the clock.
    pub angle: f64,
    pub weight: u32,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub charset: u8,
    pub face: String,
}

#[derive(Clone, Debug)]
pub(super) enum Object {
    Pen(Pen),
    Brush(Brush),
    Font(Font),
    /// A palette or a region: held only for its place in the list.
    Other,
}

/// What `SaveDC` saves.
#[derive(Clone)]
pub(super) struct State {
    /// 1 `MM_TEXT` to 8 `MM_ANISOTROPIC`.
    pub mode: u32,
    pub window: [f64; 4],
    pub view: [f64; 4],
    pub world: Map,
    pen: Pen,
    brush: Brush,
    font: Font,
    pub text_color: u32,
    pub back_color: u32,
    pub back_opaque: bool,
    pub align: u32,
    pub winding: bool,
    pub at: Point,
    pub counter_clockwise: bool,
    /// Room between letters, in the drawing's units.
    pub spacing: f64,
    /// The clip's number among the definitions.
    clip: Option<usize>,
    clip_depth: usize,
}

pub(super) struct Canvas {
    pub state: State,
    saved: Vec<State>,
    /// The picture's box on the device.
    pub frame: [f64; 4],
    /// How many device units a millimetre has across and down, for the mapping modes with a fixed size.
    pub per_mm: Point,
    /// The width of the thinnest line.
    pub hair: f64,
    /// The size to show it at when nobody says otherwise, in pixels.
    pub size: Option<Point>,
    out: String,
    definitions: String,
    named: usize,
    /// Between `BeginPath` and `EndPath`, the outline so far.
    path: Option<String>,
    /// The outline that `EndPath` closed.
    ready: Option<String>,
    pub pixels_left: usize,
    marks: usize,
}

const WHITE: u32 = 0x00FF_FFFF;

pub(super) fn css(color: u32) -> String {
    format!("#{:02x}{:02x}{:02x}", color & 255, color >> 8 & 255, color >> 16 & 255)
}

/// A number short enough, and never one that a reader of SVG refuses.
fn n(value: f64) -> String {
    let value = if value.is_finite() { value.clamp(-1e7, 1e7) } else { 0. };
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn pair((x, y): Point) -> String {
    format!("{} {}", n(x), n(y))
}

impl Canvas {
    pub fn new(frame: [f64; 4], per_mm: Point, hair: f64, size: Option<Point>) -> Self {
        let state = State {
            mode: 1,
            window: [0., 0., 1., 1.],
            view: [0., 0., 1., 1.],
            world: Map::SAME,
            pen: Pen { style: 0, width: 0., color: 0 },
            brush: Brush::Solid(WHITE),
            font: Font { height: -12., angle: 0., weight: 400, italic: false, underline: false, strike: false, charset: 0, face: "Arial".into() },
            text_color: 0,
            back_color: WHITE,
            back_opaque: true,
            align: 0,
            winding: false,
            at: (0., 0.),
            counter_clockwise: true,
            spacing: 0.,
            clip: None,
            clip_depth: 0,
        };
        Self {
            state, saved: Vec::new(), frame, per_mm, hair, size, out: String::new(), definitions: String::new(), named: 0,
            path: None, ready: None, pixels_left: Limits::PIXELS, marks: 0,
        }
    }

    /// The finished picture, `None` when nothing was drawn.
    pub fn finish(self) -> Option<String> {
        let [left, top, width, height] = self.frame;
        if self.marks == 0 || !(width > 0. && height > 0. && width < 1e7 && height < 1e7) {
            return None;
        }
        let (across, down) = self.size.filter(|(w, h)| *w >= 1. && *h >= 1.).unwrap_or((width / self.hair, height / self.hair));
        let size = format!(" width=\"{}\" height=\"{}\"", n(across), n(down));
        let definitions = if self.definitions.is_empty() { String::new() } else { format!("<defs>{}</defs>", self.definitions) };
        Some(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\"{size} viewBox=\"{} {} {} {}\" preserveAspectRatio=\"none\" xml:space=\"preserve\">{definitions}{}</svg>",
            n(left), n(top), n(width), n(height), self.out
        ))
    }

    /// From the drawing's units to the device's.
    pub fn map(&self) -> Map {
        let state = &self.state;
        let [wx, wy, ww, wh] = state.window;
        let [vx, vy, vw, vh] = state.view;
        // Millimetres in one unit of the modes with a fixed size; `y` goes up in them.
        let fixed = |unit: f64| (unit * self.per_mm.0, -unit * self.per_mm.1);
        let (sx, sy) = match state.mode {
            2 => fixed(0.1),
            3 => fixed(0.01),
            4 => fixed(0.254),
            5 => fixed(0.0254),
            6 => fixed(25.4 / 1440.),
            7 | 8 => {
                let (sx, sy) = (vw / ww, vh / wh);
                if state.mode == 7 {
                    // One size of unit both ways: the smaller.
                    let least = sx.abs().min(sy.abs());
                    (least.copysign(sx), least.copysign(sy))
                } else {
                    (sx, sy)
                }
            }
            _ => (1., 1.),
        };
        let page = Map([sx, 0., 0., sy, vx - wx * sx, vy - wy * sy]);
        state.world.then(if page.0.iter().all(|v| v.is_finite()) { page } else { Map::SAME })
    }

    pub fn save(&mut self) -> Drawn {
        if self.saved.len() >= Limits::DEPTH {
            return Err(NotDrawn);
        }
        self.saved.push(self.state.clone());
        Ok(())
    }

    /// `RestoreDC`: below zero that many back, above it the state of that number.
    pub fn restore(&mut self, which: f64) {
        let count = self.saved.len();
        let index = if which < 0. { count.checked_sub(which.abs() as usize) } else { (which as usize).checked_sub(1) };
        if let Some(index) = index.filter(|index| *index < count) {
            self.saved.truncate(index + 1);
            if let Some(state) = self.saved.pop() {
                self.state = state;
            }
        }
    }

    /// The character set and the name of the font.
    pub fn font(&self) -> (u8, String) {
        (self.state.font.charset, self.state.font.face.clone())
    }

    pub fn select(&mut self, object: &Object) {
        match object {
            Object::Pen(pen) => self.state.pen = pen.clone(),
            Object::Brush(brush) => self.state.brush = brush.clone(),
            Object::Font(font) => self.state.font = font.clone(),
            Object::Other => {}
        }
    }

    /// One of the objects that are always there (`GetStockObject`).
    pub fn select_stock(&mut self, index: u32) {
        let state = &mut self.state;
        match index {
            0 => state.brush = Brush::Solid(WHITE),
            1 => state.brush = Brush::Solid(0x00C0_C0C0),
            2 => state.brush = Brush::Solid(0x0080_8080),
            3 => state.brush = Brush::Solid(0x0040_4040),
            4 | 18 => state.brush = Brush::Solid(0),
            5 => state.brush = Brush::None,
            6 => state.pen = Pen { style: 0, width: 0., color: WHITE },
            7 | 19 => state.pen = Pen { style: 0, width: 0., color: 0 },
            8 => state.pen = Pen { style: 5, width: 0., color: 0 },
            10..=17 => state.font = Font { height: -13., angle: 0., weight: 400, italic: false, underline: false, strike: false, charset: 0, face: if matches!(index, 10 | 11 | 16) { "Courier New" } else { "Arial" }.into() },
            _ => {}
        }
    }

    fn write(&mut self, markup: &str) -> Drawn {
        self.out.push_str(markup);
        self.marks += 1;
        self.check()
    }

    fn check(&self) -> Drawn {
        if self.out.len() + self.definitions.len() + self.path.as_ref().map_or(0, String::len) > Limits::DRAWING { Err(NotDrawn) } else { Ok(()) }
    }

    fn name(&mut self) -> usize {
        self.named += 1;
        self.named
    }

    fn clipped(&self) -> String {
        self.state.clip.map_or(String::new(), |clip| format!(" clip-path=\"url(#k{clip})\""))
    }

    // Clips.

    pub fn clip_all(&mut self) {
        self.state.clip = None;
        self.state.clip_depth = 0;
    }

    /// Keeps to what `outline` (in the device's units) holds, within the clip so far when `within`.
    fn clip_to(&mut self, outline: &str, even_odd: bool, within: bool) -> Drawn {
        let parent = if within { self.clipped() } else { String::new() };
        let depth = if within { self.state.clip_depth + 1 } else { 1 };
        if depth > Limits::DEPTH {
            return Err(NotDrawn);
        }
        let number = self.name();
        let _ = write!(self.definitions, "<clipPath id=\"k{number}\"{parent}><path d=\"{outline}\"{}/></clipPath>", if even_odd { " clip-rule=\"evenodd\"" } else { "" });
        self.state.clip = Some(number);
        self.state.clip_depth = depth;
        self.check()
    }

    /// `SelectClipRgn` and its kin with rectangles in the device's units: 1 within, 4 without, 5 instead.
    pub fn clip_region(&mut self, mode: u32, boxes: &[[f64; 4]]) -> Drawn {
        let mut outline = String::new();
        for [l, t, r, b] in boxes {
            let _ = write!(outline, "M{}H{}V{}H{}Z", pair((*l, *t)), n(*r), n(*b), n(*l));
        }
        match mode {
            1 => self.clip_to(&outline, false, true),
            4 => self.clip_to(&format!("M-1e6-1e6H1e6V1e6H-1e6Z{outline}"), true, true),
            5 => self.clip_to(&outline, false, false),
            _ => Err(NotDrawn),
        }
    }

    pub fn clip_box(&mut self, corners: [f64; 4], inside: bool) -> Drawn {
        let outline = self.box_outline(corners);
        if inside { self.clip_to(&outline, false, true) } else { self.clip_to(&format!("M-1e6-1e6H1e6V1e6H-1e6Z{outline}"), true, true) }
    }

    pub fn clip_path(&mut self, mode: u32) -> Drawn {
        let Some(outline) = self.ready.take() else { return Ok(()) };
        let even_odd = !self.state.winding;
        match mode {
            1 => self.clip_to(&outline, even_odd, true),
            5 => self.clip_to(&outline, even_odd, false),
            _ => Err(NotDrawn),
        }
    }

    // Outlines.

    pub fn begin_path(&mut self) {
        self.path = Some(String::new());
        self.ready = None;
    }
    pub fn end_path(&mut self) {
        self.ready = self.path.take();
    }
    pub fn abort_path(&mut self) {
        (self.path, self.ready) = (None, None);
    }
    pub fn close_figure(&mut self) {
        if let Some(path) = self.path.as_mut().filter(|path| !path.is_empty()) {
            path.push('Z');
        }
    }
    pub fn paint_path(&mut self, fill: bool, stroke: bool) -> Drawn {
        match self.ready.take() {
            Some(outline) if !outline.is_empty() => self.paint(&outline, fill, stroke),
            _ => Ok(()),
        }
    }

    /// The outline with the state's brush and pen, or added to the path that is being made.
    fn put(&mut self, outline: &str, fill: bool, stroke: bool) -> Drawn {
        if let Some(path) = &mut self.path {
            path.push_str(outline);
            return self.check();
        }
        self.paint(outline, fill, stroke)
    }

    fn paint(&mut self, outline: &str, fill: bool, stroke: bool) -> Drawn {
        let filled = if fill { self.fill()? } else { "none".into() };
        let stroked = if stroke { self.stroke() } else { String::new() };
        if filled == "none" && stroked.is_empty() {
            // Drawn with nothing: still a picture that was read.
            self.marks += 1;
            return Ok(());
        }
        let rule = if fill && !self.state.winding { " fill-rule=\"evenodd\"" } else { "" };
        let clip = self.clipped();
        self.write(&format!("<path d=\"{outline}\" fill=\"{filled}\"{rule}{stroked}{clip}/>"))
    }

    /// The brush as a `fill`.
    fn fill(&mut self) -> Drawn<String> {
        Ok(match self.state.brush.clone() {
            Brush::None => "none".into(),
            Brush::Solid(color) => css(color),
            Brush::Pattern(name) => format!("url(#{name})"),
            Brush::TwoColors(bitmap) => {
                self.pixels_left = self.pixels_left.checked_sub(bitmap.pixels.len()).ok_or(NotDrawn)?;
                let color = |color: u32| [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255];
                let (text, back) = (color(self.state.text_color), color(self.state.back_color));
                let pixels = bitmap.pixels.iter().map(|pixel| if pixel[0] == 0 { text } else { back }).collect();
                let Brush::Pattern(name) = self.pattern(&Bitmap { pixels, ..*bitmap })? else { return Err(NotDrawn) };
                format!("url(#{name})")
            }
            Brush::Hatch(style, color) => {
                // Eight pixels from one line to the next.
                let step = self.hair * 8.;
                let lines = match style {
                    0 => "M0 4H8",
                    1 => "M4 0V8",
                    2 => "M-1-1L9 9",
                    3 => "M-1 9L9-1",
                    4 => "M0 4H8M4 0V8",
                    _ => "M-1-1L9 9M-1 9L9-1",
                };
                let ground = if self.state.back_opaque { format!("<path d=\"M0 0H8V8H0Z\" fill=\"{}\"/>", css(self.state.back_color)) } else { String::new() };
                let name = format!("h{}", self.name());
                let _ = write!(
                    self.definitions,
                    "<pattern id=\"{name}\" width=\"{0}\" height=\"{0}\" patternUnits=\"userSpaceOnUse\" viewBox=\"0 0 8 8\">{ground}<path d=\"{lines}\" stroke=\"{1}\" fill=\"none\"/></pattern>",
                    n(step), css(color)
                );
                self.check()?;
                format!("url(#{name})")
            }
        })
    }

    /// The pen as attributes, empty for none.
    fn stroke(&self) -> String {
        let pen = &self.state.pen;
        if pen.style & 15 == 5 {
            return String::new();
        }
        let [a, b, c, d, ..] = self.map().0;
        let width = (pen.width.abs() * (a * d - b * c).abs().sqrt()).max(self.hair);
        let mut out = format!(" stroke=\"{}\" stroke-width=\"{}\"", css(pen.color), n(width.max(0.01)));
        let dashes: &[f64] = match pen.style & 15 {
            1 => &[3., 1.],
            2 => &[1., 1.],
            3 => &[3., 1., 1., 1.],
            4 => &[3., 1., 1., 1., 1., 1.],
            _ => &[],
        };
        if !dashes.is_empty() {
            // A thin line's dashes are of a size of their own.
            let unit = width.max(self.hair * 3.);
            let _ = write!(out, " stroke-dasharray=\"{}\"", dashes.iter().map(|d| n(d * unit)).collect::<Vec<_>>().join(" "));
        }
        out.push_str(match pen.style >> 8 & 15 {
            0 if width > self.hair => " stroke-linecap=\"round\"",
            1 => " stroke-linecap=\"square\"",
            _ => "",
        });
        out.push_str(match pen.style >> 12 & 15 {
            0 => " stroke-linejoin=\"round\"",
            1 => " stroke-linejoin=\"bevel\"",
            _ => "",
        });
        out
    }

    // Lines and shapes, in the drawing's units.

    pub fn move_to(&mut self, to: Point) {
        self.state.at = to;
        let start = format!("M{}", pair(self.map().at(to)));
        if let Some(path) = &mut self.path {
            path.push_str(&start);
        }
    }

    /// Goes on from the present place: lines, or curves of three points each.
    pub fn onward(&mut self, points: &[Point], curves: bool) -> Drawn {
        let Some(last) = points.last() else { return Ok(()) };
        let map = self.map();
        let going = self.path.as_ref().is_some_and(|path| !path.is_empty() && !path.ends_with('Z'));
        let mut outline = if going { String::new() } else { format!("M{}", pair(map.at(self.state.at))) };
        run(&mut outline, map, points, curves);
        self.state.at = *last;
        self.put(&outline, false, true)
    }

    pub fn lines(&mut self, points: &[Point], curves: bool) -> Drawn {
        let Some((first, rest)) = points.split_first() else { return Ok(()) };
        let map = self.map();
        let mut outline = format!("M{}", pair(map.at(*first)));
        run(&mut outline, map, rest, curves);
        self.put(&outline, false, true)
    }

    /// Closed outlines that are filled together.
    pub fn polygons(&mut self, polygons: &[&[Point]]) -> Drawn {
        let map = self.map();
        let mut outline = String::new();
        for points in polygons {
            let Some((first, rest)) = points.split_first() else { continue };
            let _ = write!(outline, "M{}", pair(map.at(*first)));
            run(&mut outline, map, rest, false);
            outline.push('Z');
        }
        if outline.is_empty() { Ok(()) } else { self.put(&outline, true, true) }
    }

    fn box_outline(&self, [l, t, r, b]: [f64; 4]) -> String {
        let map = self.map();
        let corner = |x, y| pair(map.at((x, y)));
        format!("M{}L{}L{}L{}Z", corner(l, t), corner(r, t), corner(r, b), corner(l, b))
    }

    pub fn rectangle(&mut self, corners: [f64; 4]) -> Drawn {
        let outline = self.box_outline(corners);
        self.put(&outline, true, true)
    }

    pub fn fill_box(&mut self, corners: [f64; 4], color: u32) -> Drawn {
        let outline = self.box_outline(corners);
        let clip = self.clipped();
        self.write(&format!("<path d=\"{outline}\" fill=\"{}\"{clip}/>", css(color)))
    }

    /// The box in the brush alone, as `PatBlt` paints.
    pub fn paint_box(&mut self, corners: [f64; 4]) -> Drawn {
        let outline = self.box_outline(corners);
        self.paint(&outline, true, false)
    }

    /// Boxes in the device's units, in `object`'s brush.
    pub fn paint_region(&mut self, boxes: &[[f64; 4]], brush: Option<&Object>) -> Drawn {
        let mut outline = String::new();
        for [l, t, r, b] in boxes {
            let _ = write!(outline, "M{}H{}V{}H{}Z", pair((*l, *t)), n(*r), n(*b), n(*l));
        }
        let own = self.state.brush.clone();
        if let Some(Object::Brush(brush)) = brush {
            self.state.brush = brush.clone();
        }
        let done = if outline.is_empty() { Ok(()) } else { self.paint(&outline, true, false) };
        self.state.brush = own;
        done
    }

    /// A box with round corners `across` wide and `down` high.
    pub fn round_box(&mut self, [l, t, r, b]: [f64; 4], across: f64, down: f64) -> Drawn {
        let (l, r, t, b) = (l.min(r), l.max(r), t.min(b), t.max(b));
        let (rx, ry) = ((across.abs() / 2.).min((r - l) / 2.), (down.abs() / 2.).min((b - t) / 2.));
        let (kx, ky) = (rx * (1. - ROUND), ry * (1. - ROUND));
        let map = self.map();
        let mut outline = format!("M{}", pair(map.at((l + rx, t))));
        for (line, curve) in [
            ((r - rx, t), [(r - kx, t), (r, t + ky), (r, t + ry)]),
            ((r, b - ry), [(r, b - ky), (r - kx, b), (r - rx, b)]),
            ((l + rx, b), [(l + kx, b), (l, b - ky), (l, b - ry)]),
            ((l, t + ry), [(l, t + ky), (l + kx, t), (l + rx, t)]),
        ] {
            run(&mut outline, map, &[line], false);
            run(&mut outline, map, &curve, true);
        }
        outline.push('Z');
        self.put(&outline, true, true)
    }

    pub fn ellipse(&mut self, corners: [f64; 4]) -> Drawn {
        let [l, t, r, b] = corners;
        self.round_box(corners, r - l, b - t)
    }

    /// Part of the ellipse in the box from the ray through `from` to that through `to`.
    pub fn arc(&mut self, [l, t, r, b]: [f64; 4], from: Point, to: Point, kind: Arc) -> Drawn {
        let ((cx, cy), (rx, ry)) = (((l + r) / 2., (t + b) / 2.), ((r - l).abs() / 2., (b - t).abs() / 2.));
        if rx <= 0. || ry <= 0. {
            return Ok(());
        }
        let angle = |(x, y): Point| f64::atan2((y - cy) / ry, (x - cx) / rx);
        let (start, end) = (angle(from), angle(to));
        let whole = std::f64::consts::TAU;
        // `y` grows downward: against the clock is toward smaller angles.
        let mut sweep = if self.state.counter_clockwise { -(start - end).rem_euclid(whole) } else { (end - start).rem_euclid(whole) };
        if sweep == 0. {
            sweep = whole;
        }
        let place = |angle: f64| (cx + rx * angle.cos(), cy + ry * angle.sin());
        let first = place(start);
        let mut points = Vec::new();
        let step = sweep / 4.;
        let reach = 4. / 3. * (step / 4.).tan();
        for quarter in 0..4 {
            let (a, b) = (start + step * f64::from(quarter), start + step * f64::from(quarter + 1));
            points.push((cx + rx * (a.cos() - reach * a.sin()), cy + ry * (a.sin() + reach * a.cos())));
            points.push((cx + rx * (b.cos() + reach * b.sin()), cy + ry * (b.sin() - reach * b.cos())));
            points.push(place(b));
        }
        if kind == Arc::Onward {
            self.onward(&[first], false)?;
            return self.onward(&points, true);
        }
        let map = self.map();
        let mut outline = format!("M{}", pair(map.at(first)));
        run(&mut outline, map, &points, true);
        if kind == Arc::Pie {
            run(&mut outline, map, &[(cx, cy)], false);
        }
        if kind != Arc::Open {
            outline.push('Z');
        }
        self.put(&outline, kind != Arc::Open, true)
    }

    // Pictures.

    /// The part `from` (across, down, width and height in its pixels, from the top left) of `bitmap` in the box at
    /// `to` (across, down, width and height).
    pub fn picture(&mut self, bitmap: &Bitmap, from: [f64; 4], to: [f64; 4], over: Over) -> Drawn {
        let [mut x, mut y, mut width, mut height] = to;
        let [mut sx, mut sy, mut sw, mut sh] = from;
        // Turned over when one side counts backwards.
        let mut turned = (false, false);
        if sw < 0. {
            (sx, sw, turned.0) = (sx + sw, -sw, true);
        }
        if sh < 0. {
            (sy, sh, turned.1) = (sy + sh, -sh, true);
        }
        if width < 0. {
            (x, width, turned.0) = (x + width, -width, !turned.0);
        }
        if height < 0. {
            (y, height, turned.1) = (y + height, -height, !turned.1);
        }
        // Only what the bitmap has.
        let (left, top) = (sx.max(0.).floor(), sy.max(0.).floor());
        let (right, bottom) = ((sx + sw).min(bitmap.width as f64).ceil(), (sy + sh).min(bitmap.height as f64).ceil());
        if right <= left || bottom <= top || width <= 0. || height <= 0. {
            return Ok(());
        }
        let (kx, ky) = (width / sw, height / sh);
        let place = [x + (left - sx) * kx, y + (top - sy) * ky, (right - left) * kx, (bottom - top) * ky];
        let address = bitmap.address((left as usize, top as usize, (right - left) as usize, (bottom - top) as usize), over)?;
        let (px, ax) = if turned.0 { (2. * x + width - place[0], -1.) } else { (place[0], 1.) };
        let (py, ay) = if turned.1 { (2. * y + height - place[1], -1.) } else { (place[1], 1.) };
        // One unit of the image is a pixel of it.
        let map = Map([ax * kx, 0., 0., ay * ky, px, py]).then(self.map());
        let [a, b, c, d, e, f] = map.0;
        let whole = |v: f64| if v.is_finite() { v.clamp(-1e7, 1e7) } else { 0. };
        let clip = self.clipped();
        let image = format!(
            "<image width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" transform=\"matrix({} {} {} {} {} {})\" href=\"{address}\"/>",
            right - left, bottom - top, whole(a), whole(b), whole(c), whole(d), n(e), n(f)
        );
        // The clip is in the device's units, so it stands outside of the image's own map.
        self.write(&if clip.is_empty() { image } else { format!("<g{clip}>{image}</g>") })
    }

    /// A brush of `bitmap`, one device pixel to each of its own.
    pub fn pattern(&mut self, bitmap: &Bitmap) -> Drawn<Brush> {
        let address = bitmap.address((0, 0, bitmap.width, bitmap.height), Over::Copy)?;
        let name = format!("b{}", self.name());
        let (width, height) = (bitmap.width as f64 * self.hair, bitmap.height as f64 * self.hair);
        let _ = write!(
            self.definitions,
            "<pattern id=\"{name}\" width=\"{0}\" height=\"{1}\" patternUnits=\"userSpaceOnUse\"><image width=\"{0}\" height=\"{1}\" preserveAspectRatio=\"none\" href=\"{address}\"/></pattern>",
            n(width), n(height)
        );
        self.check()?;
        Ok(Brush::Pattern(name))
    }

    // Text.

    /// `text` at `at`, each letter's room in `advances` when the file says it (in the drawing's units, one for each
    /// UTF-16 unit of the text), on a `ground` in the ground's color, and only what is inside of `inside`.
    pub fn text(&mut self, at: Point, text: &str, advances: Option<&[f64]>, ground: Option<[f64; 4]>, inside: Option<[f64; 4]>) -> Drawn {
        if let Some(corners) = ground {
            self.fill_box(corners, self.state.back_color)?;
        }
        let Some(corners) = inside else { return self.words(at, text, advances, ground.is_some()) };
        let own = (self.state.clip, self.state.clip_depth);
        self.clip_box(corners, true)?;
        let done = self.words(at, text, advances, ground.is_some());
        (self.state.clip, self.state.clip_depth) = own;
        done
    }

    fn words(&mut self, at: Point, text: &str, advances: Option<&[f64]>, grounded: bool) -> Drawn {
        if self.path.is_some() {
            // Letters as outlines need the font's own.
            return Err(NotDrawn);
        }
        let update = self.state.align & 1 != 0;
        let at = if update { self.state.at } else { at };
        let map = self.map();
        let [a, b, c, d, ..] = map.0;
        let (across, down) = (a.hypot(b), c.hypot(d));
        let font = self.state.font.clone();
        // Where the file has the height of the line, the letters take what Arial and Times leave them.
        let size = down * if font.height < 0. { -font.height } else if font.height > 0. { font.height / 1.15 } else { 12. * self.hair / down.max(1e-9) };
        let (x, mut y) = map.at(at);
        let y_line = y;
        y += match self.state.align & 24 {
            24 => 0.,
            8 => -0.21 * size,
            _ => 0.9 * size,
        };
        let units: Vec<f64> = match advances {
            Some(advances) => advances.iter().map(|advance| advance * across).collect(),
            None => Vec::new(),
        };
        let wide: f64 = units.iter().sum();
        let left = match self.state.align & 6 {
            2 if !units.is_empty() => x - wide,
            6 if !units.is_empty() => x - wide / 2.,
            _ => x,
        };
        let turn = b.atan2(a).to_degrees() - font.angle / 10.;
        let mut attributes = String::new();
        if turn.rem_euclid(360.) > 0.01 && turn.rem_euclid(360.) < 359.99 {
            let _ = write!(attributes, " transform=\"rotate({} {} {})\"", n(turn), n(x), n(y_line));
        }
        attributes.push_str(&self.clipped());
        let color = css(self.state.text_color);
        if self.state.back_opaque && !grounded && !units.is_empty() && !text.trim().is_empty() {
            let ground = css(self.state.back_color);
            self.write(&format!("<path d=\"M{}h{}v{}h{}Z\" fill=\"{ground}\"{attributes}/>", pair((left, y - 0.9 * size)), n(wide), n(1.11 * size), n(-wide)))?;
        }
        if update {
            // Without the letters' own widths, half their size is the best guess.
            let moved = if units.is_empty() { text.chars().count() as f64 * size * 0.5 } else { wide };
            self.state.at.0 = at.0 + if across > 0. { moved / across } else { 0. };
        }

        let kind = Kind::of(&font);
        // Letters that join, or go from right to left, are laid out together in the room that all of them have.
        let joined = !units.is_empty() && text.chars().any(|c| matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}'));
        let mut letters: Vec<(char, Option<f64>)> = Vec::new();
        let mut unit = 0;
        let mut place = left;
        let mut last = left;
        for letter in text.chars() {
            let own = (!units.is_empty()).then_some(place);
            let taken = letter.len_utf16();
            place += units.iter().skip(unit).take(taken).sum::<f64>();
            unit += taken;
            if letter != ' ' {
                last = place;
            }
            let code = u32::from(letter);
            let shown = match kind {
                Kind::Plain => Ok(letter),
                Kind::Symbol => match symbol::symbol(code).ok_or(NotDrawn)? {
                    symbol::Shown::Letter(letter) => Ok(letter),
                    symbol::Shown::Piece(outline) => Err(outline.to_vec()),
                },
                Kind::MtExtra => Ok(symbol::mt_extra(code).ok_or(NotDrawn)?),
                Kind::Fences if letter == ' ' => Ok(letter),
                Kind::Fences => Err(symbol::fences(code).ok_or(NotDrawn)?),
            };
            let shown = match shown {
                Ok(letter) => letter,
                // Among other letters its place needs their widths.
                Err(_) if own.is_none() && text.chars().count() > 1 => return Err(NotDrawn),
                Err(outline) => {
                    let mut path = String::new();
                    for (index, (px, py)) in outline.iter().enumerate() {
                        let _ = write!(path, "{}{}", if index == 0 { 'M' } else { 'L' }, pair((own.unwrap_or(left) + px * size / 1000., y - py * size / 1000.)));
                    }
                    self.write(&format!("<path d=\"{path}Z\" fill=\"{color}\"{attributes}/>"))?;
                    continue;
                }
            };
            // SVG allows no control characters.
            letters.push((if (shown < ' ') || matches!(shown, '\u{7F}'..='\u{9F}' | '\u{FFFE}' | '\u{FFFF}') { ' ' } else { shown }, own));
        }
        while letters.last().is_some_and(|(letter, _)| *letter == ' ') {
            letters.pop();
        }
        if letters.is_empty() {
            self.marks += 1;
            return Ok(());
        }
        // A browser drops a space at the start and joins several, with the places that belong to them.
        for (letter, _) in letters.iter_mut().filter(|(letter, _)| !joined && *letter == ' ') {
            *letter = '\u{A0}';
        }
        // One place for each UTF-16 unit; without the file's widths the letters run on as the font has them.
        let places = if joined {
            let _ = write!(attributes, " textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"", n((last - left).abs().max(0.01)));
            // The spaces at the end of a line that is read from the right stand at its left.
            n(if self.state.align & 0x100 != 0 { left + place - last } else { left })
        } else if letters[0].1.is_some() {
            let mut places = Vec::with_capacity(letters.len());
            for (letter, own) in &letters {
                places.push(n(own.unwrap_or(left)));
                if letter.len_utf16() == 2 {
                    places.push(n(own.unwrap_or(left)));
                }
            }
            places.join(" ")
        } else {
            n(left)
        };
        if letters[0].1.is_none() {
            attributes.push_str(match self.state.align & 6 {
                2 => " text-anchor=\"end\"",
                6 => " text-anchor=\"middle\"",
                _ => "",
            });
            if self.state.spacing != 0. {
                let _ = write!(attributes, " letter-spacing=\"{}\"", n(self.state.spacing * across));
            }
        }
        if font.weight >= 600 {
            attributes.push_str(" font-weight=\"700\"");
        }
        if font.italic {
            attributes.push_str(" font-style=\"italic\"");
        }
        match (font.underline, font.strike) {
            (true, true) => attributes.push_str(" text-decoration=\"underline line-through\""),
            (true, false) => attributes.push_str(" text-decoration=\"underline\""),
            (false, true) => attributes.push_str(" text-decoration=\"line-through\""),
            (false, false) => {}
        }
        let family = kind.family(&font.face);
        let words: String = letters.iter().map(|(letter, _)| *letter).collect();
        self.write(&format!(
            "<text x=\"{places}\" y=\"{}\" font-size=\"{}\" font-family=\"{family}\" fill=\"{color}\"{attributes}>{}</text>",
            n(y), n(size), crate::svg::escape(&words)
        ))
    }
}

/// How far a curve's inner points stand from its ends for a quarter of a circle, as a part of the radius.
const ROUND: f64 = 0.552_284_75;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Arc {
    Open,
    Chord,
    Pie,
    /// Joined to the present place, which moves to its end.
    Onward,
}

/// Lines to each of `points`, or curves of three.
fn run(out: &mut String, map: Map, points: &[Point], curves: bool) {
    if curves {
        for three in points.chunks_exact(3) {
            let _ = write!(out, "C{} {} {}", pair(map.at(three[0])), pair(map.at(three[1])), pair(map.at(three[2])));
        }
    } else {
        for point in points {
            let _ = write!(out, "L{}", pair(map.at(*point)));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Symbol,
    MtExtra,
    Fences,
}

impl Kind {
    fn of(font: &Font) -> Self {
        let is = |name: &str| font.face.eq_ignore_ascii_case(name);
        if is("Symbol") {
            Self::Symbol
        } else if is("MT Extra") || is("MT Extra Tiger") {
            Self::MtExtra
        } else if is("Fences") {
            Self::Fences
        } else {
            Self::Plain
        }
    }

    /// The fonts to look for, as an attribute's value.
    fn family(self, face: &str) -> String {
        let serif = "'Times New Roman','Liberation Serif',serif";
        if self != Self::Plain {
            return format!("{serif},'Cambria Math'");
        }
        // A font for upright lines of Asian letters is the same font.
        let face: String = face.trim_start_matches('@').chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '&' | '+')).take(32).collect();
        let last = if ["times", "roman", "serif", "georgia", "garamond", "cambria", "palatino", "book"].iter().any(|own| face.to_ascii_lowercase().contains(own)) && !face.to_ascii_lowercase().contains("sans") {
            serif
        } else if face.to_ascii_lowercase().contains("courier") {
            "'Courier New',monospace"
        } else {
            "Arial,'Liberation Sans',sans-serif"
        };
        if face.is_empty() { last.into() } else { format!("'{}',{last}", crate::svg::escape(&face)) }
    }
}
