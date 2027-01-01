//! GET.CELL, GET.FORMULA and GET.NOTE: what one cell is, holds and looks like.
use super::*;
use crate::automation::formatting::{borders, font, interior};
use calc_doc_model::{Alignment, Axis, StyleColor};

/// The line styles of a border in the order of their numbers, which are those of Excel's binary files. Microsoft's page
/// names the first eight.
const LINES: [&str; 14] = [
    "none", "thin", "medium", "dashed", "dotted", "thick", "double", "hair", "mediumDashed", "dashDot", "mediumDashDot",
    "dashDotDot", "mediumDashDotDot", "slantDashDot",
];
const HORIZONTAL: [&str; 8] = ["general", "left", "center", "right", "fill", "justify", "centerContinuous", "distributed"];
const VERTICAL: [&str; 5] = ["top", "center", "bottom", "justify", "distributed"];
/// Pixels to points on the screen of 96 pixels to the inch that this host's columns are measured on.
const POINTS: f64 = 0.75;

/// The place of a name in a list, counted from `first`.
fn place(list: &[&str], name: &str, first: usize) -> Answer {
    list.iter().position(|own| *own == name).map(|at| number((at + first) as f64))
        .ok_or_else(|| unmodelled(format!("the format {name} in GET.CELL")))
}

/// A colour as a number of the palette from 1 to 56, and 0 for an automatic one.
fn palette(host: &HostState, color: Option<&StyleColor>) -> Answer {
    Ok(number(interior::color_index(host, color)?.max(0)))
}

impl Asking<'_> {
    pub(super) fn get_cell(&mut self, item: i64, reference: Option<&CalcValue>) -> Answer {
        if !(1..=66).contains(&item) {
            return Err(NO_SUCH_ITEM);
        }
        let at = self.cell_of(reference)?;
        let host = self.host;
        let (sheet, row, column) = (at.sheet(), at.row(), at.column());
        let style = host.cell_style(at);
        let definitions = host.model().definitions();
        let logical = |on: bool| Ok(CalcValue::logical(on));
        match item {
            1 => Ok(text(&format!("{}!{}", self.sheet_in_book(sheet)?, self.position(at)))),
            2 => Ok(number(row)),
            3 => Ok(number(column)),
            4 => {
                let value = (self.read)(at).map_err(Missing::NotModelled)?;
                Ok(number(match value.core_ref() {
                    CoreRef::Text(_) => 2,
                    CoreRef::Logical(_) => 4,
                    CoreRef::Error(_) => 16,
                    CoreRef::Array(_) => 64,
                    _ => 1,
                }))
            }
            5 => (self.read)(at).map_err(Missing::NotModelled),
            6 => self.formula(at, self.program.r1c1),
            7 => Ok(text(&as_typed(host.number_format(at).unwrap_or("General")))),
            8 | 33 | 50 | 51 => aligned(host.cell_alignment(at), item),
            9..=12 | 34..=37 => {
                let edge = match item {
                    9 | 34 => borders::LEFT,
                    10 | 35 => borders::RIGHT,
                    11 | 36 => borders::TOP,
                    _ => borders::BOTTOM,
                };
                let edge = borders::side(borders::cell_border(host, style)?, edge);
                let line = edge.and_then(|edge| edge.style.as_deref()).unwrap_or("none");
                match item {
                    9..=12 => place(&LINES, line, 0),
                    _ if line == "none" => Ok(number(0)),
                    // Excel 16.0.20625 gives 0 for a border with a colour of its own, a red one for one.
                    _ if edge.and_then(|edge| edge.color.as_ref()).is_some_and(|color| color.indexed.is_none()) => Ok(number(0)),
                    _ => palette(host, edge.and_then(|edge| edge.color.as_ref())),
                }
            }
            13 | 38 | 39 | 63 | 64 => {
                let fill = interior::cell_fill(host, style)?;
                if let Some(gradient) = fill.and_then(|fill| fill.gradient.as_ref()) {
                    // A gradient along a line has the pattern number 40 and no colours.
                    return match (item, gradient.kind.as_deref()) {
                        (13, Some("path")) => Err(unmodelled("the number of a gradient from a cell's middle")),
                        (13, _) => Ok(number(40)),
                        _ => Ok(number(0)),
                    };
                }
                let kind = fill.and_then(|fill| fill.pattern_type.as_deref()).unwrap_or("none");
                let colors = fill.map_or((None, None), |fill| (fill.fg_color.as_ref(), fill.bg_color.as_ref()));
                // GetInfoSample.xls, a solid yellow cell: 38 and 63 are the yellow, 39 and 64 are 0. In a pattern the
                // file's foreground is the pattern's colour, and 63 stays the cell's.
                let color = match item {
                    13 => {
                        let names: Vec<_> = interior::PATTERNS.iter().map(|(_, name)| *name).collect();
                        return place(&names, kind, 0);
                    }
                    _ if kind == "none" => None,
                    38 => colors.0,
                    39 => colors.1,
                    63 if kind == "solid" => colors.0,
                    63 => colors.1,
                    _ if kind == "solid" => colors.1,
                    _ => colors.0,
                };
                palette(host, color.filter(|color| !system_color(color)))
            }
            14 => logical(crate::automation::style_locked(host, style)),
            15 => logical(crate::automation::protection::style_formula_hidden(host, style)),
            16 => {
                let own = definitions.axis_layouts().get(sheet, Axis::Columns, column).size().is_some();
                across([number(host.column_characters(sheet, column)), CalcValue::logical(!own)])
            }
            17 => Ok(number(host.row_points(sheet, row))),
            18..=26 | 57..=60 => self.font_item(item, style),
            27 => {
                let setup = definitions.page_setup(sheet);
                let starts = |horizontal, line| {
                    crate::print_members::manual_breaks(&setup, horizontal).iter().any(|own| own.id + 1 == line)
                };
                Ok(number(u8::from(starts(true, row)) + 2 * u8::from(starts(false, column))))
            }
            28 | 29 => {
                let (axis, index) = if item == 28 { (Axis::Rows, row) } else { (Axis::Columns, column) };
                Ok(number(definitions.axis_layouts().get(sheet, axis, index).outline_level() + 1))
            }
            30 | 31 => {
                let (axis, index) = if item == 30 { (Axis::Rows, row) } else { (Axis::Columns, column) };
                logical(definitions.axis_layouts().outline_groups(sheet, axis).iter().any(|group| group.summary == index))
            }
            32 => Ok(text(&self.sheet_or_book(sheet)?)),
            40 => {
                let styles = host.styles();
                let parent = styles.cell_formats.get(style as usize).and_then(|format| format.xf_id).unwrap_or(0);
                match styles.cell_styles.iter().find(|own| own.xf_id == parent) {
                    Some(own) => Ok(text(own.name.as_str())),
                    None if parent == 0 => Ok(text("Normal")),
                    None => Err(unmodelled("the style of a format without a named style")),
                }
            }
            41 => self.formula(at, false),
            42..=45 => {
                let (left, top) = self.from_window(at)?;
                Ok(number(match item {
                    42 => left,
                    43 => top,
                    44 => left + host.column_points(sheet, column),
                    _ => top + host.row_points(sheet, row),
                }))
            }
            46 => logical(definitions.review_notes(sheet).iter().any(|note| note.at == at)),
            47 => logical(false),
            48 => logical(host.holds_formula(at)),
            49 => logical(range_facts::legacy_arrays(host, GridArea::cell(at)).next().is_some()),
            52 => Ok(text(if host.quote_prefix(at) { "'" } else { "" })),
            53 => {
                let value = (self.read)(at).map_err(Missing::NotModelled)?;
                let width = host.column_characters(sheet, column);
                Ok(text(&WorkbookAutomation::value_in_width(host, &value, at, Some(width))?))
            }
            54 | 55 | 56 | 61 => self.pivot_place(item, at),
            62 => Ok(text(&self.sheet_in_book(sheet)?)),
            65 => logical(false),
            _ => Ok(text(&self.book_text())),
        }
    }

    fn font_item(&self, item: i64, style: u32) -> Answer {
        let host = self.host;
        let font = font::cell_font(host, style)?;
        let on = |flag: fn(&calc_doc_model::Font) -> bool| Ok(CalcValue::logical(font.is_some_and(flag)));
        let underline = font.and_then(|font| font.underline.as_deref()).unwrap_or("none");
        match item {
            18 => font.and_then(|font| font.name.as_deref()).or(host.default_font_name()).map(text)
                .ok_or_else(|| unmodelled("the font of a workbook without fonts")),
            19 => font.and_then(|font| font.size.as_deref()).unwrap_or("11").parse::<f64>().map(number)
                .map_err(|_| unmodelled("this font size")),
            20 => on(|font| font.bold),
            21 => on(|font| font.italic),
            // Not a double line.
            22 if underline == "singleAccounting" => Err(unmodelled("GET.CELL(22) of a text underlined for accounting")),
            22 => Ok(CalcValue::logical(underline == "single")),
            23 => on(|font| font.strike),
            24 => Ok(number(font::font_color_index(host, font.and_then(|font| font.color.as_ref()))?.max(0))),
            // Excel for Windows has neither.
            25 => Ok(CalcValue::logical(font::font_flag(font, "OutlineFont"))),
            26 => Ok(CalcValue::logical(font::font_flag(font, "Shadow"))),
            57 => Ok(CalcValue::logical(font::font_flag(font, "Superscript"))),
            58 => Ok(text(font::font_style(font))),
            59 => {
                let names: Vec<_> = font::UNDERLINES.iter().map(|(_, name)| *name).collect();
                place(&names, underline, 1)
            }
            _ => Ok(CalcValue::logical(font::font_flag(font, "Subscript"))),
        }
    }

    /// What the formula bar shows for a cell, its references in the A1 or the R1C1 form.
    fn formula(&self, at: CellKey, r1c1: bool) -> Answer {
        use calc_fml::reference::ReferenceNotation;
        let host = self.host;
        if let Some(formula) = host.shown_formula(at) {
            let formula = self.own_names(formula);
            if !r1c1 {
                return Ok(text(&formula));
            }
            let converted = calc_engine::convert_formula_notation(host.model(), &formula[1..], at, ReferenceNotation::A1, ReferenceNotation::R1C1);
            return match converted {
                Some(body) => Ok(text(&format!("={body}"))),
                None => self.ordinary_formula(at).ok_or_else(|| unmodelled("this formula in the R1C1 form")),
            };
        }
        // The other cells of an array show its formula too.
        if let Some(array) = range_facts::legacy_arrays(host, GridArea::cell(at)).next() && array.first() != at {
            return self.formula(array.first(), r1c1);
        }
        // So do the cells that a dynamic array fills.
        if let Some(area) = self.spills.iter().find(|area| area.contains(at) && area.first() != at) {
            return self.formula(area.first(), r1c1);
        }
        if let Some(owner) = host.spill_owner(at).filter(|owner| *owner != at) {
            return self.formula(owner, r1c1);
        }
        Ok(text(&formula::constant_entry_text(host.model().cell(at))))
    }

    /// The formula of a cell in the R1C1 form without the `@` of an ordinary one, as `Range.FormulaR1C1` gives it.
    fn ordinary_formula(&self, at: CellKey) -> Option<CalcValue> {
        let formula = self.host.formula_r1c1(at)?;
        Some(text(&self.own_names(crate::shown::shown_without_intersections(self.host.model(), at, &formula))))
    }

    fn own_names(&self, shown: String) -> String {
        let loaded = |name: &str| self.program.xll_functions.contains(&name.to_lowercase());
        calc_fml::assist::shown_add_in_calls(&shown, &loaded).unwrap_or(shown)
    }

    /// The question [`super::ORDINARY_FORMULA`].
    pub(super) fn get_ordinary_formula(&mut self, reference: &CalcValue) -> Answer {
        let at = self.cell_of(Some(reference))?;
        match self.ordinary_formula(at) {
            Some(formula) => Ok(formula),
            None => self.formula(at, true),
        }
    }

    /// GET.FORMULA: the same, always in the R1C1 form. The example workbook of Jinx, saved by Excel, holds its answers:
    /// `=@jinx.multiplyAndAdd(R[-3]C,R[-2]C,R[-1]C)`, and `=jinx.transpose(R[-4]C:R[-2]C[1])` for an array formula.
    pub(super) fn get_formula(&mut self, reference: &CalcValue) -> Answer {
        // Microsoft's reference gives `S2` as the second series of the active chart. Excel 16.0.20729 answers an empty text
        // to it and to any other text while a chart sheet is active.
        if let Some(name) = reference.as_text().map(|own| own.to_string_lossy()) {
            if crate::chart::is_chart_sheet(self.host, self.active_sheet()?) {
                return Ok(text(""));
            }
            if name.strip_prefix(['S', 's']).is_some_and(|own| own.parse::<usize>().is_ok()) {
                return Err(NO_SUCH_ITEM);
            }
        }
        let at = self.cell_of(Some(reference))?;
        self.formula(at, true)
    }

    /// FORMULA.CONVERT(formula, from A1, to A1, kind of references 1 to 4, relative to): from Microsoft's reference.
    pub(super) fn formula_convert(&mut self, operands: &[CalcValue]) -> Answer {
        use calc_fml::reference::{ReferenceNotation, ReferenceType};
        let given = self.text_of(operands.first())?.ok_or(NO_SUCH_ITEM)?;
        let body = given.strip_prefix('=').ok_or(NO_SUCH_ITEM)?;
        let mut style = |place: usize| -> Result<Option<ReferenceNotation>, Missing> {
            let Some(operand) = operands.get(place).filter(|own| !own.is_missing()) else { return Ok(None) };
            let value = self.value_of(operand)?;
            let on = value.as_logical().or_else(|| value.as_number().map(|own| own != 0.0)).ok_or(NO_SUCH_ITEM)?;
            Ok(Some(if on { ReferenceNotation::A1 } else { ReferenceNotation::R1C1 }))
        };
        let from = style(1)?.ok_or(NO_SUCH_ITEM)?;
        let to = style(2)?.unwrap_or(from);
        let kind = match self.count_of(operands.get(3))? {
            None => None,
            Some(1) => Some(ReferenceType::Absolute),
            Some(2) => Some(ReferenceType::AbsoluteRow),
            Some(3) => Some(ReferenceType::AbsoluteColumn),
            Some(4) => Some(ReferenceType::Relative),
            Some(_) => return Err(NO_SUCH_ITEM),
        };
        let at = self.cell_of(operands.get(4))?;
        calc_engine::convert_formula_reference_type(self.host.model(), body, at, from, to, kind)
            .map(|own| text(&format!("={own}"))).ok_or(NO_SUCH_ITEM)
    }

    /// GET.NOTE(cell, first character, number of characters).
    pub(super) fn get_note(&mut self, operands: &[CalcValue]) -> Answer {
        let at = self.cell_of(operands.first())?;
        let first = self.count_of(operands.get(1))?.unwrap_or(1);
        let count = self.count_of(operands.get(2))?;
        let (Ok(first), Ok(count)) = (usize::try_from(first - 1), count.map(usize::try_from).transpose()) else {
            return Err(NO_SUCH_ITEM);
        };
        let notes = self.host.model().definitions().review_notes(at.sheet());
        // A comment of a conversation keeps a note beside it for older programs, and that is what these functions see.
        let own = notes.iter().filter(|note| note.at == at);
        let note = own.clone().find(|note| note.compatibility).or_else(|| own.clone().next());
        let units: Vec<u16> = note.map(|note| note.text.encode_utf16().collect()).unwrap_or_default();
        let shown: Vec<u16> = units.into_iter().skip(first).take(count.unwrap_or(usize::MAX).min(255)).collect();
        Ok(CalcValue::text(calc_value::ExcelText::from_utf16_code_units(shown)))
    }

    /// Where a cell stands from the left and top edge of its window, in points. The window has a line of one point at
    /// its edge, then the row and column headings: GetInfoSample.xls has B2 of a sheet with 109 rows at 181.75 and 31,
    /// after a column of 161.25 and a row of 15.
    pub(super) fn from_window(&self, at: CellKey) -> Result<(f64, f64), Missing> {
        let host = self.host;
        let view = host.sheet_view(at.sheet()).unwrap_or_default();
        if view.display_zoom() != 100 {
            return Err(unmodelled("the place of a cell in a window that is zoomed"));
        }
        if view.split.is_some() {
            return Err(unmodelled("the place of a cell in a split window"));
        }
        let corner = |row: u32, column: u32| host.cell_corner(at.sheet(), row, column);
        let (top_row, left_column) = view.top_left.unwrap_or((1, 1));
        let origin = corner(top_row, left_column);
        let (mut left, mut top) = corner(at.row(), at.column());
        let (mut from_left, mut from_top) = origin;
        if let Some(frozen) = view.frozen {
            let (pane_row, pane_column) = view.pane_top_left.unwrap_or((top_row + frozen.rows(), left_column + frozen.columns()));
            let (own_row, own_column) = (top_row + frozen.rows(), left_column + frozen.columns());
            let (edge, scrolled) = (corner(own_row, own_column), corner(pane_row, pane_column));
            if at.column() >= own_column && frozen.columns() > 0 {
                left -= scrolled.0 - edge.0;
            }
            if at.row() >= own_row && frozen.rows() > 0 {
                top -= scrolled.1 - edge.1;
            }
        }
        if view.show_row_col_headers != Some(false) {
            let last = self.used(at.sheet()).map_or(1, |area| area.last().row()).max(at.row());
            let digits = last.to_string().len().max(3) as f64;
            from_left -= (digits * host.default_digit_px() + 5.0).round() * POINTS;
            from_top -= host.default_font_row_points();
        }
        // The bars of the outline's buttons: 43 pixels for groups on one level.
        let layouts = host.model().definitions().axis_layouts();
        for (axis, from) in [(Axis::Rows, &mut from_left), (Axis::Columns, &mut from_top)] {
            match layouts.outline_groups(at.sheet(), axis).iter().map(|group| group.level).max() {
                _ if view.show_outline_symbols == Some(false) => {}
                None => {}
                Some(1) => *from -= 43.0 * POINTS,
                Some(_) => return Err(unmodelled("the place of a cell beside an outline of several levels")),
            }
        }
        left -= from_left - 1.0;
        top -= from_top - 1.0;
        Ok((left, top))
    }
}

/// A number format as a person types it: without the backslashes before characters that stand for themselves, which
/// Excel adds in a file.
fn as_typed(format: &str) -> String {
    let mut typed = String::new();
    let mut quoted = false;
    let mut rest = format.chars().peekable();
    while let Some(own) = rest.next() {
        match own {
            '\\' if !quoted => match rest.next() {
                Some(plain @ ('-' | '+' | '(' | ')' | ' ')) => typed.push(plain),
                Some(other) => typed.extend(['\\', other]),
                None => typed.push('\\'),
            },
            '"' => {
                quoted = !quoted;
                typed.push('"');
            }
            own => typed.push(own),
        }
    }
    typed
}

/// The colours that stand for the window's own text and paper.
fn system_color(color: &StyleColor) -> bool {
    color.auto || matches!(color.indexed.as_deref(), Some("64" | "65"))
}

fn aligned(alignment: Option<&Alignment>, item: i64) -> Answer {
    match item {
        8 => place(&HORIZONTAL, alignment.and_then(|own| own.horizontal.as_deref()).unwrap_or("general"), 1),
        33 => Ok(CalcValue::logical(alignment.is_some_and(|own| own.wrap_text))),
        50 => place(&VERTICAL, alignment.and_then(|own| own.vertical.as_deref()).unwrap_or("bottom"), 1),
        _ => match alignment.and_then(|own| own.text_rotation.as_deref()).unwrap_or("0") {
            "0" => Ok(number(0)),
            "255" => Ok(number(1)),
            "90" => Ok(number(2)),
            "180" => Ok(number(3)),
            // Any other angle.
            _ => Ok(number(4)),
        },
    }
}
