//! Text placement in the worksheet. Keep the unabridged text in the workbook projection.
use super::{css_text::CssText, merged};
use calc_skin::grid::{Area, Key};
use calc_skin::{CellAlignment, CellFace, HorizontalAlignment as H, Provenance, RawValue, UnderlineStyle, VerticalAlignment as V, WorkbookCell};
use dna_formula_ui::formula_field::caret_at_pointer;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use std::collections::BTreeMap;

pub(super) fn horizontal(format: H, value: Option<&RawValue>) -> H {
    match (format, value) {
        (H::General, Some(RawValue::Number { .. })) => H::Right,
        (H::General, Some(RawValue::Logical(_) | RawValue::Error(_))) => H::Center,
        (H::General, _) => H::Left,
        _ => format,
    }
}

pub(super) fn horizontal_class(format: H) -> &'static str {
    match format {
        H::Left | H::General => "dna-align-left ",
        H::Center => "dna-align-center ",
        H::Right => "dna-align-right ",
        H::Fill => "dna-align-fill ",
        H::Justify => "dna-align-justify ",
        H::CenterAcrossSelection => "dna-align-across ",
        H::Distributed => "dna-align-distributed ",
    }
}

pub(super) fn vertical_class(format: V) -> &'static str {
    match format {
        V::Top => "dna-valign-top ",
        V::Center => "dna-valign-center ",
        V::Bottom => "dna-valign-bottom ",
        V::Justify => "dna-valign-justify ",
        V::Distributed => "dna-valign-distributed ",
    }
}

/// Extra width for Center Across Selection. Stay within one visible pane or
/// printed region. A merge, a formula returning empty text or a different
/// alignment ends the run even when the next cell looks blank.
pub(super) fn across_width(
    key: Key,
    columns: &[(u32, usize)],
    cells: &BTreeMap<Key, &WorkbookCell>,
    slots: &BTreeMap<(u32, u32), merged::Slot>,
    width: impl Fn(u32) -> f64,
) -> f64 {
    let Ok(start) = columns.binary_search_by_key(&key.3, |&(col, _)| col) else {
        return 0.;
    };
    let segment = columns[start].1;
    columns[start + 1..]
        .iter()
        .copied()
        .take_while(|&(col, part)| {
            part == segment
                && !slots.contains_key(&(key.2, col))
                && cells
                    .get(&Key(key.0, key.1, key.2, col))
                    .is_some_and(|next| {
                        next.alignment.horizontal == H::CenterAcrossSelection
                            && next.input.is_empty()
                            && matches!(next.shown.value, RawValue::Blank)
                    })
        })
        .map(|(col, _)| width(col))
        .sum()
}

/// Leave the individual cells available for selection. Fit the number
/// inside the extended span so the browser measures the entire run.
pub(super) fn across_text(
    text: String,
    pieces: Option<AnyView>,
    number: Option<NumberFit>,
    extra: f64,
    stale: bool,
    strike: Option<&'static str>,
) -> AnyView {
    let ink = if let Some(pieces) = pieces {
        pieces
    } else if number.is_some() {
        crate::fitting::fitted(text, number, false, false, false, None)
    } else {
        text.into_any()
    };
    view! {
        <span class="dna-across-text" class:dna-stale-text=stale
            style:width=format!("calc(100% + {extra}px)")
            style:text-decoration-line=strike>{ink}</span>
    }
    .into_any()
}

/// The width of `steps` of indent: Excel's step is nine pixels at 100% (16.0.20625, 96 DPI).
pub(super) fn indent(steps: u16, scale: f64) -> Option<String> {
    (steps > 0).then(|| format!("{}px", 9. * f64::from(steps) * scale))
}

/// The size of the cell's font in points.
pub(super) fn points(cell: &WorkbookCell, normal: Option<&CellFace>) -> f64 {
    cell.face
        .as_deref()
        .or(normal)
        .map_or(11., |face| face.size)
}

/// The indent, and room for a conditional format's icon when the text would start under it.
pub(super) fn beside_icon(
    cell: Option<&WorkbookCell>,
    horizontal: H,
    indent: Option<String>,
    normal: Option<&CellFace>,
    scale: f64,
) -> Option<String> {
    let room = (horizontal == H::Left).then(|| icon_room(cell, normal, scale)).filter(|room| *room > 0.)
        .map(|room| format!("{room}px"));
    match (indent, room) {
        (Some(indent), Some(room)) => Some(format!("calc({indent} + {room})")),
        (indent, room) => room.or(indent),
    }
}

/// What a conditional format's icon and a PivotTable's button take of the width of a cell that also shows its value.
pub(super) fn icon_room(cell: Option<&WorkbookCell>, normal: Option<&CellFace>, scale: f64) -> f64 {
    let Some((cell, mark)) = cell.filter(|cell| cell.draws_text()).and_then(|cell| Some((cell, cell.mark.as_ref()?))) else { return 0. };
    mark.icon.as_ref().map_or(0., |_| crate::cell_icons::room(points(cell, normal), scale))
        + mark.expander.map_or(0., |_| (f64::from(calc_skin::PivotExpander::room(cell.alignment.indent.into())) * scale).round())
}

/// The width a number cannot use because an icon stands there. Text at the left starts after it already.
pub(super) fn number_beside_icon(
    cell: Option<&WorkbookCell>, horizontal: H, normal: Option<&CellFace>, scale: f64,
) -> f64 {
    if horizontal == H::Left { 0. } else { icon_room(cell, normal, scale) }
}

/// The space that text wider than its cell takes beside it: over the empty cells on each side, up to the first
/// one with content, a merge or the edge of the pane.
#[derive(Debug, PartialEq)]
pub(super) struct Overflow {
    /// How far the text may reach past the cell's left and right edges.
    pub left: f64,
    pub right: f64,
    /// The gridlines the text runs over, as distances outward from the cell's left and right edges.
    pub left_lines: Vec<f64>,
    pub right_lines: Vec<f64>,
}

/// At least the width of `text`, so that text which fits is left alone. The shares are above those of the worksheet faces.
pub(super) fn widest(text: &str, em: f64) -> f64 {
    text.chars().map(|ch| match ch {
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.1,
        'A'..='Z' => 0.9,
        ' '..='~' => 0.7,
        _ => 1.2,
    }).sum::<f64>() * em
}

/// Text made of figures, which the worksheet draws with Excel's whole-pixel digits, as it draws numbers.
pub(super) fn figures(text: &str) -> bool {
    text.bytes().any(|b| b.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_digit() || " \u{a0}\u{202f}.,:/+-()%E".contains(c))
}

fn empty(cell: &WorkbookCell) -> bool {
    cell.input.is_empty() && matches!(cell.shown.value, RawValue::Blank)
}

/// A fill or a border of either cell beside a gridline is drawn over the text's own paper.
fn plain(cell: &WorkbookCell) -> bool {
    cell.display_fill().is_none() && cell.fill_art.is_none() && cell.borders.left.is_none() && cell.borders.right.is_none()
}

/// Where unwrapped text wider than its cell is drawn. `None` when the cell's own clip draws it right: the text
/// fits, or it is aligned left with no empty cell to its right. `beyond` is the width of the next cells over which it is
/// centered too. Numbers, logical values and errors never leave their cell.
#[allow(clippy::too_many_arguments)]
pub(super) fn overflow(
    key: Key,
    text: &str,
    align: H,
    merged: bool,
    em: f64,
    beyond: f64,
    columns: &[(u32, usize)],
    cells: &BTreeMap<Key, &WorkbookCell>,
    slots: &BTreeMap<(u32, u32), merged::Slot>,
    width: impl Fn(u32) -> f64,
) -> Option<Overflow> {
    if !matches!(align, H::Left | H::Center | H::Right) {
        return None;
    }
    let need = widest(text, em);
    if !merged && beyond == 0. && need <= width(key.3) - 9. {
        return None;
    }
    let need = need + beyond;
    let mut room = Overflow { left: 0., right: 0., left_lines: Vec::new(), right_lines: Vec::new() };
    let start = columns.binary_search_by_key(&key.3, |&(col, _)| col).ok().filter(|_| !merged);
    if let Some(start) = start {
        let segment = columns[start].1;
        let at = |col| cells.get(&Key(key.0, key.1, key.2, col)).copied();
        let empty = |col| !slots.contains_key(&(key.2, col)) && at(col).is_none_or(empty);
        let plain = |col| at(col).is_none_or(plain);
        let reach = |beside: &mut dyn Iterator<Item = (u32, usize)>| {
            let (mut extra, mut lines, mut last) = (0., Vec::new(), key.3);
            for (col, _) in beside.take_while(|&(col, part)| part == segment && empty(col)) {
                if extra >= need {
                    break;
                }
                if plain(last) && plain(col) {
                    lines.push(extra);
                }
                extra += width(col);
                last = col;
            }
            (extra, lines)
        };
        if align != H::Right {
            (room.right, room.right_lines) = reach(&mut columns[start + 1..].iter().copied());
        }
        if align != H::Left {
            (room.left, room.left_lines) = reach(&mut columns[..start].iter().rev().copied());
        }
    }
    (align != H::Left || room.right > 0.).then_some(room)
}

impl Overflow {
    /// Paper over the gridlines the text runs across, no wider than the text: Excel leaves them out under it, over the
    /// row's whole height.
    /// Positions are taken from the end of the text that the alignment holds in place.
    /// `beyond` is the width of the next cells over which the text is centered too.
    fn paper(&self, align: H, cell: f64, beyond: f64) -> Option<String> {
        let inset = "var(--dna-cell-pad, var(--dna-gap-1)) - var(--dna-cell-indent, 0px)";
        let position = |line: &f64, right: bool| match align {
            H::Left => format!("left calc({}px - {inset}) top", cell - 1. + line),
            H::Right => format!("right calc({}px - {inset}) top", cell - 1. + line),
            _ => format!("calc(50% {} {}px) top", if right { '+' } else { '-' }, line + (cell + if right { -beyond } else { beyond }) / 2.),
        };
        let lines: Vec<_> = self.right_lines.iter().map(|line| position(line, true))
            .chain(self.left_lines.iter().map(|line| position(line, false)))
            .map(|at| format!("linear-gradient(var(--dna-paper), var(--dna-paper)) {at} / 1px 100% no-repeat"))
            .collect();
        (!lines.is_empty()).then(|| lines.join(", "))
    }
}

/// The height in pixels of the font text is drawn in.
pub(super) fn em(face: Option<&CellFace>, scale: f64) -> f64 {
    face.map_or(15. * scale, |face| face.pixels(scale))
}

/// How much higher than its font needs a bottom-aligned line stands, for the lowest reaching face in its row. Excel
/// stands a row's bottom-aligned lines on one baseline, that of the Normal style's face at least.
pub(super) fn below(cell: &WorkbookCell, normal: Option<&CellFace>, scale: f64) -> Option<String> {
    if cell.alignment.vertical != V::Bottom {
        return None;
    }
    let descent = |face: Option<&CellFace>| face.map_or(0., |face| face.descent(scale));
    let own = descent(cell.face.as_deref().or(normal));
    let lift = descent(cell.row_face.as_deref()).max(descent(normal)) - own;
    (lift > 0.).then(|| format!("{lift}px"))
}

/// How many columns left of the drawn ones are read for text that reaches into them.
pub(super) const BESIDE: u32 = 32;

/// The nearest cell with content on each row of `cells`, where its text can leave the cell to the right. Text goes on over
/// what hidden columns hold.
pub(super) fn nearest(cells: &[WorkbookCell], width: impl Fn(u32) -> f64) -> BTreeMap<u32, WorkbookCell> {
    let mut rows = BTreeMap::<u32, &WorkbookCell>::new();
    for cell in cells.iter().filter(|cell| !empty(cell) && width(cell.at.3) > 0.) {
        let kept = rows.entry(cell.at.2).or_insert(cell);
        if kept.at.3 < cell.at.3 {
            *kept = cell;
        }
    }
    rows.into_iter().filter(|(_, cell)| leaves(cell)).map(|(row, cell)| (row, cell.clone())).collect()
}

fn leaves(cell: &WorkbookCell) -> bool {
    matches!(cell.shown.value, RawValue::Text(_)) && !cell.wrap_text && !cell.alignment.shrink && cell.alignment.rotation == 0
        && matches!(horizontal(cell.alignment.horizontal, Some(&cell.shown.value)), H::Left | H::Center)
}

/// The empty cells at the start of a pane or of the drawn columns, where text from a column to the left goes on.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Landing {
    at: Key,
    /// Each cell's width, and whether the gridline before it gives way to the text.
    cells: Vec<(f64, bool)>,
    /// The cell in another pane beside this one that the text would come from.
    pub source: Option<WorkbookCell>,
}

pub(super) fn landing(
    at: Key,
    columns: &[(u32, usize)],
    cells: &BTreeMap<Key, &WorkbookCell>,
    slots: &BTreeMap<(u32, u32), merged::Slot>,
    width: impl Fn(u32) -> f64,
) -> Option<Landing> {
    let start = columns.binary_search_by_key(&at.3, |&(col, _)| col).ok()?;
    let segment = columns[start].1;
    if at.3 == 1 || start > 0 && columns[start - 1].1 == segment {
        return None;
    }
    let on_row = |col| cells.get(&Key(at.0, at.1, at.2, col)).copied();
    let mut before = false;
    let run: Vec<_> = columns[start..].iter()
        .take_while(|&&(col, part)| part == segment && !slots.contains_key(&(at.2, col)) && on_row(col).is_none_or(empty))
        .map(|&(col, _)| {
            let bare = on_row(col).is_none_or(plain);
            (width(col), std::mem::replace(&mut before, bare) && bare)
        }).collect();
    // Two panes of one run of columns (`2 * band + frozen`): the cell is among those drawn.
    let source = start.checked_sub(1).filter(|&left| columns[left].1 / 2 == segment / 2).and_then(|_| {
        cells.range(Key(at.0, at.1, at.2, 0)..at).rev().map(|(_, &cell)| cell).find(|cell| !empty(cell) && width(cell.at.3) > 0.)
            .filter(|cell| leaves(cell)).cloned()
    });
    (!run.is_empty()).then_some(Landing { at, cells: run, source })
}

/// Text that starts in `source`, left of the cells in `landing`, over those cells. The page's text and the
/// reader find it in its own cell only.
pub(super) fn incoming(
    source: &WorkbookCell,
    landing: &Landing,
    merges: &[Area],
    normal: Option<&CellFace>,
    scale: f64,
    height: f64,
    indented: bool,
    ink: Option<String>,
    beyond: f64,
    width: impl Fn(u32) -> f64,
) -> Option<AnyView> {
    let em = em(source.face.as_deref().or(normal), scale);
    let Incoming { reach, distance, room } = reaching(source, landing, merges, em, beyond, &width)?;
    let align = match horizontal(source.alignment.horizontal, Some(&source.shown.value)) {
        H::CenterAcrossSelection => H::Center,
        align => align,
    };
    let own = width(source.at.3) + beyond;
    let turned = source.alignment.rotation != 0;
    let indent = indent(source.alignment.indent, scale).unwrap_or_else(|| "0px".into());
    // Its pieces say themselves how they look.
    let font = if source.pieces.is_empty() { source.font_effects } else { Default::default() };
    let double = matches!(font.underline, Some(UnderlineStyle::Double | UnderlineStyle::DoubleAccounting));
    let class = [
        "dna-incoming-text ",
        if font.bold { "dna-font-bold " } else { "" },
        if font.italic { "dna-font-italic " } else { "" },
        if font.underline.is_some() { "dna-font-underline " } else { "" },
        if font.strikethrough && !double { "dna-font-strike " } else { "" },
        if double { "dna-font-double-underline " } else { "" },
        if matches!(font.underline, Some(UnderlineStyle::SingleAccounting | UnderlineStyle::DoubleAccounting)) {
            "dna-font-accounting-underline "
        } else { "" },
        if matches!(source.shown.provenance, Provenance::Stale { .. }) { "dna-stale-text" } else { "" },
    ].concat();
    let start = match align {
        H::Center => format!("{}px", own / 2. - distance),
        _ => format!("calc(var(--dna-cell-pad, var(--dna-gap-1)) + {indent} - {distance}px)"),
    };
    let paper = room.paper(align, own, 0.).map(|paper| paper.replace("var(--dna-cell-indent, 0px)", &indent));
    let face = source.face.as_deref().or(normal).map(|face| format!(
        "{};font-family:var(--dna-cell-family);font-size:var(--dna-cell-size);font-size-adjust:var(--dna-cell-adjust);",
        face.css(scale, None)));
    if turned {
        let written = if source.pieces.is_empty() {
            view! { <span data-text=source.text.clone()></span> }.into_any()
        } else {
            crate::text_pieces::view(&source.pieces, normal, scale, source.display_fill().is_some(), true)
        };
        let written = view! { <span class="dna-text-pieces">{written}</span> }.into_any();
        let place = CssText(format!("position:absolute;inset-block:0;left:{}px;width:{own}px;", -distance)).and(face);
        return Some(view! {
            <span class=class aria-hidden="true" style:color=ink
                style:margin-left=if indented { "calc(-1 * var(--dna-cell-pad, var(--dna-gap-1)) - var(--dna-cell-indent, 0px))" } else { "calc(-1 * var(--dna-cell-pad, var(--dna-gap-1)))" }
                style:width=format!("{}px", landing.cells.iter().map(|cell| cell.0).sum::<f64>())
                style:height=format!("{}px", (height - 1.).max(0.))>
                <span style=place>{turned_text(written, source.alignment, false, None)}</span>
            </span>
        }.into_any());
    }
    let style = CssText::of([
        ("margin-left", Some(start)),
        ("transform", (align == H::Center).then(|| "translateX(-50%)".to_owned())),
        ("--dna-text-paper", paper),
        ("--dna-paper-end", Some(match source.alignment.vertical {
            V::Bottom => "calc(-1 * var(--dna-text-rise))",
            V::Top | V::Justify => "calc(100% + 2px - var(--dna-sheet-row, 20px))",
            V::Center | V::Distributed => "calc(50% + 0.5px - var(--dna-sheet-row, 20px) / 2)",
        }.into())),
        ("--dna-text-rise", (source.alignment.vertical == V::Bottom).then(|| {
            format!("calc(var(--dna-cell-gap, 0px) + {})", below(source, normal, scale).as_deref().unwrap_or("0px"))
        })),
        ("margin-bottom", (source.alignment.vertical == V::Bottom).then(|| "var(--dna-text-rise)".into())),
        ("margin-top", match source.alignment.vertical {
            V::Top | V::Justify => Some("1px".into()),
            V::Center | V::Distributed => Some("2px".into()),
            V::Bottom => None,
        }),
    ]).and(face);
    Some(view! {
        <span class=class aria-hidden="true"
            style:align-items=match source.alignment.vertical {
                V::Top | V::Justify => "flex-start", V::Bottom => "flex-end", V::Center | V::Distributed => "center",
            }
            style:color=ink
            style:margin-left=if indented { "calc(-1 * var(--dna-cell-pad, var(--dna-gap-1)) - var(--dna-cell-indent, 0px))" } else { "calc(-1 * var(--dna-cell-pad, var(--dna-gap-1)))" }
            style:width=format!("{reach}px") style:height=format!("{}px", (height - 1.).max(0.))>
            {if source.pieces.is_empty() {
                view! { <span style=style data-text=source.text.clone()></span> }.into_any()
            } else {
                let pieces = crate::text_pieces::view(&source.pieces, normal, scale, source.display_fill().is_some(), true);
                view! { <span class="dna-text-pieces" style=style>{pieces}</span> }.into_any()
            }}
        </span>
    }.into_any())
}

/// The classes of a cell with turned or stacked text. Turned text goes on over an empty cell beside it.
pub(super) fn turned_class(key: Key, align: CellAlignment, merged: bool, cells: &BTreeMap<Key, &WorkbookCell>) -> &'static str {
    let beside = if align.rotation > 0 { Some(key.3 + 1) } else { key.3.checked_sub(1) };
    let open = beside.is_none_or(|column| cells.get(&Key(key.0, key.1, key.2, column)).is_none_or(|cell| empty(cell) && plain(cell)));
    if align.rotation != CellAlignment::STACKED && !merged && open { "dna-turned dna-turned-over " } else { "dna-turned " }
}

/// Text at an angle, or its letters stacked. Excel places the box around the turned line where the alignment says,
/// and general alignment starts a rising line at the left and ends a falling one at the right.
pub(super) fn turned_text(text: AnyView, align: CellAlignment, stale: bool, strike: Option<&'static str>) -> AnyView {
    let stacked = align.rotation == CellAlignment::STACKED;
    let horizontal = match align.horizontal {
        H::Left | H::Fill | H::Justify => H::Left,
        H::Right => H::Right,
        // Straight up or down it is the other way round.
        H::General if !stacked && (align.rotation > 0) != (align.rotation.abs() == 90) => H::Left,
        H::General if !stacked => H::Right,
        _ => H::Center,
    };
    let style = CssText::of(turn(align.rotation, horizontal, align.vertical).into_iter().map(|(name, value)| (name, Some(value))))
        .and(strike.map(|line| format!("text-decoration-line:{line};")));
    view! {
        <span class="dna-turned-text" class:dna-stacked-text=stacked class:dna-stale-text=stale style=style>{text}</span>
    }.into_any()
}

/// The place and transform of a turned line, from its lower left corner. Percentages in a transform count the line's
/// own length, which is only known when it is drawn; sliding along the turned line by a share of its length and back
/// across gives every offset that depends on it.
fn turn(rotation: i16, horizontal: H, vertical: V) -> [(&'static str, String); 3] {
    // How far along each side of the cell the box lies: 0 at the left or bottom, 1 at the right or top.
    let across = match horizontal { H::Left => 0., H::Right => 1., _ => 0.5 };
    let up = match vertical { V::Bottom => 0., V::Center | V::Distributed => 0.5, V::Top | V::Justify => 1. };
    let place = [("left", format!("{}%", 100. * across)), ("bottom", format!("{}%", 100. * up))];
    let [left, bottom] = place;
    let number = |value: f64| (value * 10_000.).round() / 10_000. + 0.;
    if rotation == CellAlignment::STACKED {
        return [left, bottom, ("transform", format!("translate({}%,{}%)", -100. * across, 100. * up))];
    }
    let (sin, cos) = f64::from(rotation.abs()).to_radians().sin_cos();
    // The turned box is `length * cos + line * sin` wide and `length * sin + line * cos` high.
    let (slide, line_x, line_y) = if rotation > 0 {
        (-up, sin * (1. - across), cos * up)
    } else {
        (up - 1., -sin * across, cos * up)
    };
    let length_x = -across * cos - slide * cos;
    let line = |share: f64| format!("calc(var(--dna-cell-line,20px)*{})", number(share));
    [left, bottom, ("transform", format!("translateX({}%) translate({},{}) rotate({}deg) translateX({}%)",
        number(100. * length_x), line(line_x), line(line_y), -rotation, number(100. * slide)))]
}

/// The cell on an earlier printed page whose text goes on at `at`. Columns that are not printed end the text, but it goes
/// on over hidden ones and what they hold.
pub(super) fn printed_before<'a>(
    at: Key,
    cells: &BTreeMap<Key, &'a WorkbookCell>,
    width: impl Fn(u32) -> f64,
    printed: impl Fn(u32) -> bool,
) -> Option<&'a WorkbookCell> {
    let shows = |column| width(column) > 0.;
    cells.range(Key(at.0, at.1, at.2, 0)..at).rev().map(|(_, &cell)| cell).find(|cell| !empty(cell) && shows(cell.at.3))
        .filter(|cell| {
            let align = cell.alignment;
            let text = matches!(cell.shown.value, RawValue::Text(_));
            let across = align.rotation == 0 && align.horizontal == H::CenterAcrossSelection && !cell.wrap_text && !align.shrink;
            let turned = align.rotation != 0 && align.rotation != CellAlignment::STACKED;
            (leaves(cell) || text && (across || turned)) && cell.draws_text() && (cell.at.3..at.3).all(|column| !shows(column) || printed(column))
        })
}

/// How far empty cells of the row of `key` go on at its left and its right, in one part of the drawn columns.
pub(super) fn beside(
    key: Key,
    columns: &[(u32, usize)],
    cells: &BTreeMap<Key, &WorkbookCell>,
    slots: &BTreeMap<(u32, u32), merged::Slot>,
    width: impl Fn(u32) -> f64,
) -> (f64, f64) {
    let Ok(start) = columns.binary_search_by_key(&key.3, |&(col, _)| col) else { return (0., 0.) };
    let free = |&(col, part): &(u32, usize)| part == columns[start].1 && !slots.contains_key(&(key.2, col))
        && cells.get(&Key(key.0, key.1, key.2, col)).is_none_or(|cell| empty(cell));
    (columns[..start].iter().rev().take_while(|&column| free(column)).map(|column| width(column.0)).sum(),
        columns[start + 1..].iter().take_while(|&column| free(column)).map(|column| width(column.0)).sum())
}

/// Turned text of a printed cell `cell` wide, over the empty cells on both sides and no further.
pub(super) fn turned_within(text: AnyView, (left, right): (f64, f64), cell: f64) -> AnyView {
    view! {
        <span style:position="absolute" style:inset-block="0" style:left=format!("{}px", -left)
            style:width=format!("{}px", left + cell + right) style:overflow="clip visible">
            <span style:position="absolute" style:inset-block="0" style:left=format!("{left}px") style:width=format!("{cell}px")>{text}</span>
        </span>
    }.into_any()
}

#[derive(Debug, PartialEq)]
pub(super) struct Incoming {
    /// The width over which the text is drawn, from the start of the landing.
    pub reach: f64,
    /// From the left edge of the text's own cell to the landing.
    pub distance: f64,
    pub room: Overflow,
}

pub(super) fn reaching(source: &WorkbookCell, landing: &Landing, merges: &[Area], em: f64, beyond: f64, width: &impl Fn(u32) -> f64) -> Option<Incoming> {
    let (from, at) = (source.at, landing.at);
    if merges.iter().any(|&Area(a, b)| (a.2..=b.2).contains(&at.2) && a.3 < at.3 && b.3 >= from.3) {
        return None;
    }
    let own = width(from.3);
    // Excel shows nothing of a hidden column, also not the text that would run out of it.
    if own <= 0. {
        return None;
    }
    let own = own + beyond;
    let distance: f64 = (from.3..at.3).map(width).sum();
    let need = widest(&source.text, em);
    let end = match horizontal(source.alignment.horizontal, Some(&source.shown.value)) {
        H::Center | H::CenterAcrossSelection => (own + need) / 2.,
        _ => need + f64::from(source.alignment.indent) * em + 9.,
    } - distance;
    if end <= 0. {
        return None;
    }
    let mut room = Overflow { left: 0., right: 0., left_lines: Vec::new(), right_lines: Vec::new() };
    let mut reach = 0.;
    for &(cell, line) in landing.cells.iter() {
        if reach >= end {
            break;
        }
        if line {
            room.right_lines.push(distance - own + reach);
        }
        reach += cell;
    }
    room.right = distance - own + reach;
    Some(Incoming { reach, distance, room })
}

/// Text drawn past its cell. The outer box is the space it may take and clips it there; the cells under it keep
/// the pointer.
pub(super) fn overflow_text(
    text: AnyView,
    room: &Overflow,
    align: H,
    cell: f64,
    beyond: f64,
    stale: bool,
    strike: Option<&'static str>,
) -> AnyView {
    let Overflow { left, right, .. } = *room;
    view! {
        <span class="dna-overflow-text"
            style:justify-content=match align { H::Left => "flex-start", H::Right => "flex-end", _ => "center" }
            style:margin-left=format!("calc(-1 * var(--dna-cell-pad, var(--dna-gap-1)) - {left}px)")
            style:width=format!("calc(100% + 2 * var(--dna-cell-pad, var(--dna-gap-1)) + {}px)", left + right)
            style:padding-left=format!("calc(var(--dna-cell-pad, var(--dna-gap-1)) + {left}px)")
            style:padding-right=format!("calc(var(--dna-cell-pad, var(--dna-gap-1)) + {right}px)")>
            <span class:dna-stale-text=stale style:text-decoration-line=strike
                // The middle of all the cells that it is centered over, which may lie past the room it has here.
                style:left=(beyond > 0.).then(|| format!("{}px", beyond / 2.))
                style=("--dna-text-paper", room.paper(align, cell, beyond))>{text}</span>
        </span>
    }
    .into_any()
}

/// The caret under a double-click in a cell, also in text drawn past the cell, which leaves the pointer alone.
pub(super) fn caret(event: &leptos::ev::MouseEvent) -> Option<(String, u32)> {
    let text = event.target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|cell| cell.query_selector(".dna-overflow-text").ok().flatten())
        .and_then(|text| text.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(text) = &text {
        let _ = text.style().set_property("pointer-events", "auto");
    }
    let caret = caret_at_pointer(event);
    if let Some(text) = &text {
        let _ = text.style().remove_property("pointer-events");
    }
    caret
}

pub(super) fn copies(width: f64, unit: f64) -> usize {
    if unit <= 0. {
        return 1;
    }
    (width / unit).floor().clamp(1., 4096.) as usize
}

/// Layout uses the Normal digit pitch. Use sheet pixels here, before
/// the print preview's transform, and after the worksheet view's zoom.
#[derive(Clone, Copy)]
pub(super) struct NumberFit {
    pub general: bool,
    pub digit: f64,
    pub zoom: f64,
    /// See [`CellFace::number_slack`].
    pub slack: f64,
    /// See [`number_beside_icon`].
    pub icon: f64,
}

impl NumberFit {
    pub fn available(self, content: f64) -> f64 {
        // The two insets and the grid line take whole pixels (CellFace::css).
        // Allow for the scaled five-pixel column margin when fitting text.
        (content + Self::margin(self.zoom) - 5. * self.zoom).max(0.)
    }

    /// What a cell's box takes of its column: the two insets and the grid line.
    fn margin(zoom: f64) -> f64 {
        2. * (0.15 * (15. * zoom).round()).round().max(1.) + 1.
    }

    pub fn mask_pitch(self) -> f64 {
        (self.digit * self.zoom).round().max(1.)
    }

    // Excel 16.0.20625, dc-edciq. Fractional zoom can lose a digit
    // even when a continuously scaled browser font still fits. Budget
    // whole pixel positions for digits and scientific notation. Leave
    // other glyphs and integer pitches to the mounted span.
    pub fn minimum(self, text: &str) -> f64 {
        // The grid sets the font size to twice the Normal digit.
        let pitch = (2. * self.digit * self.zoom).round() / 2.;
        if pitch.fract() == 0. {
            return 0.;
        }
        let scientific = self.general && text.contains(['E', 'e']);
        text.chars().map(|ch| match ch {
            '0'..='9' => pitch.ceil(),
            'E' | 'e' | '-' | '+' | '.' if scientific => pitch.ceil(),
            '.' | ',' | ':' | '/' | '-' | ' ' => (pitch / 2.).ceil(),
            _ => 0.,
        }).sum()
    }
}

pub(super) fn fit_number(text: &str, fit: NumberFit, content: f64, measure: &dyn Fn(&str) -> f64) -> String {
    let width = fit.available(content);
    if fit.general && let Some(narrower) = calc_skin::narrow_general(text, width.min(content), &|candidate| {
        measure(candidate).max(fit.minimum(candidate))
    }) {
        return narrower;
    }
    "#".repeat(copies(width, fit.mask_pitch()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn blank(at: Key) -> WorkbookCell {
        WorkbookCell {
            at,
            input: String::new(),
            showable_formula: false,
            shown: calc_skin::Shown {
                value: RawValue::Blank,
                provenance: calc_skin::Provenance::Empty,
            },
            text: String::new(),
            spill: None,
            style: 0,
            borders: Default::default(),
            alignment: Default::default(),
            general_number: false,
            entered_date: false,
            wrap_text: false,
            font_effects: Default::default(),
            face: None,
            pieces: Vec::new(),
            row_face: None,
            font_color: None,
            solid_fill: None,
            fill_art: None,
            conditional_fill: None,
            mark: None,
            pivot_reference: None,
            hyperlink: None,
            review: None,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn across_uses_visible_blanks_in_the_same_region_and_stops_before_a_merge() {
        let key = |column| Key(1, 0, 1, column);
        let mut blank = blank(key(2));
        blank.alignment.horizontal = H::CenterAcrossSelection;
        let fourth = WorkbookCell {
            at: key(4),
            ..blank.clone()
        };
        let fifth = WorkbookCell {
            at: key(5),
            ..blank.clone()
        };
        let cells = BTreeMap::from([(key(2), &blank), (key(4), &fourth), (key(5), &fifth)]);
        let columns = [(1, 0), (2, 0), (4, 0), (5, 1)];
        let width = |col| f64::from(col * 10);
        let slots = BTreeMap::new();
        assert_eq!(across_width(key(1), &columns, &cells, &slots, width), 60.);
        assert_eq!(
            across_width(key(1), &columns[..2], &cells, &slots, width),
            20.
        );
        let merge = calc_skin::grid::Area(key(4), key(5));
        let slots = merged::slots(&[merge], &[(1, 0)], &columns);
        assert_eq!(across_width(key(1), &columns, &cells, &slots, width), 20.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn long_text_reaches_over_empty_cells_to_the_first_content_merge_or_pane_edge() {
        let key = |column| Key(1, 0, 1, column);
        let mut full = blank(key(6));
        full.input = "=\"\"".into();
        full.shown.value = RawValue::Text(Vec::new());
        let mut filled = blank(key(4));
        filled.solid_fill = Some([255, 255, 0]);
        let cells = BTreeMap::from([(key(6), &full), (key(4), &filled)]);
        let columns: Vec<_> = (1..=7).map(|column| (column, 0)).collect();
        let slots = BTreeMap::new();
        let long = "x".repeat(100);
        let at = |column, text: &str, align, columns: &[(u32, usize)], slots: &BTreeMap<_, _>| {
            overflow(key(column), text, align, false, 14., 0., columns, &cells, slots, |_| 50.)
        };
        // A formula that returns empty text still holds its cell. The line beside a filled cell stays.
        let right = at(3, &long, H::Left, &columns, &slots).unwrap();
        assert_eq!((right.left, right.right), (0., 100.));
        assert!(right.left_lines.is_empty() && right.right_lines.is_empty());
        let left = at(3, &long, H::Right, &columns, &slots).unwrap();
        assert_eq!((left.left, left.right, left.left_lines), (100., 0., vec![0., 50.]));
        let both = at(5, &long, H::Center, &columns, &slots).unwrap();
        assert_eq!((both.left, both.right), (200., 0.));
        // It reads no further than the text can reach.
        assert_eq!(at(1, "xxxxxxx", H::Left, &columns, &slots).unwrap().right, 100.);
        // Text that fits, numbers' own alignments and a neighbour with content leave the cell as it is.
        assert_eq!(at(3, "x", H::Left, &columns, &slots), None);
        assert_eq!(at(3, &long, H::Fill, &columns, &slots), None);
        assert_eq!(at(5, &long, H::Left, &columns, &slots), None);
        assert_eq!(at(7, &long, H::Right, &columns, &slots).unwrap().left, 0.);
        // The frozen pane's edge and a merge end the run.
        let panes = [(1, 0), (2, 0), (3, 1), (4, 1)];
        assert_eq!(at(1, &long, H::Left, &panes, &slots).unwrap().right, 50.);
        let merge = calc_skin::grid::Area(key(3), key(4));
        let slots = merged::slots(&[merge], &[(1, 0)], &columns);
        assert_eq!(at(1, &long, H::Left, &columns, &slots).unwrap().right, 50.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn long_text_goes_on_over_the_columns_after_the_one_it_starts_in() {
        let key = |column| Key(1, 0, 1, column);
        let text = |column, text: &str| {
            let mut cell = blank(key(column));
            cell.input = text.into();
            cell.text = text.into();
            cell.shown.value = RawValue::Text(text.encode_utf16().collect());
            cell
        };
        let long = "x".repeat(40); // 392 px at the em below
        let source = text(2, &long);
        let stop = text(7, "stop");
        let cells = BTreeMap::from([(key(7), &stop)]);
        let drawn: Vec<_> = (5..=9).map(|column| (column, 0)).collect();
        let slots = BTreeMap::new();
        let width = |_: u32| 50.;
        let start = landing(key(5), &drawn, &cells, &slots, width).unwrap();
        assert_eq!((start.cells.as_slice(), &start.source), ([(50., false), (50., true)].as_slice(), &None));
        assert_eq!(landing(key(6), &drawn, &cells, &slots, width), None);
        // Three columns lie between the text's left edge and the first one drawn.
        let on = reaching(&source, &start, &[], 14., 0., &width).unwrap();
        assert_eq!((on.reach, on.distance, on.room.right_lines.as_slice()), (100., 150., [150.].as_slice()));
        assert_eq!(reaching(&text(2, "short"), &start, &[], 14., 0., &width), None);
        assert_eq!(reaching(&source, &start, &[Area(key(3), key(4))], 14., 0., &width), None);
        let hidden = |column: u32| if column == source.at.3 { 0. } else { width(column) };
        assert_eq!(reaching(&source, &start, &[], 14., 0., &hidden), None);
        // Only the nearest content counts, and a number, wrapped or right-aligned text stays where it is.
        let mut wrapped = text(4, &long);
        wrapped.wrap_text = true;
        assert_eq!(nearest(&[source.clone(), blank(key(4))], width).get(&1).map(|cell| cell.at), Some(key(2)));
        assert!(nearest(&[source.clone(), wrapped], width).is_empty());
        let mut right = source.clone();
        right.alignment.horizontal = H::Right;
        assert!(nearest(&[right], width).is_empty());
        // Across a freeze line with nothing scrolled between, the cell is among those drawn.
        let panes: Vec<_> = (1..=6).map(|column| (column, usize::from(column <= 2))).collect();
        let cells = BTreeMap::from([(key(2), &source)]);
        assert_eq!(landing(key(3), &panes, &cells, &slots, width).unwrap().source, Some(source.clone()));
        assert_eq!(printed_before(key(4), &cells, width, |_| true), Some(&source));
        assert_eq!(printed_before(key(4), &cells, width, |column| column != 3), None);
        // It goes on over what a hidden column holds.
        let mut number = blank(key(3));
        number.input = "1".into();
        number.shown.value = RawValue::Number { bits: 1_f64.to_bits() };
        let cells = BTreeMap::from([(key(2), &source), (key(3), &number)]);
        let hidden = |column: u32| if column == 3 { 0. } else { width(column) };
        assert_eq!(printed_before(key(4), &cells, width, |_| true), None);
        assert_eq!(printed_before(key(4), &cells, hidden, |column| column != 3), Some(&source));
        assert!(nearest(&[source.clone(), number.clone()], width).is_empty());
        assert_eq!(nearest(&[source.clone(), number.clone()], hidden).get(&1), Some(&source));
        let frozen = [(1, 1), (2, 1), (4, 0), (5, 0)];
        assert_eq!(landing(key(4), &frozen, &cells, &slots, hidden).unwrap().source, Some(source.clone()));
        // After a scroll, unread columns lie between the two panes.
        let scrolled = [(1, 1), (2, 1), (6, 2), (7, 2)];
        assert_eq!(landing(key(6), &scrolled, &cells, &slots, width).unwrap().source, None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn general_uses_the_result_type_and_explicit_formats_take_precedence() {
        let number = RawValue::Number { bits: 0 };
        assert_eq!(horizontal(H::General, Some(&number)), H::Right);
        assert_eq!(
            horizontal(H::General, Some(&RawValue::Logical(false))),
            H::Center
        );
        assert_eq!(
            horizontal(H::General, Some(&RawValue::Error("#N/A".into()))),
            H::Center
        );
        assert_eq!(
            horizontal(H::General, Some(&RawValue::Text(vec![49]))),
            H::Left
        );
        assert_eq!(horizontal(H::General, None), H::Left);
        for format in [
            H::Left,
            H::Right,
            H::Center,
            H::Fill,
            H::Justify,
            H::Distributed,
            H::CenterAcrossSelection,
        ] {
            assert_eq!(horizontal(format, Some(&number)), format);
        }
        assert_eq!(
            vertical_class(calc_skin::CellAlignment::default().vertical),
            "dna-valign-bottom "
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fill_uses_complete_copies_and_handles_zero_width_characters() {
        assert_eq!(copies(39.99, 10.), 3);
        assert_eq!(copies(40., 10.), 4);
        assert_eq!(copies(40., 0.), 1);
        assert_eq!(copies(2., 10.), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_general_can_shorten_a_number_before_using_hashes() {
        let measure = |text: &str| 7. * text.len() as f64;
        let normal = NumberFit { general: true, digit: 7., zoom: 1., slack: 0., icon: 0. };
        let fixed = NumberFit { general: false, ..normal };
        assert_eq!(fit_number("123456789012", normal, 56., &measure), "1.23E+11");
        assert_eq!(fit_number("123456789012", normal, 28., &measure), "####");
        assert_eq!(fit_number("1234.500", fixed, 36., &measure), "#####");
        assert_eq!(fit_number("12/14/2026", fixed, 30., &measure), "####");
        assert_eq!(fit_number("12/14/2026", fixed, 2., &measure), "#");
    }

    // dc-edciq, Excel 16.0.20625. A fallback font has a wider hash
    // and continuously scalable digits. The worksheet uses pixel steps.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn zoom_changes_the_visible_precision_and_the_number_of_hashes() {
        for (zoom, scientific, mask) in [
            (1., "1.23457E+11", "###"),
            (1.5, "1.2346E+11", "##"),
            (0.75, "1.235E+11", "###"),
        ] {
            let measure = |s: &str| if s == "#" { 9. * zoom } else { 6.9 * s.len() as f64 * zoom };
            let fit = |text, general, pixels: f64| {
                fit_number(text, NumberFit { general, digit: 7., zoom, slack: 0., icon: 0. }, pixels * zoom - NumberFit::margin(zoom), &measure)
            };
            assert_eq!(fit("1.23457E+11", true, 84.), scientific);
            assert_eq!(fit("123456789012", false, 26.), mask);
            assert_eq!(fit("2024-01-31", false, 26.), mask);
            let morning = "2026/12/15 07:05";
            let date = NumberFit { general: false, digit: 7., zoom, slack: 0., icon: 0. };
            let content = (109. * zoom).round() - NumberFit::margin(zoom);
            assert_eq!(date.minimum(morning) > date.available(content), zoom == 0.75);
            if zoom == 0.75 {
                assert_eq!(fit("2025/12/15 12:00", false, 109.), "#".repeat(15));
                assert_eq!(fit(morning, false, 109.), "#".repeat(15));
            }
        }
    }


    /// Where the corners of the turned line's box lie, from the transform's own terms.
    fn turned_box(rotation: i16, horizontal: H, vertical: V, (length, line): (f64, f64), (width, height): (f64, f64)) -> [f64; 4] {
        let [(_, left), (_, bottom), (_, transform)] = turn(rotation, horizontal, vertical);
        let share = |text: &str| text.trim_end_matches('%').parse::<f64>().unwrap() / 100.;
        let numbers: Vec<f64> = transform.replace("var(--dna-cell-line,20px)", "")
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter_map(|part| part.parse().ok()).collect();
        let [length_x, line_x, line_y, turn, slide] = numbers[..] else { panic!("{transform}") };
        let (sin, cos) = turn.to_radians().sin_cos();
        let origin = (share(&left) * width + length_x / 100. * length + line_x * line, share(&bottom) * height - line_y * line);
        let corners = [(0., 0.), (length, 0.), (0., -line), (length, -line)].map(|(x, y)| {
            let x = x + slide / 100. * length;
            (origin.0 + x * cos - y * sin, origin.1 - (x * sin + y * cos))
        });
        let ends = |values: [f64; 4]| (values.into_iter().fold(f64::MAX, f64::min), values.into_iter().fold(f64::MIN, f64::max));
        let ((left, right), (bottom, top)) = (ends(corners.map(|c| c.0)), ends(corners.map(|c| c.1)));
        [left, right, bottom, top].map(|value| (value * 100.).round() / 100. + 0.)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_turned_line_keeps_its_whole_box_at_the_aligned_side() {
        for rotation in [90, 45, 30, -30, -45, -90] {
            let (sin, cos) = f64::from(rotation as i16).abs().to_radians().sin_cos();
            let (wide, high) = (60. * cos + 20. * sin, 60. * sin + 20. * cos);
            for (horizontal, across) in [(H::Left, 0.), (H::Center, 0.5), (H::Right, 1.)] {
                for (vertical, up) in [(V::Bottom, 0.), (V::Center, 0.5), (V::Top, 1.)] {
                    let left = across * (100. - wide);
                    let bottom = up * (90. - high);
                    let expected = [left, left + wide, bottom, bottom + high];
                    let found = turned_box(rotation, horizontal, vertical, (60., 20.), (100., 90.));
                    assert!(found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.05),
                        "{rotation} {horizontal:?} {vertical:?}: {found:?}, not {expected:?}");
                }
            }
        }
    }
}
