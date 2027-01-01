//! The drawing layer of a sheet (dc-zjsg.1): the objects of its drawing part that are not charts.
//! Shapes, text boxes, pictures, connectors and groups, each with its anchor, name, geometry,
//! fill, outline and text. An object the file states is a *source* object: its XML stays in the
//! package as stored, and what this model holds of it is what a reader may ask. A new object is
//! written by the saver as Excel writes one. Objects the model does not hold (SmartArt, OLE
//! frames, ink, non-chart graphic frames) are counted in [`SheetShapes::unread`] and stay in the
//! package untouched.

use crate::ChartAnchor;

/// The kind of drawing object, by the element the drawing part stores it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// `xdr:sp`: an auto shape (a preset or custom geometry, optional text).
    Shape,
    /// `xdr:sp` with `txBox="1"` on its non-visual properties: a text box.
    TextBox,
    /// `xdr:pic`.
    Picture,
    /// `xdr:cxnSp`: a connector (a line is a connector of the `line` geometry).
    Connector,
    /// `xdr:grpSp`.
    Group,
    /// `xdr:graphicFrame` with a slicer of a table ([`Shape::slicer`]).
    Slicer,
}

/// The drawing of another sheet that a copied object is written from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DrawingSource {
    pub sheet: crate::value::SheetId,
    /// Its part in the file.
    pub part: String,
    /// The object came along with its whole sheet: a cell of that sheet whose text it shows is one of the copy.
    pub whole_sheet: bool,
}

/// What a slicer does with the items that the table's other filters leave without a row (`crossFilter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CrossFilter {
    /// They look and stand like the others.
    None,
    /// They are pale and come after the others.
    #[default]
    DataFirst,
    /// They are pale and stay in their place.
    InPlace,
}

/// Buttons for the values of one column of a table, or of one field of PivotTables, which filter it. What is chosen is
/// the column's filter in the table, or the items that the PivotTables show. Slicers with the same `cache` share the
/// settings from `table` on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Slicer {
    /// Its name in the workbook, which formulas and macros don't use; the drawing object has a name of its own.
    pub name: String,
    pub caption: Option<String>,
    /// How many columns its buttons stand in.
    pub columns: u32,
    /// The height of a button in EMU.
    pub row_height: u32,
    pub show_caption: bool,
    /// It can't be moved or sized by hand (`lockedPosition`).
    pub locked: bool,
    /// The slicer style; the workbook's default when absent.
    pub style: Option<String>,
    /// The name of its cache, which is a name of the workbook too (`Slicer_Region`).
    pub cache: String,
    /// [`crate::Table::id`] and one of [`crate::Table::column_ids`]; both 0 for a slicer of PivotTables.
    pub table: u32,
    pub column: u32,
    pub descending: bool,
    /// Items are ordered by the custom lists where one has them.
    pub custom_lists: bool,
    pub cross_filter: CrossFilter,
    pub hide_without_data: bool,
    /// What it filters instead of a table. The PivotTables themselves name the slicers they follow
    /// ([`crate::pivot::PivotTable::slicers`]).
    pub pivot: Option<PivotSlicer>,
}

/// The field of PivotTables that a slicer filters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotSlicer {
    /// [`crate::pivot::PivotCache::slicer_id`] of the data of its PivotTables.
    pub cache: u32,
    /// The name of the field there.
    pub field: String,
    /// `showMissing`: items that the source has lost are to be shown. Excel 16.0.20729 lists them either way.
    pub show_missing: bool,
    /// The buttons in their order. With PivotTables, what is chosen follows from them; without any it stands here alone.
    pub items: Vec<PivotSlicerItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PivotSlicerItem {
    /// Its number in the field of the cache.
    pub item: u32,
    pub chosen: bool,
    /// The choices in the other fields leave records with it.
    pub has_data: bool,
}

impl Slicer {
    /// The height of a new slicer's buttons in EMU (Excel 16.0.20625).
    pub const ROW_HEIGHT: u32 = 257_175;

    /// Whether `tables` has the column that it filters. A slicer of PivotTables stays without them.
    pub fn filters(&self, tables: &[crate::Table]) -> bool {
        self.pivot.is_some() || tables.iter().any(|table| table.id == self.table && table.column_ids.contains(&self.column))
    }
}

/// A colour as the drawing part states it: `RRGGBB` or a scheme colour's name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShapeColour {
    Rgb(u32),
    Scheme(String),
    /// A colour with the modifiers its element carries (`a:lumMod`, `a:lumOff`, `a:tint`, `a:shade`,
    /// `a:alpha`, `a:satMod`, ...), each by local name with its `val` (100000ths of a percent; `hue`
    /// ones in 60000ths of a degree), in file order. The base is an `Rgb` or a `Scheme` (dc-zjsg.2).
    Modified(Box<ShapeColour>, Vec<(String, i64)>),
}

/// A fill: what `a:noFill` or `a:solidFill` of the shape's properties say, `None` meaning the
/// shape's style decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShapeFill {
    #[default]
    Style,
    None,
    Solid(ShapeColour),
    /// `a:gradFill` (dc-zjsg.2).
    Gradient(ShapeGradient),
    /// `a:pattFill` (dc-zjsg.2): a preset 8 by 8 pattern in its foreground and background colours.
    Pattern(ShapePattern),
    /// `a:blipFill` with an image (dc-zjsg.9): its `a:blip r:embed`; the image itself is the shape's `media`.
    Picture(String),
    /// A picture or group fill: kept in the source, not held here.
    Other,
}

/// `a:pattFill`: the preset (`pct50`, `ltHorz`, `smCheck`, ...) and its colours (`a:fgClr`, `a:bgClr`);
/// a colour the file leaves out is `None` (black foreground, white background).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapePattern {
    pub preset: String,
    pub foreground: Option<ShapeColour>,
    pub background: Option<ShapeColour>,
}

/// One reference of a shape's style (`xdr:style` `a:lnRef`, `a:fillRef`, `a:effectRef`): the index into
/// the theme's style list (0 is none) and the colour that takes the list's placeholder colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeStyleRef {
    pub index: i64,
    pub colour: Option<ShapeColour>,
}

/// `xdr:style`: what a shape draws with where its own properties say nothing (dc-zjsg.2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeStyle {
    pub line: ShapeStyleRef,
    pub fill: ShapeStyleRef,
    pub effect: ShapeStyleRef,
    /// `a:fontRef`'s colour: the text's colour where a run says none.
    pub font: Option<ShapeColour>,
}

/// A point of a custom geometry path: each coordinate a number or a guide's name, as the file states it.
pub type GeometryPoint = (String, String);

/// One command of a custom geometry path (`a:moveTo`, `a:lnTo`, `a:arcTo`, `a:quadBezTo`, `a:cubicBezTo`,
/// `a:close`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum GeometryCommand {
    Move(GeometryPoint),
    Line(GeometryPoint),
    /// `wR`, `hR`, `stAng`, `swAng`.
    Arc([String; 4]),
    Quad([GeometryPoint; 2]),
    Cubic([GeometryPoint; 3]),
    Close,
}

/// One `a:path` of a custom geometry: its own coordinate space (`w`, `h`; the shape's when absent),
/// whether it is filled (`fill`: `norm`, `none`, `lighten`, `lightenLess`, `darken`, `darkenLess`) and
/// stroked, and its commands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct GeometryPath {
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fill: Option<String>,
    pub stroke: bool,
    pub commands: Vec<GeometryCommand>,
}

/// `a:custGeom` (dc-zjsg.2): its adjust values and guides (name, formula) in file order, its text
/// rectangle (`l`, `t`, `r`, `b` as numbers or guide names) and its paths.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CustomGeometry {
    pub adjust: Vec<(String, String)>,
    pub guides: Vec<(String, String)>,
    pub text_rect: Option<[String; 4]>,
    pub paths: Vec<GeometryPath>,
    /// `a:cxnLst`: each connection site's position (`a:pos x y`, numbers or guide names), in order.
    pub sites: Vec<(String, String)>,
}

/// A gradient fill: `a:gsLst` stops with either a linear direction (`a:lin`) or a path (`a:path`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeGradient {
    /// Each `a:gs`: its `pos` in thousandths of a percent (0 to 100000) and its colour.
    pub stops: Vec<(i64, ShapeColour)>,
    /// `a:lin ang`, in 60,000ths of a degree clockwise from left-to-right; `None` without `a:lin`.
    pub angle: Option<i64>,
    /// `a:lin scaled`: the angle is scaled by the shape's aspect ratio.
    pub scaled: bool,
    /// `a:path path`: `circle`, `rect` or `shape`.
    pub path: Option<String>,
    /// `a:fillToRect` `l`, `t`, `r`, `b` in thousandths of a percent (the path gradient's focus).
    pub focus: Option<[i64; 4]>,
}

/// One end of a line (`a:headEnd`, `a:tailEnd`): the arrowhead's type and its `w` and `len` sizes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LineEnd {
    /// `none`, `triangle`, `stealth`, `diamond`, `oval` or `arrow`.
    pub kind: String,
    /// `sm`, `med` or `lg`; `None` is `med`.
    pub width: Option<String>,
    pub length: Option<String>,
}

/// An outline (`a:ln`): `None` for a field means the style decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeLine {
    /// `w`, in EMU.
    pub weight: Option<i64>,
    /// `a:noFill` under `a:ln`.
    pub hidden: bool,
    pub colour: Option<ShapeColour>,
    /// `a:prstDash val`.
    pub dash: Option<String>,
    /// `a:headEnd`: the arrowhead at the line's start.
    pub head: Option<LineEnd>,
    /// `a:tailEnd`: the arrowhead at the line's end.
    pub tail: Option<LineEnd>,
}

/// An outer shadow (`a:effectLst` `a:outerShdw`): drawn as a second pass beneath the shape (dc-zjsg.2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShapeShadow {
    /// `blurRad`, in EMU.
    pub blur: i64,
    /// `dist`, in EMU.
    pub distance: i64,
    /// `dir`, in 60,000ths of a degree clockwise from the right.
    pub direction: i64,
    /// `sx`, `sy`: the shadow's scale in 100000ths of a percent (100000 when absent).
    pub scale: (i64, i64),
    /// `algn`: the point the scale is about (`b` when absent): `tl`, `t`, `tr`, `l`, `ctr`, `r`, `bl`, `b`, `br`.
    pub align: Option<String>,
    /// `rotWithShape` (true when absent): the shadow's direction turns with the shape.
    pub rotate_with_shape: bool,
    pub colour: ShapeColour,
}

/// A glow around a shape (`a:glow`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShapeGlow {
    /// `rad` in EMU.
    pub radius: i64,
    pub colour: ShapeColour,
}

/// The mirror image under a shape (`a:reflection`), as Excel makes one: straight below, turned over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeReflection {
    /// `blurRad` in EMU.
    pub blur: i64,
    /// `stA` and `endA`: how opaque it is at the shape and at its end, in 100000ths.
    pub start: i64,
    pub end: i64,
    /// `endPos`: the part of the shape's height it shows, in 100000ths.
    pub size: i64,
    /// `dist` in EMU.
    pub distance: i64,
}

/// What `a:effectLst` of the shape's own properties holds beside its shadow.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeEffects {
    /// The list is there, so the shape has no effect from its style.
    pub own: bool,
    pub glow: Option<ShapeGlow>,
    /// `a:softEdge rad` in EMU.
    pub soft_edge: Option<i64>,
    pub reflection: Option<ShapeReflection>,
}

/// The fills and shadows of a theme's format scheme (`a:fmtScheme`), which a shape's [`ShapeStyle`] names by number. The
/// color of the reference takes the place of [`ShapeColour::Scheme`] `phClr`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ThemeFormats {
    /// `a:fillStyleLst`, for 1 on.
    pub fills: Vec<ShapeFill>,
    /// `a:bgFillStyleLst`, for 1001 on.
    pub backgrounds: Vec<ShapeFill>,
    /// `a:effectStyleLst`: the outer shadow of each, for 1 on.
    pub shadows: Vec<Option<ShapeShadow>>,
}

impl ShapeColour {
    /// This color of a theme's format with `colour` in the place of `phClr`.
    pub fn placed(&self, colour: &ShapeColour) -> ShapeColour {
        match self {
            ShapeColour::Scheme(name) if name == "phClr" => colour.clone(),
            ShapeColour::Modified(base, modifiers) => match base.placed(colour) {
                ShapeColour::Modified(base, mut first) => {
                    first.extend(modifiers.iter().cloned());
                    ShapeColour::Modified(base, first)
                }
                base => ShapeColour::Modified(Box::new(base), modifiers.clone()),
            },
            other => other.clone(),
        }
    }
}

impl ThemeFormats {
    /// The fill that `reference` names, when it is more than the reference's color.
    pub fn fill(&self, reference: &ShapeStyleRef) -> Option<ShapeFill> {
        let list = if reference.index > 1000 { &self.backgrounds } else { &self.fills };
        let held = list.get(usize::try_from(reference.index % 1000).ok()?.checked_sub(1)?)?;
        let colour = reference.colour.as_ref()?;
        Some(match held {
            ShapeFill::Solid(ShapeColour::Scheme(name)) if name == "phClr" => return None,
            ShapeFill::Solid(held) => ShapeFill::Solid(held.placed(colour)),
            ShapeFill::Gradient(held) => {
                let mut held = held.clone();
                for (_, stop) in &mut held.stops {
                    *stop = stop.placed(colour);
                }
                ShapeFill::Gradient(held)
            }
            _ => return None,
        })
    }

    /// The shape with the fill and the shadow that its style takes from here.
    pub fn dress(&self, shape: &mut Shape) {
        let Some(style) = &shape.style else { return };
        if shape.fill == ShapeFill::Style && shape.kind == ShapeKind::Shape && let Some(fill) = self.fill(&style.fill) {
            shape.fill = fill;
        }
        if style.line.index == 0 && shape.line.colour.is_none() && shape.kind == ShapeKind::Shape {
            shape.line.hidden = true;
        }
        if !shape.effects.own
            && shape.shadow.is_none()
            && let Some(place) = usize::try_from(style.effect.index).ok().and_then(|index| index.checked_sub(1))
            && let (Some(Some(shadow)), Some(colour)) = (self.shadows.get(place), &style.effect.colour)
        {
            shape.shadow = Some(ShapeShadow { colour: shadow.colour.placed(colour), ..shadow.clone() });
        }
    }
}

/// A picture's media part: the bytes as stored (empty when the part is larger than the reader keeps;
/// `size` is its stored size either way).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PictureMedia {
    /// The part name in the package (`xl/media/image1.png`); empty for a picture made in the session.
    pub part: String,
    /// The part's content type (`image/png`).
    pub content_type: String,
    pub size: u64,
    pub bytes: std::sync::Arc<[u8]>,
}

/// A picture's image (`a:blip r:embed`, with the SVG of an `asvg:svgBlip` beside it) and its crop, as the file
/// states them (dc-zjsg.3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapePicture {
    /// The blip's own image: PNG, JPEG, GIF, BMP, EMF, WMF, ...
    pub image: Option<PictureMedia>,
    /// The SVG Excel writes beside a PNG fallback.
    pub svg: Option<PictureMedia>,
    /// `a:srcRect` `l`, `t`, `r`, `b` in thousandths of a percent (negative extends the image).
    pub crop: [i64; 4],
    /// The file a linked picture shows (`a:blip r:link`), as its external relationship names it.
    pub link: Option<String>,
}

/// What gives way when the text and its shape differ in size. (dc-3zb90)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShapeFit {
    /// Neither: text that is too large runs out of the shape or is cut off.
    #[default]
    None,
    /// The shape.
    Shape,
    /// The text.
    Text,
}

/// A text body's properties as the drawing part states them (`a:bodyPr`, the paragraphs' `a:pPr algn`
/// and the first run's `a:rPr`): what a text box draws with (dc-zjsg.2). `None` is the style's value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeBody {
    /// `lIns`, `tIns`, `rIns`, `bIns`, in EMU.
    pub left_inset: Option<i64>,
    pub top_inset: Option<i64>,
    pub right_inset: Option<i64>,
    pub bottom_inset: Option<i64>,
    /// `anchor`: `t`, `ctr`, `b` (also `just`, `dist`).
    pub anchor: Option<String>,
    /// `anchorCtr`: the lines stand together in the middle between the sides, each aligned within their width.
    pub anchor_centre: bool,
    /// `wrap`: `square` or `none`.
    pub wrap: Option<String>,
    /// `vertOverflow` and `horzOverflow`: `clip`, `overflow`, or `ellipsis` for the first.
    pub vertical_overflow: Option<String>,
    pub horizontal_overflow: Option<String>,
    /// The shape has the size of its text (`a:spAutoFit`), or the text the size of the shape (`a:normAutofit`).
    pub fit: ShapeFit,
    /// Each paragraph's `algn` (`l`, `ctr`, `r`, `just`), in paragraph order.
    pub alignment: Vec<Option<String>>,
    /// The first run's `sz`, in hundredths of a point.
    pub size: Option<i64>,
    /// The first run's explicit Latin typeface.
    pub face: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub colour: Option<ShapeColour>,
    /// What else the first run states.
    pub look: RunLook,
    /// The text in parts with fonts of their own, for each paragraph. Empty when one font serves for all of it.
    pub runs: Vec<Vec<ShapeTextRun>>,
    /// The file has something in the text that is not kept here: a line break, a field, an effect of letters. Then `runs` is
    /// empty, and no part of the text can get a font of its own.
    pub other_parts: bool,
    /// The indents and distances of each paragraph; one that is not here has none of its own.
    pub paragraphs: Vec<ParagraphLook>,
    /// The first run's `a:noFill`: the text is there but not drawn.
    pub text_hidden: bool,
}

/// What a run of text states beside its typeface, size, weight, slant and color (`a:rPr`). `None` is the style's value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RunLook {
    /// The typefaces for East Asian and for complex scripts (`a:ea`, `a:cs`).
    pub east_asian: Option<String>,
    pub complex: Option<String>,
    /// The typeface for symbols (`a:sym`).
    pub symbol: Option<String>,
    /// An underline other than a single one (`dbl`, `wavy`, `words`).
    pub underline: Option<String>,
    /// `noStrike`, `sngStrike` or `dblStrike`.
    pub strike: Option<String>,
    /// `none`, `small` or `all`.
    pub caps: Option<String>,
    /// How far the letters stand above their line, in thousandths of a percent of their size.
    pub baseline: Option<i64>,
    /// More room between the letters, in hundredths of a point.
    pub spacing: Option<i64>,
    /// From which size on letters are kerned, in hundredths of a point.
    pub kerning: Option<i64>,
}

/// A distance in a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextSpace {
    /// Thousandths of a percent of a line.
    Lines(i64),
    /// Hundredths of a point.
    Points(i64),
}

/// What a paragraph states beside its alignment (`a:pPr`). `None` is the style's value. Lengths are in EMU.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParagraphLook {
    pub left: Option<i64>,
    pub right: Option<i64>,
    /// Of the first line, from the others.
    pub first: Option<i64>,
    /// The level of a list, from 0.
    pub level: Option<i64>,
    /// From one line to the next.
    pub within: Option<TextSpace>,
    pub before: Option<TextSpace>,
    pub after: Option<TextSpace>,
    /// `fontAlgn`: `auto`, `t`, `ctr`, `base` or `b`.
    pub on_line: Option<String>,
    pub right_to_left: Option<bool>,
    pub hanging: Option<bool>,
}

/// A part of a shape's text with a font of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeTextRun {
    pub text: String,
    /// The typeface for Latin letters. One of the theme's is `+mn-lt` or `+mj-lt`.
    pub face: Option<String>,
    /// Hundredths of a point.
    pub size: i64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub colour: Option<ShapeColour>,
    pub look: RunLook,
}

impl ShapeTextRun {
    pub fn same_style_as(&self, other: &Self) -> bool {
        self.face == other.face && self.size == other.size && self.bold == other.bold && self.italic == other.italic
            && self.underline == other.underline && self.colour == other.colour && self.look == other.look
    }
}

/// Whether a file can name this typeface.
fn is_face(face: &str) -> bool {
    !face.is_empty() && !face.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
}

/// The size of a shape's text that states none, in hundredths of a point.
pub const DEFAULT_TEXT_SIZE: i64 = 1100;

impl ShapeBody {
    /// A run of `text` in the one font of the whole text.
    pub fn run_of(&self, text: &str) -> ShapeTextRun {
        ShapeTextRun {
            text: text.to_owned(), face: self.face.clone(), size: self.size.unwrap_or(DEFAULT_TEXT_SIZE), bold: self.bold,
            italic: self.italic, underline: self.underline, colour: self.colour.clone(), look: self.look.clone(),
        }
    }

    /// Give the text the font of `run`.
    pub fn take_font(&mut self, run: &ShapeTextRun) {
        self.face = run.face.clone();
        if self.size.is_some() || run.size != DEFAULT_TEXT_SIZE {
            self.size = Some(run.size);
        }
        (self.bold, self.italic, self.underline) = (run.bold, run.italic, run.underline);
        (self.colour, self.look) = (run.colour.clone(), run.look.clone());
    }

    /// The text of `paragraphs` in its runs, one for a paragraph where one font serves for all.
    pub fn all_runs(&self, paragraphs: &[String]) -> Vec<Vec<ShapeTextRun>> {
        match self.rich_runs_for(paragraphs) {
            Some(runs) => runs.to_vec(),
            None => paragraphs.iter().map(|text| if text.is_empty() { Vec::new() } else { vec![self.run_of(text)] }).collect(),
        }
    }

    /// Take `runs` as the text's: the first gives the font of the whole, and they are kept apart only where they differ.
    pub fn set_runs(&mut self, mut runs: Vec<Vec<ShapeTextRun>>) {
        for paragraph in &mut runs {
            paragraph.retain(|run| !run.text.is_empty());
            paragraph.dedup_by(|next, run| {
                let same = next.same_style_as(run);
                if same {
                    run.text.push_str(&next.text);
                }
                same
            });
        }
        let Some(first) = runs.iter().flatten().next().cloned() else { return };
        self.take_font(&first);
        self.runs = if runs.iter().flatten().any(|run| !run.same_style_as(&first)) { runs } else { Vec::new() };
    }

    /// Runs remain usable only while the paragraph and its first-run properties still match.
    pub fn rich_runs_for(&self, paragraphs: &[String]) -> Option<&[Vec<ShapeTextRun>]> {
        let first = self.runs.iter().flatten().next()?;
        if !self.runs.iter().flatten().any(|run| !run.same_style_as(first))
            || self.runs.iter().flatten().any(|run| !(100..=400_000).contains(&run.size))
            || self.runs.iter().flatten().any(|run| run.face.as_deref().is_some_and(|face| !is_face(face)))
            || paragraphs.len() != self.runs.len() || self.size.unwrap_or(DEFAULT_TEXT_SIZE) != first.size || self.face != first.face
            || self.bold != first.bold || self.italic != first.italic || self.underline != first.underline || self.colour != first.colour
            || self.look != first.look
            || self.runs.iter().zip(paragraphs).any(|(runs, text)| runs.iter().map(|run| run.text.as_str()).collect::<String>() != *text)
        { return None; }
        Some(&self.runs)
    }
}

/// An equation in the text of a shape (`a14:m`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShapeEquation {
    /// The paragraph it stands in, and after how many bytes of that paragraph's text.
    pub paragraph: usize,
    pub at: usize,
    /// Its `m:oMathPara` (a line of its own) or `m:oMath` (among the words).
    pub markup: DrawingNode,
    /// The equation as a line of text (`𝑎^2+1`), as Excel writes it for programs that don't read equations.
    pub linear: String,
    /// The size (hundredths of a point) and the color that it states first.
    pub size: Option<i64>,
    pub colour: Option<ShapeColour>,
}

/// An element of a part the drawing reader keeps as a tree (an equation's OMML, dc-zjsg.9): its local name, its
/// attributes (a namespaced one as `m:val`, `r:id`), its text and its children.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DrawingNode {
    pub local: String,
    pub attributes: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<DrawingNode>,
}

impl Shape {
    /// The cells whose texts the object and those in it show.
    pub fn text_links_mut(&mut self) -> Vec<&mut String> {
        let children = self.children.iter_mut().flat_map(Shape::text_links_mut);
        self.text_link.iter_mut().chain(children).collect()
    }

    /// Those of them that name their cells where they are now: all of an object made since the file was opened.
    pub fn current_text_links_mut(&mut self) -> Vec<&mut String> {
        if self.made {
            return self.text_links_mut();
        }
        let own = self.text_link.iter_mut().filter(|_| self.text_link_now);
        own.chain(self.children.iter_mut().flat_map(Shape::current_text_links_mut)).collect()
    }

    /// Whether the shape or one in the group takes a fill or a shadow from the theme by a number above the plain first.
    pub fn is_styled(&self) -> bool {
        self.style.as_ref().is_some_and(|style| style.fill.index > 1 || style.effect.index > 0)
            || self.children.iter().any(Shape::is_styled)
    }

    /// Whether the text of the object, or of one in it, holds an equation.
    pub fn holds_equation(&self) -> bool {
        !self.equations.is_empty() || self.children.iter().any(Self::holds_equation)
    }

    /// Whether the object, or one in it, shows the text of a cell.
    pub fn shows_a_cell(&self) -> bool {
        self.text_link.is_some() || self.children.iter().any(Self::shows_a_cell)
    }
}

impl DrawingNode {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
    pub fn child(&self, local: &str) -> Option<&DrawingNode> {
        self.children.iter().find(|c| c.local == local)
    }
}

/// One end of a connector: the shape it is glued to and the connection site on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShapeConnection {
    /// The glued shape's `cNvPr id`.
    pub shape: u32,
    pub site: u32,
}

/// The workbook that a macro assignment names, as it is written, and the macro with its arguments. An exclamation mark in an
/// argument separates nothing: `Book1!'Mark "Go!"'`, `'Sales 2026.xlsm'!Mark`.
pub fn split_macro(name: &str) -> (Option<&str>, &str) {
    let mark = match name.strip_prefix('\'') {
        Some(rest) => {
            // The workbook's name in quotes, in which a quote is written twice.
            let mut signs = rest.char_indices().peekable();
            loop {
                match signs.next() {
                    Some((_, '\'')) if signs.peek().is_some_and(|(_, next)| *next == '\'') => drop(signs.next()),
                    Some((at, '\'')) => break Some(at + 2).filter(|at| name[*at..].starts_with('!')),
                    Some(_) => {}
                    None => break None,
                }
            }
        }
        None => name[..name.find(['\'', '"']).unwrap_or(name.len())].rfind('!'),
    };
    mark.map_or((None, name), |mark| (Some(&name[..mark]), &name[mark + 1..]))
}

/// A macro assignment as a file states it: a name alone is a macro of the workbook itself, `[0]!Name`.
pub fn file_macro(name: &str) -> std::borrow::Cow<'_, str> {
    match name.is_empty() || split_macro(name).0.is_some() {
        true => name.into(),
        false => format!("[0]!{name}").into(),
    }
}

/// Where a click on an object leads: a file or a page, a place in it or in this workbook, and the text shown over it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShapeLink {
    /// A file or a page; `None` for a place in this workbook.
    pub address: Option<String>,
    /// The place, as `Sheet2!A1` or a name.
    pub location: Option<String>,
    /// `a:hlinkClick tooltip`.
    pub tip: Option<String>,
}

impl ShapeLink {
    /// The link of a relationship's target, whose place stands behind a `#`.
    pub fn of_target(target: &str, tip: Option<String>) -> Self {
        let part = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
        let (address, location) = target.split_once('#').unwrap_or((target, ""));
        Self { address: part(address), location: part(location), tip }
    }

    /// The target the file states.
    pub fn target(&self) -> String {
        let place = self.location.as_ref().map_or(String::new(), |place| format!("#{place}"));
        format!("{}{place}", self.address.as_deref().unwrap_or_default())
    }
}

/// One drawing object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shape {
    /// `cNvPr id`, unique in the drawing part.
    pub id: u32,
    /// `cNvPr name`, e.g. `Rectangle 1`.
    pub name: String,
    /// The alternative text, `cNvPr descr`.
    pub description: Option<String>,
    /// `cNvPr title`.
    pub title: Option<String>,
    /// Only decoration: a screen reader passes it over (`adec:decorative` of `cNvPr`).
    pub decorative: bool,
    /// `bwMode` of the object's properties: how it looks in black and white.
    pub black_white: Option<String>,
    /// `noChangeAspect` of the object's locks: sizing one side sizes the other. (dc-3zb90)
    pub lock_aspect: bool,
    /// The saved DrawingML macro assignment, if any.
    pub macro_name: Option<String>,
    /// `cNvPr a:hlinkClick`: where a click leads. (dc-3zb90)
    pub link: Option<ShapeLink>,
    pub kind: ShapeKind,
    /// The anchor of a top-level object. A group's children carry their group's anchor.
    pub anchor: ChartAnchor,
    /// The anchor's `editAs`: `twoCell`, `oneCell` or `absolute`; `None` when the file omits it.
    pub edit_as: Option<String>,
    /// `cNvPr hidden`.
    pub hidden: bool,
    /// The anchor's `xdr:clientData fPrintsWithSheet` (true when absent): printed with the sheet.
    pub prints: bool,
    /// `fLocksWithSheet` beside it (true when absent): the sheet's protection covers the object.
    pub locked: bool,
    /// `xdr:sp fLocksText` (true when absent): the protection covers its text.
    pub locks_text: bool,
    /// `a:prstGeom prst`, e.g. `rect`, `line`, `straightConnector1`; `None` for custom geometry.
    pub geometry: Option<String>,
    /// `a:xfrm`: offset and extent in EMU (inside a group: in the group's child space).
    pub offset: (i64, i64),
    pub extent: (i64, i64),
    /// `a:xfrm rot`, in 60,000ths of a degree.
    pub rotation: i64,
    /// A group's child space (`a:chOff`, `a:chExt`): what its children's offsets are given in.
    pub child_offset: (i64, i64),
    pub child_extent: (i64, i64),
    /// `a:custGeom`: a geometry drawn from its own paths (`geometry` is then `None`).
    pub custom_geometry: Option<CustomGeometry>,
    /// `xdr:style`: the theme references for what the shape's own properties leave out.
    pub style: Option<ShapeStyle>,
    /// `a:prstGeom a:avLst a:gd`: the preset's adjust values by name (`adj`, `adj1`, ...), from `fmla="val N"`.
    pub adjust: Vec<(String, i64)>,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub fill: ShapeFill,
    pub line: ShapeLine,
    /// `a:effectLst` `a:outerShdw` of the shape's properties.
    pub shadow: Option<ShapeShadow>,
    /// The other effects of that list.
    pub effects: ShapeEffects,
    /// The text body's paragraphs, each the concatenation of its runs; `None` without a body.
    pub text: Option<Vec<String>>,
    /// The cell whose text the shape shows in place of its own (`xdr:sp textlink`), as `Sheet1!$A$1`. (dc-3zb90)
    pub text_link: Option<String>,
    /// [`Self::text_link`] was given since the file was opened: it names the cell where that is now, also for an object
    /// of the file, whose other references keep to the rows and columns of the file.
    pub text_link_now: bool,
    /// The text body's properties (empty without a body).
    pub body: ShapeBody,
    /// A picture's `a:blip r:embed`.
    pub picture: Option<String>,
    /// The `r:embed` of the picture's `asvg:svgBlip`.
    pub picture_svg: Option<String>,
    /// The picture's media and crop (read from a file, or made for a new picture).
    pub media: Option<ShapePicture>,
    /// A connector's ends (`a:stCxn`, `a:endCxn`).
    pub begin: Option<ShapeConnection>,
    pub end: Option<ShapeConnection>,
    /// A group's children, in drawing order.
    pub children: Vec<Shape>,
    /// An object DNA Calc keeps as stored and draws from what Excel stores beside it (dc-zjsg.9): `ink` (its fallback picture), `SmartArt` (the drawing Excel caches) or `OLE object`
    /// (its picture). `None` for an ordinary object.
    pub kept: Option<String>,
    /// The class of the ActiveX control that an add-in put here while the program runs (`OLEObjects.Add`). The program shows
    /// the control's own window over the object's place, and a save leaves the object out.
    pub control: Option<String>,
    /// The equations in the text, in its order. [`Self::text`] is without them.
    pub equations: Vec<ShapeEquation>,
    /// What a [`ShapeKind::Slicer`] shows.
    pub slicer: Option<Box<Slicer>>,
    /// The relationship id of the part a kept object is drawn from (a SmartArt frame's data part, `r:dm`).
    pub source_part: Option<String>,
    /// The language (`a:rPr lang`) of the text runs a shape this session made writes: Excel writes the
    /// machine's install/regional language on every run (dc-piw0.10 Q15); `None` writes `en-US`.
    pub lang: Option<String>,
    /// The stored object (`cNvPr id`) a copy the session made was taken from (dc-zjsg.4): the save writes the copy from
    /// that object's element, with the copy's identity, name and place.
    pub copy_of: Option<u32>,
    /// Where the object that [`Self::copy_of`] names is stored, when that is not the drawing of this sheet.
    pub copy_from: Option<DrawingSource>,
    /// The object was made since the file was opened: its anchor is that of the sheet as it is now (a row or column
    /// edit moves it in the model), while an object of the file keeps the anchor the file states.
    pub made: bool,
}

impl Shape {
    /// A new object with everything left to the style.
    pub fn new(id: u32, name: String, kind: ShapeKind, anchor: ChartAnchor) -> Self {
        Shape {
            id,
            name,
            description: None,
            title: None,
            decorative: false,
            black_white: None,
            lock_aspect: false,
            macro_name: None,
            link: None,
            kind,
            anchor,
            edit_as: None,
            hidden: false,
            prints: true,
            locked: true,
            locks_text: true,
            geometry: None,
            custom_geometry: None,
            style: None,
            offset: (0, 0),
            extent: (0, 0),
            rotation: 0,
            child_offset: (0, 0),
            child_extent: (0, 0),
            adjust: Vec::new(),
            flip_horizontal: false,
            flip_vertical: false,
            fill: ShapeFill::Style,
            line: ShapeLine::default(),
            shadow: None,
            effects: ShapeEffects::default(),
            text: None,
            text_link: None,
            text_link_now: false,
            body: ShapeBody::default(),
            picture: None,
            picture_svg: None,
            media: None,
            begin: None,
            end: None,
            children: Vec::new(),
            kept: None,
            control: None,
            equations: Vec::new(),
            slicer: None,
            source_part: None,
            lang: None,
            copy_of: None,
            copy_from: None,
            made: false,
        }
    }
}

/// One object of a sheet's drawing, by what tells it from the others.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DrawnObject {
    /// A chart, by its part.
    Chart(String),
    /// A shape or picture, by its identity.
    Shape(u32),
    /// A Forms control, by its identity.
    Control(u32),
}

/// A legacy form control (dc-zjsg.8): the worksheet's `control` with its `controlPr` anchor and its ctrlProp part's
/// `formControlPr`, as the file states them; the caption is the text of the hidden drawing shape Excel writes beside
/// it. Kept in the package as stored.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FormControl {
    /// `shapeId`.
    pub id: u32,
    pub name: String,
    pub anchor: ChartAnchor,
    /// How it follows its cells, as `Shape::edit_as`: moved and sized with them (`None`), moved only (`oneCell`), or neither
    /// (`absolute`). A file says it with `moveWithCells` and `sizeWithCells`.
    pub edit_as: Option<String>,
    /// `objectType`: `Button`, `CheckBox`, `Radio`, `List`, `Drop`, `Scroll`, `Spin`, `GBox`, `Label`, `EditBox`, `Dialog`.
    pub kind: String,
    pub caption: Option<String>,
    /// Whether this control is hidden in the worksheet drawing.
    pub hidden: bool,
    /// `checked`: `Checked`, `Mixed` or `Unchecked` (absent).
    pub checked: Option<String>,
    /// `fmlaLink`: the linked cell, as the file writes it (`$B$2`).
    pub link: Option<String>,
    /// `fmlaRange`: the input range of a list or combo box.
    pub range: Option<String>,
    pub value: Option<i64>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub increment: Option<i64>,
    pub page: Option<i64>,
    /// `sel`: the selected item of a list or combo box, from 1.
    pub selected: Option<i64>,
    pub drop_lines: Option<i64>,
    /// `horiz`: a horizontal scroll bar.
    pub horizontal: bool,
    /// `noThreeD`: drawn flat.
    pub flat: bool,
    /// The `controlPr macro` a button runs.
    pub macro_name: Option<String>,
    /// `controlPr print` (true when absent): printed with the sheet.
    pub prints: bool,
    /// `controlPr locked` (true when absent): it can't be used while the sheet is protected.
    pub locked: bool,
    /// `controlPr disabled`: it can't be used.
    pub disabled: bool,
    /// `controlPr altText`: what a screen reader says of it.
    pub description: Option<String>,
    /// The legacy drawing's `o:lock aspectratio`: one side changes with the other.
    pub lock_aspect: bool,
    /// How the caption is written.
    pub look: ControlLook,
    /// What a list or combo box shows and how much of it can be chosen.
    pub list: ControlList,
}

/// The items a list or combo box holds itself, and the choice of several.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ControlList {
    /// `itemLst`: the items of a control without an input range.
    pub items: Vec<String>,
    /// `seltype` where more than one item can be chosen: `multi` or `extended`.
    pub choice: Option<String>,
    /// `multiSel`: the items chosen in such a list, from 1.
    pub chosen: Vec<u32>,
}

/// The font and place of a form control's caption. Only a button's caption has a font of its own; the other controls
/// draw theirs in the system's font.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ControlLook {
    pub font: Option<ControlFont>,
    /// `textHAlign`: `left`, `center`, `right`, `justify` or `distributed`.
    pub across: Option<String>,
    /// `textVAlign`: `top`, `center`, `bottom`, `justify` or `distributed`.
    pub down: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ControlFont {
    pub face: String,
    /// Hundredths of a point.
    pub size: i64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// `0xRRGGBB`.
    pub colour: u32,
}

/// A sheet's drawing objects and how many the reading left alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SheetShapes {
    pub shapes: Vec<Shape>,
    /// Anchors holding objects this model does not hold (kept in the package as stored).
    pub unread: usize,
    /// The same anchors by what they hold: the object's element (`graphicFrame` with the kind of
    /// its data, `AlternateContent`, `contentPart`, a `sp` or `pic` too malformed to read, ...).
    pub unread_by: std::collections::BTreeMap<String, usize>,
    /// The sheet's legacy form controls (dc-zjsg.8).
    pub controls: Vec<FormControl>,
    /// The `cNvPr id` and `name` of each anchor's object, charts included, from the bottom of the drawing to its top.
    pub layers: Vec<(u32, String)>,
}

#[cfg(test)]
mod tests {
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_mark_in_an_argument_names_no_workbook() {
        for (name, book, own) in [
            ("Mark", None, "Mark"),
            ("[0]!Mark", Some("[0]"), "Mark"),
            ("Book1.xlsm!'Mark \"Go!\"'", Some("Book1.xlsm"), "'Mark \"Go!\"'"),
            ("'Sales ''26.xlsm'!'Mark \"!\"'", Some("'Sales ''26.xlsm'"), "'Mark \"!\"'"),
            ("'Mark \"!\"'", None, "'Mark \"!\"'"),
        ] {
            assert_eq!(super::split_macro(name), (book, own), "{name}");
        }
        assert_eq!(super::file_macro("'Mark \"!\"'"), "[0]!'Mark \"!\"'");
    }
}
