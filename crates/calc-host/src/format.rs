//! Atomic cell formatting through the ordinary authored command and history route.
use crate::format_edges::{side_patch, strips};
use crate::{CellEdit, EdgeChange, FiniteNumber, HostState};
use calc_doc_model::{
    Border, BorderEdge, CellFormat, Fill, Font, NumberFormat, StyleColor, StyleRun, StyleTable,
};
use calc_session_types::BorderSide;
use calc_value::{CellKey, GridArea};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Built-in dates follow the existing regional date profile. The en-ZA ID 37
/// follows the Excel format reading retained by dc-971p.43; the workbook stores IDs.
pub(crate) fn builtin_formats(options: &crate::HostOptions) -> BTreeMap<u32, String> {
    let mut codes = BTreeMap::new();
    if options.time_leading_zero {
        codes.insert(20, "hh:mm".to_owned());
        codes.insert(21, "hh:mm:ss".to_owned());
    }
    if let Some(profile) = &options.locale {
        codes.extend(accounting(profile));
        codes.extend(money(profile));
        let date = profile.short_date_pattern.to_ascii_lowercase();
        codes.insert(14, date.clone());
        let hour = if options.time_leading_zero { "hh" } else { "h" };
        codes.insert(22, format!("{date} {hour}:mm"));
        if profile.id == calc_func::locale::LocaleId::EnZa {
            // Typed entries (docs/research/ww35-2026-12-05/typed-entry.tsv).
            codes.insert(15, "dd-mmm-yy".to_owned());
            codes.insert(16, "dd-mmm".to_owned());
        }
    }
    for id in 23..=81 {
        let like = calc_doc_model::number_format_like(id);
        if like != id && let Some(code) = codes.get(&like) {
            codes.insert(id, code.clone());
        }
    }
    codes
}

/// The formats 5 to 8 of amounts of money and 37 to 40 of plain numbers, whose negative numbers stand in parentheses or
/// after a minus sign.
fn money(profile: &crate::FormatProfile) -> Vec<(u32, String)> {
    let (before, after, parentheses) = currency_sign(profile);
    let mut codes = Vec::new();
    for (first, before, after) in [(5, before.as_str(), after.as_str()), (37, "", "")] {
        for (at, (digits, red)) in [("#,##0", ""), ("#,##0", "[Red]"), ("#,##0.00", ""), ("#,##0.00", "[Red]")].into_iter().enumerate() {
            codes.push((first + at as u32, if parentheses {
                format!("{before}{digits}{after}_);{red}({before}{digits}{after})")
            } else {
                format!("{before}{digits}{after};{red}-{before}{digits}{after}")
            }));
        }
    }
    codes
}

/// The formats 41 to 44 of the Comma and Currency styles, which a file often names without their codes.
fn accounting(profile: &crate::FormatProfile) -> [(u32, String); 4] {
    let (before, after, parentheses) = currency_sign(profile);
    let code = |digits: &str, places: &str, before: &str, after: &str| if parentheses {
        format!("_({before}* {digits}{after}_);_({before}* ({digits}){after};_({before}* \"-\"{places}{after}_);_(@_)")
    } else {
        format!("_-{before}* {digits}{after}_-;-{before}* {digits}{after}_-;_-{before}* \"-\"{places}{after}_-;_-@_-")
    };
    [
        (41, code("#,##0", "", "", "")),
        (42, code("#,##0", "", &before, &after)),
        (43, code("#,##0.00", "??", "", "")),
        (44, code("#,##0.00", "??", &before, &after)),
    ]
}

/// What stands before and after an amount of money, and whether negative ones stand in parentheses.
fn currency_sign(profile: &crate::FormatProfile) -> (String, String, bool) {
    use calc_func::locale::{CurrencyNegativePattern, CurrencyPlacement, CurrencySpacing, LocaleId};
    let symbol = profile.currency_symbol;
    let symbol = if symbol != "R" && symbol.chars().any(char::is_alphanumeric) { format!("\"{symbol}\"") } else { symbol.to_owned() };
    let space = if profile.currency_spacing == CurrencySpacing::None { "" } else { " " };
    let (before, after) = match profile.currency_placement {
        CurrencyPlacement::Before => (format!("{symbol}{space}"), String::new()),
        CurrencyPlacement::After => (String::new(), format!("{space}{symbol}")),
    };
    let parentheses = profile.id == LocaleId::EnUs || profile.currency_negative_pattern == CurrencyNegativePattern::Parentheses;
    (before, after, parentheses)
}

#[cfg(test)]
mod regional_format_tests {
    use super::*;
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regional_currency_never_redefines_an_imported_format() {
        let code = "R#,##0.00;[Red]-R#,##0.00".to_owned();
        let mut table = StyleTable::default();
        let custom = number_format_id(&mut table, &code).unwrap();
        assert_eq!(custom, 164);
        assert_eq!(regional_currency_id(&mut table, &code).unwrap(), 8);
        assert_eq!(regional_currency_id(&mut table, &code).unwrap(), 8);
        assert_eq!(table.number_formats.len(), 2);

        let other = "£#,##0.00;[Red]-£#,##0.00".to_owned();
        assert_eq!(regional_currency_id(&mut table, &other).unwrap(), 165);
        assert_eq!(table.number_formats[1].code, code);
        let mut imported = StyleTable::default();
        imported.cell_formats.push(CellFormat {
            number_format_id: Some(8),
            ..Default::default()
        });
        assert_eq!(regional_currency_id(&mut imported, &code).unwrap(), 164);
        assert_eq!(imported.number_format_code(0), calc_doc_model::builtin_number_format(8));
    }

    #[test]
    fn the_currency_shortcut_writes_the_regions_own_money() {
        for (locale, code) in [
            ("en-US", "$#,##0.00_);($#,##0.00)"),
            ("en-GB", "£#,##0.00;[Red]-£#,##0.00"),
            ("en-ZA", "R#,##0.00;[Red]-R#,##0.00"),
            ("de-DE", "#,##0.00 €;[Red]-#,##0.00 €"),
        ] {
            let profile = crate::FormatProfile::for_culture(locale).unwrap();
            assert_eq!(currency_format_of(&profile).as_deref(), Some(code), "{locale}");
        }
        let euros = crate::FormatProfile::for_culture("fr-FR").unwrap();
        assert_eq!(regional_currency(&euros, false).as_deref(), Some("#,##0 €;[Red]-#,##0 €"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn builtins_follow_the_profile_and_declared_codes_win() {
        let mut table = StyleTable::default();
        table.cell_formats = [14, 22, 37]
            .into_iter()
            .map(|id| CellFormat {
                number_format_id: Some(id),
                ..Default::default()
            })
            .collect();
        for (locale, date) in [
            ("en-US", "m/d/yyyy"),
            ("en-GB", "dd/mm/yyyy"),
            ("en-ZA", "yyyy/mm/dd"),
            ("de-DE", "dd.mm.yyyy"),
        ] {
            let profile = crate::FormatProfile::for_culture(locale).unwrap();
            let codes = builtin_formats(&crate::HostOptions { locale: Some(profile), ..Default::default() });
            let code = |style| {
                table.number_format_code_with(style, |id| codes.get(&id).map(String::as_str))
            };
            assert_eq!(code(0), Some(date));
            assert_eq!(code(1), Some(format!("{date} h:mm").as_str()));
            if locale == "en-ZA" {
                let profile = profile.with_separators(".", " ").unwrap();
                let system = calc_func::locale::DateSystem::System1900;
                assert_eq!(
                    calc_func::cell_text(
                        &profile,
                        system,
                        &calc_value::CalcValue::number(45234.567),
                        code(0).unwrap()
                    ),
                    Ok("2023/11/04".into())
                );
                assert_eq!(
                    calc_func::cell_text(
                        &profile,
                        system,
                        &calc_value::CalcValue::number(45234.567),
                        code(2).unwrap()
                    ),
                    Ok("45 235".into())
                );
                assert_eq!(
                    calc_func::cell_text(
                        &profile,
                        system,
                        &calc_value::CalcValue::number(-45234.567),
                        code(2).unwrap()
                    ),
                    Ok("-45 235".into())
                );
            }
        }
        let profile = crate::FormatProfile::for_culture("en-ZA").unwrap();
        let codes = builtin_formats(&crate::HostOptions { locale: Some(profile), ..Default::default() });
        table.number_formats.push(NumberFormat {
            id: 14,
            code: "yyyy-mm".into(),
        });
        assert_eq!(
            table.number_format_code_with(0, |id| codes.get(&id).map(String::as_str)),
            Some("yyyy-mm")
        );
        assert_eq!(table.cell_formats[0].number_format_id, Some(14));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn entered_cells_resolve_locale_builtins_through_the_application_host() {
        use crate::{
            HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest,
            SkinIntent,
        };
        let profile = crate::FormatProfile::for_culture("en-ZA")
            .unwrap()
            .with_separators(".", " ")
            .unwrap();
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(crate::blank_package())),
            &OpenPolicy::default(),
            HostOptions {
                locale: Some(profile),
                ..Default::default()
            },
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        let at = [
            CellKey::new(sheet, 5, 7).unwrap(),
            CellKey::new(sheet, 7, 7).unwrap(),
        ];
        let mut table = (**book.host().styles()).clone();
        let first = table.cell_formats.len() as u32;
        table
            .cell_formats
            .extend([14, 37].into_iter().map(|id| CellFormat {
                number_format_id: Some(id),
                apply_number_format: true,
                ..Default::default()
            }));
        let receipt = book.dispatch(SkinIntent::Edit {
            edits: vec![
                CellEdit::Styles(Arc::new(table)),
                CellEdit::SetFormat {
                    at: at[0],
                    format: Some(first),
                },
                CellEdit::SetFormat {
                    at: at[1],
                    format: Some(first + 1),
                },
            ],
        });
        assert!(receipt.accepted(), "{:?}", receipt.error);
        for at in at {
            let receipt = book.dispatch(SkinIntent::EnterCell {
                at,
                text: "45234.567".into(),
            });
            assert!(receipt.accepted(), "{:?}", receipt.error);
        }
        let projected =
            crate::project(book.host(), &ProjectionRequest { cells: at.to_vec() }).unwrap();
        for (cell, expected) in projected.cells().iter().zip(["2023/11/04", "45 235"]) {
            let ProjectedValue::Literal(value) = cell.value() else {
                panic!("Entered value must retain literal provenance")
            };
            assert_eq!(value.as_number(), Some(45234.567));
            let code = book.host().number_format(cell.at()).unwrap();
            assert_eq!(
                calc_func::cell_text(
                    book.host().options().locale.as_ref().unwrap(),
                    calc_func::locale::DateSystem::System1900,
                    value,
                    code
                ),
                Ok(expected.into())
            );
        }
        assert_eq!(
            book.host().styles().cell_formats[first as usize].number_format_id,
            Some(14)
        );
        assert_eq!(
            book.host().styles().cell_formats[first as usize + 1].number_format_id,
            Some(37)
        );
    }
}

/// None leaves the property alone; empty colours mean automatic font colour or no fill.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormatPatch {
    /// Excel number format code.
    pub number_format: Option<String>,
    /// The number format is the region's currency with red negatives, which uses Excel's own slot for it when the workbook has no conflicting definition.
    pub regional_red_currency: bool,
    /// Horizontal alignment keyword.
    pub horizontal: Option<String>,
    /// Vertical alignment keyword.
    pub vertical: Option<String>,
    /// Wrap long text onto multiple lines.
    pub wrap: Option<bool>,
    /// Shrink text to fit the cell width.
    pub shrink: Option<bool>,
    /// Text rotation from -90 to 90 degrees, or 255 for stacked text.
    pub rotation: Option<i16>,
    /// Indentation level from 0 through 250.
    pub indent: Option<u16>,
    /// Levels to add to the indentation each cell has, or with a negative number to take away.
    pub indent_step: Option<i16>,
    /// Automatically indent distributed text as Excel's `Range.AddIndent` does.
    pub justify_last_line: Option<bool>,
    /// The direction of the text: 1 from left to right, 2 from right to left, 0 by the text itself.
    pub reading_order: Option<u8>,
    /// Font family name.
    pub font_name: Option<String>,
    /// The theme font it follows: `major`, `minor` or `none`. The font's name becomes that font's.
    pub font_scheme: Option<&'static str>,
    /// Font size in points, encoded as text.
    pub font_size: Option<String>,
    /// Enable or disable bold text.
    pub bold: Option<bool>,
    /// Enable or disable italics.
    pub italic: Option<bool>,
    /// Enable or disable underlining.
    pub underline: Option<bool>,
    /// Underline style keyword.
    pub underline_style: Option<String>,
    /// Enable or disable strikethrough.
    pub strike: Option<bool>,
    /// Format Cells' Superscript and Subscript boxes (the font's `vertAlign`): turning one on turns the other off, as
    /// Excel's dialog does; turning one off leaves a different setting alone.
    pub superscript: Option<bool>,
    /// Enable or disable subscript. Enabling it clears superscript.
    pub subscript: Option<bool>,
    /// Six-digit RGB font color, optionally prefixed with a hash. An empty string selects automatic color.
    pub font_color: Option<String>,
    /// Font color as an OOXML workbook palette index, from 8 through 63.
    pub font_color_indexed: Option<u8>,
    /// Font color as a SpreadsheetML theme color index, from 0 through 11.
    pub font_color_theme: Option<u8>,
    /// Tint of the font color, from -1 to 1.
    pub font_tint: Option<FiniteNumber>,
    /// Six-digit RGB fill color, optionally prefixed with a hash. An empty string clears the fill.
    pub fill: Option<String>,
    /// Interior pattern and colours, as Format Cells' Fill tab sets them.
    pub interior: Option<InteriorPatch>,
    /// Replacement settings for the four outer border edges.
    pub borders: Option<BorderPatch>,
    /// Apply the named cell style at this position of the style table's `cellStyleXfs`, replacing direct formatting.
    pub style: Option<u32>,
    /// Changes to single border edges, as `Range.Borders` makes them.
    pub edges: Option<crate::EdgesPatch>,
    /// Format Cells' Protection tab: whether the cells are locked (`Range.Locked`).
    pub locked: Option<bool>,
    /// Format Cells' Protection tab: whether a protected sheet hides the cells' formulas (`Range.FormulaHidden`).
    pub hidden: Option<bool>,
    /// Whether the cell's text was entered with an apostrophe (`Range.PrefixCharacter`). An entry sets it, no dialog.
    pub quote_prefix: Option<bool>,
    /// Whether the cell shows its TRUE or FALSE as a checkbox (Insert > Checkbox).
    pub checkbox: Option<bool>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Changes to a cell fill. A colour set on a cell without a pattern makes the fill solid, as in Excel.
pub struct InteriorPatch {
    /// OOXML pattern type keyword (`none`, `solid`, `darkGray`, ...).
    pub pattern: Option<String>,
    /// Cell colour: the solid colour, or the background behind a pattern.
    pub color: Option<FillColor>,
    /// Colour of the pattern's marks. On a solid fill Excel retains it separately from the visible colour.
    pub pattern_color: Option<FillColor>,
    /// Tint of the cell colour, from -1 to 1.
    pub tint: Option<FiniteNumber>,
    /// Tint of the pattern colour, from -1 to 1.
    pub pattern_tint: Option<FiniteNumber>,
    /// A gradient in place of the pattern.
    pub gradient: Option<calc_doc_model::GradientFill>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
/// A fill colour choice.
pub enum FillColor {
    /// Six-digit RGB, optionally prefixed with a hash.
    Rgb(String),
    /// OOXML workbook palette index, 8 through 63.
    Indexed(u8),
    /// SpreadsheetML theme color index, 0 through 11.
    Theme(u8),
    /// Automatic colour.
    Automatic,
}
impl FillColor {
    pub(crate) fn style(&self) -> Result<Option<StyleColor>, String> {
        Ok(match self {
            Self::Rgb(v) => color(v)?,
            Self::Indexed(i) if (8..=63).contains(i) => Some(StyleColor {
                indexed: Some(i.to_string()),
                ..Default::default()
            }),
            Self::Indexed(_) => {
                return Err("Choose one fill color from the workbook palette".into());
            }
            Self::Theme(i) if *i <= 11 => Some(StyleColor {
                theme: Some(i.to_string()),
                ..Default::default()
            }),
            Self::Theme(_) => {
                return Err("Choose one fill color from the workbook theme".into());
            }
            Self::Automatic => None,
        })
    }
}
const PATTERNS: [&str; 19] = [
    "none",
    "solid",
    "mediumGray",
    "darkGray",
    "lightGray",
    "darkHorizontal",
    "darkVertical",
    "darkDown",
    "darkUp",
    "darkGrid",
    "darkTrellis",
    "lightHorizontal",
    "lightVertical",
    "lightDown",
    "lightUp",
    "lightGrid",
    "lightTrellis",
    "gray125",
    "gray0625",
];
#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Replacement border style and color. Each `false` flag clears its edge.
pub struct BorderPatch {
    /// Apply the patch to the left edge.
    pub left: bool,
    /// Apply the patch to the right edge.
    pub right: bool,
    /// Apply the patch to the top edge.
    pub top: bool,
    /// Apply the patch to the bottom edge.
    pub bottom: bool,
    /// Excel border style keyword.
    pub style: String,
    /// Six-digit RGB border color, optionally prefixed with a hash. An empty string uses automatic color.
    pub color: String,
}

pub(crate) fn color(value: &str) -> Result<Option<StyleColor>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    let rgb = value.strip_prefix('#').unwrap_or(value);
    if rgb.len() != 6 || !rgb.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Use a six-digit RGB colour".into());
    }
    Ok(Some(StyleColor {
        rgb: Some(format!("FF{}", rgb.to_ascii_uppercase())),
        ..Default::default()
    }))
}
impl FormatPatch {
    /// Whether it says something of the font.
    fn names_font(&self) -> bool {
        self.font_name.is_some() || self.font_scheme.is_some() || self.font_size.is_some() || self.bold.is_some() || self.italic.is_some()
            || self.underline.is_some() || self.underline_style.is_some() || self.strike.is_some() || self.superscript.is_some() || self.subscript.is_some()
            || self.font_color.is_some() || self.font_color_indexed.is_some() || self.font_color_theme.is_some() || self.font_tint.is_some()
    }

    /// Check that the patch can be applied using the supported cell-format values.
    pub fn validate(&self) -> Result<(), String> {
        if self.number_format.as_ref().is_some_and(|s| {
            s.is_empty() || s.encode_utf16().count() > 255 || s.chars().any(char::is_control)
        }) {
            return Err("Use a number format of 1 to 255 characters".into());
        }
        if self.number_format.as_ref().is_some_and(|code| calc_func::format_sections(code).len() > 4) {
            return Err("Use a number format of at most four sections".into());
        }
        if self.horizontal.as_deref().is_some_and(|s| {
            !matches!(
                s,
                "general"
                    | "left"
                    | "center"
                    | "right"
                    | "fill"
                    | "justify"
                    | "centerContinuous"
                    | "distributed"
            )
        }) {
            return Err("Choose a horizontal alignment".into());
        }
        if self
            .vertical
            .as_deref()
            .is_some_and(|s| !matches!(s, "top" | "center" | "bottom" | "justify" | "distributed"))
        {
            return Err("Choose a vertical alignment".into());
        }
        if self
            .rotation
            .is_some_and(|n| n != 255 && !(-90..=90).contains(&n))
            || self.indent.is_some_and(|n| n > MAX_INDENT)
        {
            return Err(
                "Rotation must be -90 to 90 degrees or stacked text; indent 0 to 250".into(),
            );
        }
        if self.font_name.as_ref().is_some_and(|s| {
            s.trim().is_empty() || s.encode_utf16().count() > 255 || s.chars().any(char::is_control)
        }) {
            return Err("Use a font family of 1 to 255 characters".into());
        }
        if self.font_size.as_ref().is_some_and(|s| {
            s.parse::<f64>()
                .map_or(true, |n| !n.is_finite() || !(1.0..=409.0).contains(&n))
        }) {
            return Err("Font size must be 1 to 409 points".into());
        }
        if self
            .underline_style
            .as_deref()
            .is_some_and(|v| !matches!(v, "none" | "single" | "double" | "singleAccounting" | "doubleAccounting"))
        {
            return Err("Choose an underline style".into());
        }
        if let (Some(on), Some(kind)) = (self.underline, self.underline_style.as_deref()) {
            if on != (kind != "none") {
                return Err("The underline choices disagree".into());
            }
        }
        if self.superscript == Some(true) && self.subscript == Some(true) {
            return Err("Superscript and subscript cannot both be on".into());
        }
        if let Some(i) = &self.interior {
            if i.pattern.as_deref().is_some_and(|p| !PATTERNS.contains(&p)) {
                return Err("Choose a fill pattern".into());
            }
            for c in [&i.color, &i.pattern_color].into_iter().flatten() {
                c.style()?;
            }
        }
        let (interior_tint, pattern_tint) = self
            .interior
            .as_ref()
            .map(|interior| (interior.tint, interior.pattern_tint))
            .unwrap_or_default();
        if [self.font_tint, interior_tint, pattern_tint]
            .into_iter()
            .flatten()
            .any(|tint| !(-1.0..=1.0).contains(&tint.get()))
        {
            return Err("The specified tint is out of range".into());
        }
        if let Some(e) = &self.edges {
            for c in [
                &e.left,
                &e.right,
                &e.top,
                &e.bottom,
                &e.diagonal_up,
                &e.diagonal_down,
            ]
            .into_iter()
            .flatten()
            .filter_map(|c| c.color.as_ref())
            {
                c.style()?;
            }
        }
        for c in [&self.font_color, &self.fill].into_iter().flatten() {
            color(c)?;
        }
        if self
            .font_color_indexed
            .is_some_and(|index| self.font_color.is_some() || !(8..=63).contains(&index))
        {
            return Err("Choose one font color from the workbook palette".into());
        }
        if self.font_color_theme.is_some_and(|index| {
            index > 11 || self.font_color.is_some() || self.font_color_indexed.is_some()
        }) {
            return Err("Choose one font color from the workbook theme".into());
        }
        if let Some(b) = &self.borders {
            if !matches!(
                b.style.as_str(),
                "thin"
                    | "medium"
                    | "thick"
                    | "double"
                    | "dotted"
                    | "dashed"
                    | "dashDot"
                    | "dashDotDot"
                    | "mediumDashed"
                    | "mediumDashDot"
                    | "mediumDashDotDot"
                    | "slantDashDot"
                    | "hair"
            ) {
                return Err("Choose a border line style".into());
            }
            color(&b.color)?;
        }
        Ok(())
    }
}
pub(crate) fn defaults(table: &mut StyleTable) {
    if table.fonts.is_empty() {
        // The font the workbook has had so far: the first format must not give the other cells a new one.
        let (name, size) = crate::facts::default_font(table).map_or((None, None), |(name, size)| (Some(name.into()), Some(size.to_string())));
        table.fonts.push(Font { name, size, ..Default::default() });
    }
    if table.fills.is_empty() {
        table.fills.extend([
            Fill {
                pattern_type: Some("none".into()),
                ..Default::default()
            },
            Fill {
                pattern_type: Some("gray125".into()),
                ..Default::default()
            },
        ]);
    }
    if table.borders.is_empty() {
        table.borders.push(Border::default());
    }
    if table.cell_style_formats.is_empty() {
        table.cell_style_formats.push(CellFormat::default());
    }
    if table.cell_formats.is_empty() {
        table.cell_formats.push(CellFormat {
            font_id: Some(0),
            fill_id: Some(0),
            border_id: Some(0),
            xf_id: Some(0),
            ..Default::default()
        });
    }
}

/// The ID of number format `code` in `table`: Excel's built-in ID when the code is one, an existing custom one, or a
/// new custom format appended after the highest ID.
pub(crate) fn number_format_id(table: &mut StyleTable, code: &String) -> Result<u32, String> {
    let id = (0..=163)
        .find(|id| {
            calc_doc_model::builtin_number_format(*id).is_some_and(|c| {
                c == code
                    || c.eq_ignore_ascii_case("general") && code.eq_ignore_ascii_case("general")
            })
        })
        .or_else(|| {
            table
                .number_formats
                .iter()
                .find(|n| &n.code == code)
                .map(|n| n.id)
        });
    let id = match id {
        Some(id) => id,
        None => {
            let id = table
                .number_formats
                .iter()
                .map(|n| n.id)
                .max()
                .unwrap_or(163)
                .max(163)
                .checked_add(1)
                .ok_or("No number format IDs remain")?;
            table.number_formats.push(NumberFormat {
                id,
                code: code.clone(),
            });
            id
        }
    };
    Ok(id)
}

/// The region's currency format with red negatives. Excel writes `R#,##0;[Red]-R#,##0` in the South African
/// region (docs/research/ww35-2026-12-05/typed-entry.tsv) and `$#,##0_);[Red]($#,##0)` in the American one
/// (ECMA-376 Part 1, 18.8.30, formats 6 and 8). `None` for a region whose symbol follows the amount or stands
/// apart from it: Excel's format there is not recorded.
pub(crate) fn regional_currency(profile: &crate::FormatProfile, decimals: bool) -> Option<String> {
    use calc_func::locale::{CurrencyNegativePattern, CurrencyPlacement, CurrencySpacing, LocaleId};
    let amount = format!("{}{}", profile.currency_symbol, if decimals { "#,##0.00" } else { "#,##0" });
    if profile.id == LocaleId::EnUs {
        return Some(format!("{amount}_);[Red]({amount})"));
    }
    // After the amount and apart from it: `#,##0 €;[Red]-#,##0 €` in German and in French
    // (docs/research/locale-regions-2026-12-23, regions.tsv, the entry `5 €`).
    if profile.currency_placement == CurrencyPlacement::After
        && profile.currency_spacing != CurrencySpacing::None
        && profile.currency_symbol == "€"
        && profile.currency_negative_pattern == CurrencyNegativePattern::LeadingMinus
    {
        let amount = format!("{} €", if decimals { "#,##0.00" } else { "#,##0" });
        return Some(format!("{amount};[Red]-{amount}"));
    }
    (profile.currency_placement == CurrencyPlacement::Before
        && profile.currency_spacing == CurrencySpacing::None
        && profile.currency_negative_pattern == CurrencyNegativePattern::LeadingMinus)
        .then(|| format!("{amount};[Red]-{amount}"))
}

/// The format that Ctrl+Shift+$ gives for Windows' currency settings: LOCALE_ICURRENCY says how a positive amount is
/// written and LOCALE_INEGCURR, on its own, how a negative one is.
pub fn currency_format(symbol: &str, positive: u32, negative: u32) -> Option<String> {
    // Keep format metacharacters and date/time letters in an override literal.
    let symbol = match symbol {
        "" => return None,
        "$" | "£" | "€" | "¥" | "R" => symbol.to_owned(),
        _ if symbol.contains('"') || symbol.chars().any(char::is_control) => return None,
        _ => format!("\"{symbol}\""),
    };
    // Substitute the symbol last so an override cannot change the template.
    let positive = *["$n", "n$", "$ n", "n $"].get(positive as usize)?;
    let negative = *[
        "($n)", "-$n", "$-n", "$n-", "(n$)", "-n$", "n-$", "n$-",
        "-n $", "-$ n", "n $-", "$ n-", "$ -n", "n- $", "($ n)", "(n $)",
    ].get(negative as usize)?;
    let separator = if negative.starts_with('(') { "_);" } else { ";[Red]" };
    Some(format!("{positive}{separator}{negative}").replace('n', "#,##0.00").replace('$', &symbol))
}

/// [`currency_format`] as the region writes amounts, where the computer has no settings of its own.
pub fn currency_format_of(profile: &crate::FormatProfile) -> Option<String> {
    use calc_func::locale::{CurrencyNegativePattern::*, CurrencyPlacement::*, CurrencySpacing};
    let apart = profile.currency_spacing != CurrencySpacing::None;
    let (positive, negative) = match (profile.currency_placement, apart, profile.currency_negative_pattern) {
        (Before, false, how) => (0, match how { Parentheses => 0, LeadingMinus => 1, MinusOnAmount => 2, TrailingMinus => 3 }),
        (Before, true, how) => (2, match how { Parentheses => 14, LeadingMinus => 9, MinusOnAmount => 12, TrailingMinus => 11 }),
        (After, false, how) => (1, match how { Parentheses => 4, LeadingMinus | MinusOnAmount => 5, TrailingMinus => 7 }),
        (After, true, how) => (3, match how { Parentheses => 15, LeadingMinus | MinusOnAmount => 8, TrailingMinus => 10 }),
    };
    currency_format(profile.currency_symbol, positive, negative)
}

/// Excel stores the regional currency with red negatives as number format 6
/// without decimals and 8 with two (calc-engine fixtures dc_10y and l3). A custom format
/// with the same text can be read back differently, e.g. an escaped R.
/// Never change an existing format or introduce a new definition for an
/// ID an imported cell or style already references.
fn regional_currency_id(table: &mut StyleTable, code: &String) -> Result<u32, String> {
    let slot = if code.contains("0.0") { 8 } else { 6 };
    if let Some(format) = table.number_formats.iter().find(|f| f.id == slot) {
        if &format.code == code {
            return Ok(slot);
        }
    } else if !table.cell_formats.iter().chain(&table.cell_style_formats)
        .any(|xf| xf.number_format_id == Some(slot))
        && !table.differential_formats.iter().any(|d| d.number_format.as_ref().is_some_and(|f| f.id == slot))
    {
        table.number_formats.push(NumberFormat { id: slot, code: code.clone() });
        return Ok(slot);
    }
    number_format_id(table, code)
}

/// Resolve one style without changing the table's imported records. Derivations retain the
/// source index so the codec can copy unknown XML fields into the appended record.
pub fn patched_style(
    table: &mut StyleTable,
    index: u32,
    patch: &FormatPatch,
) -> Result<u32, String> {
    patch.validate()?;
    defaults(table);
    let original = table
        .cell_formats
        .get(index as usize)
        .ok_or("The source cell format is unavailable")?
        .clone();
    let mut xf = original.clone();
    if let Some(style) = patch.style {
        let base = table
            .cell_style_formats
            .get(style as usize)
            .ok_or("The cell style is unavailable")?
            .clone();
        // What the style leaves out stays as the cell has it, and is the cell's own from now on.
        let own = original.xf_id.and_then(|id| table.cell_style_formats.get(id as usize)).cloned().unwrap_or_default();
        let kept = |sets: bool, style: Option<u32>, cell: Option<u32>, before: Option<u32>| {
            if sets { style } else { cell.or(before) }
        };
        xf = CellFormat {
            number_format_id: kept(base.apply_number_format, base.number_format_id, original.number_format_id, own.number_format_id),
            font_id: kept(base.apply_font, base.font_id, original.font_id, own.font_id),
            fill_id: kept(base.apply_fill, base.fill_id, original.fill_id, own.fill_id),
            border_id: kept(base.apply_border, base.border_id, original.border_id, own.border_id),
            alignment: if base.apply_alignment { base.alignment.clone() } else { original.alignment.clone().or(own.alignment) },
            protection: if base.apply_protection { base.protection.clone() } else { original.protection.clone().or(own.protection) },
            xf_id: Some(style),
            // The apostrophe belongs to the entry, not to the look.
            quote_prefix: original.quote_prefix,
            checkbox: original.checkbox,
            pivot_button: false,
            ..base.clone()
        };
        // What comes from the style follows it when the style is changed (dc-lj4j5).
        xf.apply_number_format = !base.apply_number_format && xf.number_format_id.is_some();
        xf.apply_font = !base.apply_font && xf.font_id.is_some();
        xf.apply_fill = !base.apply_fill && xf.fill_id.is_some();
        xf.apply_border = !base.apply_border && xf.border_id.is_some();
        xf.apply_alignment = !base.apply_alignment && xf.alignment.is_some();
        xf.apply_protection = !base.apply_protection && xf.protection.is_some();
    }
    let parent = xf
        .xf_id
        .and_then(|id| table.cell_style_formats.get(id as usize))
        .cloned()
        .unwrap_or_default();
    if let Some(code) = &patch.number_format {
        let id = if patch.regional_red_currency {
            regional_currency_id(table, code)?
        } else {
            number_format_id(table, code)?
        };
        xf.number_format_id = Some(id);
        xf.apply_number_format = true;
    }
    if let Some(quoted) = patch.quote_prefix {
        xf.quote_prefix = quoted;
    }
    if let Some(checkbox) = patch.checkbox {
        xf.checkbox = checkbox;
    }
    let mut a = xf
        .alignment
        .clone()
        .or(parent.alignment)
        .unwrap_or_default();
    let before = a.clone();
    if let Some(v) = &patch.horizontal {
        a.horizontal = Some(v.clone());
    }
    if let Some(v) = &patch.vertical {
        a.vertical = Some(v.clone());
    }
    if let Some(v) = patch.wrap {
        a.wrap_text = v;
    }
    if let Some(v) = patch.shrink {
        a.shrink_to_fit = v;
    }
    if let Some(v) = patch.rotation {
        a.text_rotation = Some(if v < 0 { 90 - v } else { v }.to_string());
    }
    if let Some(v) = patch.indent {
        a.indent = Some(v.to_string());
    }
    if let Some(step) = patch.indent_step {
        let level = indent_level(&a)?;
        a.indent = Some(level.saturating_add_signed(step).min(MAX_INDENT).to_string());
    }
    if let Some(v) = patch.justify_last_line {
        a.justify_last_line = v;
    }
    if let Some(v) = patch.reading_order {
        a.reading_order = Some(v).filter(|order| *order != 0);
    }
    if a != before {
        xf.alignment = Some(a);
        xf.apply_alignment = true;
    }
    if let Some(locked) = patch.locked {
        let mut protection = xf
            .protection
            .clone()
            .or(parent.protection.clone())
            .unwrap_or_default();
        if protection.locked.unwrap_or(true) != locked {
            protection.locked = Some(locked);
            xf.protection = Some(protection);
            xf.apply_protection = true;
        }
    }
    if let Some(hidden) = patch.hidden {
        let mut protection = xf
            .protection
            .clone()
            .or(parent.protection.clone())
            .unwrap_or_default();
        if protection.hidden.unwrap_or(false) != hidden {
            protection.hidden = Some(hidden);
            xf.protection = Some(protection);
            xf.apply_protection = true;
        }
    }
    let source = xf.font_id.or(parent.font_id).unwrap_or(0);
    let before = table
        .fonts
        .get(source as usize)
        .ok_or("The source font is unavailable")?;
    let font = apply_font_patch(before, patch)?;
    if &font != before {
        xf.font_id = Some(record(&mut table.fonts, &mut table.sources.fonts, source, font)?);
        xf.apply_font = true;
    }
    if let Some(v) = &patch.fill {
        let source = xf.fill_id.or(parent.fill_id).unwrap_or(0);
        let before = table
            .fills
            .get(source as usize)
            .ok_or("The source fill is unavailable")?;
        let fill = Fill {
            gradient: None,
            pattern_type: Some(if v.is_empty() { "none" } else { "solid" }.into()),
            fg_color: color(v)?,
            bg_color: None,
            other_children: Vec::new(),
        };
        if &fill != before {
            xf.fill_id = Some(record(&mut table.fills, &mut table.sources.fills, source, fill)?);
            xf.apply_fill = true;
        }
    }
    if let Some(i) = &patch.interior {
        let source = xf.fill_id.or(parent.fill_id).unwrap_or(0);
        let before = table
            .fills
            .get(source as usize)
            .ok_or("The source fill is unavailable")?;
        let fill = interior_fill(before, i)?;
        if &fill != before {
            xf.fill_id = Some(record(&mut table.fills, &mut table.sources.fills, source, fill)?);
            xf.apply_fill = true;
        }
    }
    if let Some(v) = &patch.borders {
        let source = xf.border_id.or(parent.border_id).unwrap_or(0);
        let mut border = table
            .borders
            .get(source as usize)
            .ok_or("The source border is unavailable")?
            .clone();
        let before = border.clone();
        let edge = |on| -> Result<Option<BorderEdge>, String> {
            Ok(if on {
                Some(BorderEdge {
                    style: Some(v.style.clone()),
                    color: color(&v.color)?,
                })
            } else {
                None
            })
        };
        border.left = edge(v.left)?;
        border.right = edge(v.right)?;
        border.top = edge(v.top)?;
        border.bottom = edge(v.bottom)?;
        if border != before {
            xf.border_id = Some(record(&mut table.borders, &mut table.sources.borders, source, border)?);
            xf.apply_border = true;
        }
    }
    if let Some(e) = &patch.edges {
        let source = xf.border_id.or(parent.border_id).unwrap_or(0);
        let mut border = table
            .borders
            .get(source as usize)
            .ok_or("The source border is unavailable")?
            .clone();
        let before = border.clone();
        crate::format_edges::apply(&mut border, e)?;
        if border != before {
            xf.border_id = Some(record(&mut table.borders, &mut table.sources.borders, source, border)?);
            xf.apply_border = true;
        }
    }
    // What a person or a macro gave a cell with a named style is the cell's own, also where the style says the same: it
    // stays when the style is changed (Excel 16.0.20729).
    if patch.style.is_none() && xf.xf_id.is_some_and(|id| id != 0) {
        xf.apply_number_format |= patch.number_format.is_some();
        xf.apply_font |= patch.names_font();
        xf.apply_fill |= patch.fill.is_some() || patch.interior.is_some();
    }
    if xf == original {
        return Ok(index);
    }
    record(&mut table.cell_formats, &mut table.sources.cell_formats, index, xf)
}

/// The number of `wanted`, which was made from the record `source`: a record from the same origin that says the same, or a
/// new one. A macro that formats cells one by one would otherwise make a record for each of them, and every edit copies
/// the table.
fn record<T: PartialEq>(records: &mut Vec<T>, sources: &mut BTreeMap<u32, u32>, source: u32, wanted: T) -> Result<u32, String> {
    // What the file says of a record beside the model comes from its origin.
    let origin = |mut id: u32| {
        while let Some(from) = sources.get(&id).filter(|from| **from < id) {
            id = *from;
        }
        id
    };
    let own = origin(source);
    let held = records.iter().enumerate().find(|(id, record)| **record == wanted && origin(*id as u32) == own).map(|(id, _)| id);
    if let Some(id) = held {
        return Ok(id as u32);
    }
    let id = u32::try_from(records.len()).map_err(|_| "Too many formats")?;
    records.push(wanted);
    sources.insert(id, source);
    Ok(id)
}

pub(crate) fn apply_font_patch(before: &Font, patch: &FormatPatch) -> Result<Font, String> {
    let mut font = before.clone();
    if let Some(v) = &patch.font_name {
        font.name = Some(v.clone());
        font.scheme = None;
    }
    if let Some(v) = patch.font_scheme {
        font.scheme = (v != "none").then(|| v.to_owned());
    }
    if let Some(v) = &patch.font_size {
        font.size = Some(v.clone());
    }
    if let Some(v) = patch.bold {
        font.bold = v;
    }
    if let Some(v) = patch.italic {
        font.italic = v;
    }
    if let Some(v) = patch.underline {
        font.underline = v.then(|| "single".into());
    }
    if let Some(v) = &patch.underline_style {
        font.underline = (v != "none").then(|| v.clone());
    }
    if let Some(v) = patch.strike {
        font.strike = v;
    }
    for (value, name) in [
        (patch.superscript, "superscript"),
        (patch.subscript, "subscript"),
    ] {
        match value {
            Some(true) => font.vert_align = Some(name.into()),
            Some(false) if font.vert_align.as_deref() == Some(name) => font.vert_align = None,
            _ => {}
        }
    }
    if let Some(v) = &patch.font_color {
        font.color = color(v)?;
    } else if let Some(index) = patch.font_color_indexed {
        font.color = Some(StyleColor {
            indexed: Some(index.to_string()),
            ..Default::default()
        });
    } else if let Some(index) = patch.font_color_theme {
        // A new theme colour drops the old tint, as Excel does (mac1-answers-2 steps 10 and 25).
        font.color = Some(StyleColor {
            theme: Some(index.to_string()),
            ..Default::default()
        });
    }
    if let Some(tint) = patch.font_tint {
        apply_color_tint(font.color.as_mut(), tint)?;
    }
    Ok(font)
}

pub(crate) fn apply_color_tint(color: Option<&mut StyleColor>, tint: FiniteNumber) -> Result<(), String> {
    if tint.get() == 0.0 {
        if let Some(color) = color {
            color.tint = None;
        }
        return Ok(());
    }
    let color = color
        .filter(|color| color.rgb.is_some() || color.theme.is_some())
        .ok_or("A nonzero tint needs an RGB or theme colour")?;
    color.tint = Some(tint.get().to_string());
    Ok(())
}

pub(crate) fn interior_fill(before: &Fill, patch: &InteriorPatch) -> Result<Fill, String> {
    if let Some(gradient) = &patch.gradient {
        return Ok(Fill { gradient: Some(gradient.clone()), ..Fill::default() });
    }
    let mut fill = before.clone();
    // A pattern or a plain color takes the place of a gradient.
    if patch.pattern.is_some() || patch.color.is_some() || patch.pattern_color.is_some() {
        fill.gradient = None;
    }
    let kind = |f: &Fill| f.pattern_type.clone().unwrap_or_else(|| "none".into());
    if let Some(pattern) = &patch.pattern {
        let old = kind(&fill);
        match (old.as_str(), pattern.as_str()) {
            (_, "none") => {
                fill.fg_color = None;
                fill.bg_color = None;
            }
            ("none", _) => {}
            ("solid", "solid") => {}
            // Solid fills store the cell colour in the foreground, and patterned fills in the background.
            ("solid", _) | (_, "solid") => std::mem::swap(&mut fill.fg_color, &mut fill.bg_color),
            _ => {}
        }
        fill.pattern_type = Some(pattern.clone());
    }
    if let Some(c) = &patch.color {
        // A new colour, theme or RGB, drops the old tint, as Excel does (mac1-answers-2 steps 10 and 25).
        let c = match c {
            // The window's own color: without one, a solid fill is black in the file.
            FillColor::Automatic if matches!(kind(&fill).as_str(), "none" | "solid") => Some(StyleColor { indexed: Some("65".into()), ..Default::default() }),
            c => c.style()?,
        };
        match kind(&fill).as_str() {
            "none" => {
                fill.pattern_type = Some("solid".into());
                fill.fg_color = c;
            }
            "solid" => fill.fg_color = c,
            _ => fill.bg_color = c,
        }
    }
    if let Some(c) = &patch.pattern_color {
        if kind(&fill) == "none" {
            fill.pattern_type = Some("solid".into());
        }
        match kind(&fill).as_str() {
            "solid" => fill.bg_color = c.style()?,
            _ => fill.fg_color = c.style()?,
        }
    }
    if let Some(tint) = patch.tint.filter(|_| fill.gradient.is_none()) {
        // A gradient has its colors in its stops; the tint of the fill says nothing (Excel 16.0.20729).
        let color = match kind(&fill).as_str() {
            "solid" => fill.fg_color.as_mut(),
            "none" => None,
            _ => fill.bg_color.as_mut(),
        };
        apply_color_tint(color, tint)?;
    }
    if let Some(tint) = patch.pattern_tint.filter(|_| fill.gradient.is_none()) {
        let color = match kind(&fill).as_str() {
            "solid" => fill.bg_color.as_mut(),
            "none" => None,
            _ => fill.fg_color.as_mut(),
        };
        apply_color_tint(color, tint)?;
    }
    Ok(fill)
}

/// Resolve the direct or inherited border record of a cell format.
pub fn border_for_style(styles: &StyleTable, style: u32) -> Result<Option<&Border>, String> {
    let format = styles.cell_formats.get(style as usize);
    if format.is_none() && style != 0 {
        return Err(format!("Cell format {style} is unavailable"));
    }
    let border = format.and_then(|format| {
        format.border_id.or_else(|| {
            styles
                .cell_style_formats
                .get(format.xf_id? as usize)?
                .border_id
        })
    });
    match border {
        Some(id) => styles
            .borders
            .get(id as usize)
            .map(Some)
            .ok_or_else(|| format!("Border record {id} is unavailable")),
        None => Ok(styles.borders.first()),
    }
}

fn default_border() -> crate::EdgeChange {
    crate::EdgeChange {
        line: Some(crate::EdgeLine::Continuous),
        weight: Some(crate::EdgeWeight::Thin),
        color: Some(FillColor::Automatic),
        tint: None,
    }
}

/// Prepare the default All Borders command on a worksheet rectangle.
pub fn prepare_all_borders(host: &HostState, area: GridArea) -> Result<Vec<CellEdit>, String> {
    prepare_cell_borders(host, area, &default_border())
}

/// Clear the selected cells' borders and the matching edges of neighbouring cells.
pub fn prepare_no_borders(host: &HostState, area: GridArea) -> Result<Vec<CellEdit>, String> {
    let clear = crate::EdgeChange {
        line: Some(crate::EdgeLine::None),
        ..Default::default()
    };
    prepare_cell_borders(host, area, &clear)
}

fn prepare_cell_borders(
    host: &HostState,
    area: GridArea,
    edge: &crate::EdgeChange,
) -> Result<Vec<CellEdit>, String> {
    let diagonal = (edge.line == Some(crate::EdgeLine::None)).then(|| edge.clone());
    let edges = crate::EdgesPatch {
        left: Some(edge.clone()),
        right: Some(edge.clone()),
        top: Some(edge.clone()),
        bottom: Some(edge.clone()),
        diagonal_up: diagonal.clone(),
        diagonal_down: diagonal,
    };
    let patch = FormatPatch {
        edges: Some(edges),
        ..Default::default()
    };
    prepare_border_groups(host, area, vec![([area], patch)], edge)
}

/// Prepare the default outline border while retaining the rectangle's inside edges.
pub fn prepare_outline_border(host: &HostState, area: GridArea) -> Result<Vec<CellEdit>, String> {
    prepare_outline(host, area, &default_border())
}

/// Prepare a thick perimeter while retaining the rectangle's inside edges.
pub fn prepare_thick_outline_border(
    host: &HostState,
    area: GridArea,
) -> Result<Vec<CellEdit>, String> {
    let edge = EdgeChange {
        weight: Some(crate::EdgeWeight::Thick),
        ..default_border()
    };
    prepare_outline(host, area, &edge)
}

fn prepare_outline(
    host: &HostState,
    area: GridArea,
    edge: &EdgeChange,
) -> Result<Vec<CellEdit>, String> {
    let first = area.first();
    let last = area.last();
    let rows = edge_bands(first.row(), last.row());
    let columns = edge_bands(first.column(), last.column());
    let mut groups = Vec::new();
    for (top, bottom) in rows {
        for &(left, right) in &columns {
            let edges = crate::EdgesPatch {
                top: (top == first.row()).then(|| edge.clone()),
                right: (right == last.column()).then(|| edge.clone()),
                bottom: (bottom == last.row()).then(|| edge.clone()),
                left: (left == first.column()).then(|| edge.clone()),
                ..Default::default()
            };
            if edges == crate::EdgesPatch::default() {
                continue;
            }
            // The bands split the selection into disjoint corners and sides.
            let part = crate::format_edges::span(area, (top, bottom), (left, right));
            groups.push((
                [part],
                FormatPatch {
                    edges: Some(edges),
                    ..Default::default()
                },
            ));
        }
    }
    prepare_border_groups(host, area, groups, edge)
}

/// Prepare one selected border and the matching edge on neighbouring cells.
pub fn prepare_side_border(
    host: &HostState,
    area: GridArea,
    side: BorderSide,
) -> Result<Vec<CellEdit>, String> {
    let edge = default_border();
    let groups: Vec<_> = side_edges(area, side)
        .map(|(strip, side)| border_format_group(strip, side, &edge))
        .collect();
    prepare_groups(
        host,
        groups
            .iter()
            .map(|(areas, patch)| (areas.as_slice(), patch)),
    )
}

/// Prepare a bottom line and optional thin top line, including each shared edge.
pub fn prepare_horizontal_borders(
    host: &HostState,
    area: GridArea,
    top: bool,
    bottom: calc_session_types::BorderStroke,
) -> Result<Vec<CellEdit>, String> {
    use crate::{EdgeLine, EdgeWeight};
    use calc_session_types::BorderStroke;
    let bottom_edge = match bottom {
        BorderStroke::Thin => default_border(),
        BorderStroke::Thick => EdgeChange {
            weight: Some(EdgeWeight::Thick),
            ..default_border()
        },
        BorderStroke::Double => EdgeChange {
            line: Some(EdgeLine::Double),
            weight: Some(EdgeWeight::Thick),
            ..default_border()
        },
    };
    let (bottom_band, below) = strips(area, BorderSide::Bottom);
    let mut groups: Vec<_> = below
        .into_iter()
        .map(|(band, side)| border_format_group(band, side, &bottom_edge))
        .collect();
    let mut edges = side_patch(BorderSide::Bottom, bottom_edge);
    if top {
        let edge = default_border();
        let (top_band, above) = strips(area, BorderSide::Top);
        if top_band == bottom_band {
            edges.top = Some(edge.clone());
        } else {
            groups.push(border_format_group(top_band, BorderSide::Top, &edge));
        }
        if let Some((band, side)) = above {
            groups.push(border_format_group(band, side, &edge));
        }
    }
    groups.push((
        [bottom_band],
        FormatPatch {
            edges: Some(edges),
            ..Default::default()
        },
    ));
    prepare_groups(
        host,
        groups
            .iter()
            .map(|(areas, patch)| (areas.as_slice(), patch)),
    )
}

/// The areas holding the borders to change, including neighbouring cells with shared sides.
pub fn border_affected_areas(area: GridArea, side: Option<BorderSide>) -> Vec<GridArea> {
    match side {
        Some(side) => side_edges(area, side).map(|(strip, _)| strip).collect(),
        None => std::iter::once(area)
            .chain(neighbour_edges(area).map(|(strip, _)| strip))
            .collect(),
    }
}

fn side_edges(area: GridArea, side: BorderSide) -> impl Iterator<Item = (GridArea, BorderSide)> {
    let (strip, neighbour) = strips(area, side);
    std::iter::once((strip, side)).chain(neighbour)
}

fn neighbour_edges(area: GridArea) -> impl Iterator<Item = (GridArea, BorderSide)> {
    BorderSide::ALL
        .into_iter()
        .filter_map(move |side| strips(area, side).1)
}

fn border_format_group(
    area: GridArea,
    side: BorderSide,
    edge: &EdgeChange,
) -> ([GridArea; 1], FormatPatch) {
    let patch = FormatPatch {
        edges: Some(side_patch(side, edge.clone())),
        ..Default::default()
    };
    ([area], patch)
}

fn prepare_border_groups(
    host: &HostState,
    area: GridArea,
    mut groups: Vec<([GridArea; 1], FormatPatch)>,
    edge: &EdgeChange,
) -> Result<Vec<CellEdit>, String> {
    groups
        .extend(neighbour_edges(area).map(|(strip, side)| border_format_group(strip, side, edge)));
    prepare_groups(
        host,
        groups
            .iter()
            .map(|(areas, patch)| (areas.as_slice(), patch)),
    )
}

/// The Border tab's eight borders for one area as a whole. `None` leaves a border as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RangeEdges {
    /// The area's left outside edge.
    pub left: Option<EdgeChange>,
    /// The area's right outside edge.
    pub right: Option<EdgeChange>,
    /// The area's top outside edge.
    pub top: Option<EdgeChange>,
    /// The area's bottom outside edge.
    pub bottom: Option<EdgeChange>,
    /// The horizontal lines between the area's rows.
    pub inside_horizontal: Option<EdgeChange>,
    /// The vertical lines between the area's columns.
    pub inside_vertical: Option<EdgeChange>,
    /// Every cell's diagonal from the lower left to the upper right.
    pub diagonal_up: Option<EdgeChange>,
    /// Every cell's diagonal from the upper left to the lower right.
    pub diagonal_down: Option<EdgeChange>,
}

/// Format Cells over whole areas in one transaction: `patch` for every cell, and the Border
/// tab's eight borders resolved per area.
///
/// Each area is split into at most nine disjoint bands (its corners, sides and middle), so that
/// a cell's format is patched once with every change that applies to it, and the cells beside an
/// outside edge receive the matching edge, as the border commands do. The caller keeps the
/// areas and those neighbouring strips ([`border_affected_areas`]) from overlapping.
pub fn prepare_format_cells(
    host: &HostState,
    areas: &[GridArea],
    patch: &FormatPatch,
    borders: &RangeEdges,
) -> Result<Vec<CellEdit>, String> {
    if *borders == RangeEdges::default() {
        return prepare(host, areas, patch);
    }
    if patch.edges.is_some() || patch.borders.is_some() {
        return Err("Give the borders of a range once".into());
    }
    let mut groups = Vec::new();
    for &area in areas {
        let (first, last) = (area.first(), area.last());
        let columns = edge_bands(first.column(), last.column());
        for (top, bottom) in edge_bands(first.row(), last.row()) {
            for &(left, right) in &columns {
                let pick =
                    |outside: bool, edge: &Option<EdgeChange>, inside: &Option<EdgeChange>| {
                        if outside {
                            edge.clone()
                        } else {
                            inside.clone()
                        }
                    };
                let edges = crate::EdgesPatch {
                    top: pick(top == first.row(), &borders.top, &borders.inside_horizontal),
                    bottom: pick(
                        bottom == last.row(),
                        &borders.bottom,
                        &borders.inside_horizontal,
                    ),
                    left: pick(
                        left == first.column(),
                        &borders.left,
                        &borders.inside_vertical,
                    ),
                    right: pick(
                        right == last.column(),
                        &borders.right,
                        &borders.inside_vertical,
                    ),
                    diagonal_up: borders.diagonal_up.clone(),
                    diagonal_down: borders.diagonal_down.clone(),
                };
                let part = crate::format_edges::span(area, (top, bottom), (left, right));
                let edges = (edges != crate::EdgesPatch::default()).then_some(edges);
                groups.push((
                    [part],
                    FormatPatch {
                        edges,
                        ..patch.clone()
                    },
                ));
            }
        }
        for side in BorderSide::ALL {
            let change = match side {
                BorderSide::Left => &borders.left,
                BorderSide::Top => &borders.top,
                BorderSide::Bottom => &borders.bottom,
                BorderSide::Right => &borders.right,
            };
            if let (Some(change), (_, Some((strip, facing)))) = (change, strips(area, side)) {
                groups.push(border_format_group(strip, facing, change));
            }
        }
    }
    let edits = prepare_groups(
        host,
        groups
            .iter()
            .map(|(areas, patch)| (areas.as_slice(), patch)),
    )?;
    with_rounded_constants(host, areas, edits)
}

fn edge_bands(first: u32, last: u32) -> Vec<(u32, u32)> {
    let mut bands = vec![(first, first)];
    if last - first > 1 {
        bands.push((first + 1, last - 1));
    }
    if last != first {
        bands.push((last, last));
    }
    bands
}

pub(crate) fn prepare(
    host: &HostState,
    areas: &[GridArea],
    patch: &FormatPatch,
) -> Result<Vec<CellEdit>, String> {
    with_rounded_constants(host, areas, prepare_groups(host, [(areas, patch)])?)
}

/// `edits`, which format `areas`, with the constants there rounded to the number format they get: under
/// precision as displayed Excel rounds them for good as the format changes, under Manual calculation too
/// (Excel 16.0.20625: 1.234 given the format 0.0 is 1.2, and stays so under 0.000; dc-d260j). A format that
/// is pasted leaves them.
fn with_rounded_constants(
    host: &HostState,
    areas: &[GridArea],
    mut edits: Vec<CellEdit>,
) -> Result<Vec<CellEdit>, String> {
    if !host.precision_as_displayed() {
        return Ok(edits);
    }
    let mut rounded = BTreeMap::new();
    let formats = crate::command::FormatsAfter::new(host, &edits);
    for area in areas {
        for (at, input) in host.model().cells(*area).into_iter().flatten() {
            let format = formats.number_format(at);
            if let calc_doc_model::CellInput::Number(number) = input
                && format != host.number_format(at)
            {
                let displayed = crate::command::displayed_number(format, *number).map_err(|error| error.to_string())?;
                if displayed != *number {
                    rounded.insert(at, displayed);
                }
            }
        }
    }
    edits.extend(rounded.into_iter().map(|(at, number)| CellEdit::Set {
        at,
        input: calc_doc_model::CellInput::Number(number),
    }));
    Ok(edits)
}

/// Reset direct formats to the workbook default as part of a Clear transaction.
pub(crate) fn prepare_clear_formats(
    host: &HostState,
    areas: &[GridArea],
) -> Result<Vec<CellEdit>, String> {
    let mut plain = crate::rich_text::plain(host, areas);
    let mut changed = Vec::new();
    for &area in areas {
        if format_regions(host, area)?.iter().any(|run| run.format != 0) {
            changed.push(area);
        }
    }
    if changed.is_empty() {
        return Ok(plain);
    }

    let mut styles = (**host.styles()).clone();
    for &area in &changed {
        styles.runs.assign(StyleRun { area, format: 0 });
    }
    let mut edits = vec![CellEdit::Styles(Arc::new(styles))];
    for (at, format) in host.model().definitions().cell_formats() {
        if format != 0 && changed.iter().any(|area| area.contains(at)) {
            edits.push(CellEdit::SetFormat {
                at,
                format: Some(0),
            });
        }
    }
    edits.append(&mut plain);
    Ok(edits)
}

/// The place of the style `name` in `table`, which gets the built-in one where it does not hold it yet.
pub(crate) fn use_cell_style(host: &HostState, table: &mut StyleTable, name: &str) -> Option<usize> {
    let fonts = table.fonts.len();
    let index = calc_doc::cell_styles::use_cell_style(table, name)?;
    // A font of the theme's headings is stated by its name too.
    for font in table.fonts.iter_mut().skip(fonts).filter(|font| font.scheme.as_deref() == Some("major")) {
        font.name = Some(host.theme_typeface(Some("+mj-lt")));
    }
    Some(index)
}

/// Gives the cells of `areas` the cell style `name`, the workbook's own or a built-in one, which the
/// workbook holds from then on.
pub fn prepare_cell_style(host: &HostState, areas: &[GridArea], name: &str) -> Result<Vec<CellEdit>, String> {
    let mut table = (**host.styles()).clone();
    defaults(&mut table);
    let index = use_cell_style(host, &mut table, name).ok_or("The workbook has no such cell style.")?;
    let patch = FormatPatch { style: Some(table.cell_styles[index].xf_id), ..Default::default() };
    with_rounded_constants(host, areas, prepare_groups_on(host, [(areas, &patch)], Some(table), false)?)
}

pub(crate) fn prepare_groups<'a>(
    host: &HostState,
    groups: impl IntoIterator<Item = (&'a [GridArea], &'a FormatPatch)>,
) -> Result<Vec<CellEdit>, String> {
    prepare_groups_on(host, groups, None, false)
}

/// As [`prepare_groups`], for the formats of typed entries. One change may add a worksheet and enter its first
/// cells, so the worksheet may be one that the workbook does not have yet.
pub(crate) fn prepare_entry_groups<'a>(
    host: &HostState,
    groups: impl IntoIterator<Item = (&'a [GridArea], &'a FormatPatch)>,
) -> Result<Vec<CellEdit>, String> {
    prepare_groups_on(host, groups, None, true)
}

/// As [`prepare_groups`], from a table that already holds more styles than the workbook's.
fn prepare_groups_on<'a>(
    host: &HostState,
    groups: impl IntoIterator<Item = (&'a [GridArea], &'a FormatPatch)>,
    mut table: Option<StyleTable>,
    new_sheets: bool,
) -> Result<Vec<CellEdit>, String> {
    let mut edits = Vec::new();
    let empty = FormatPatch::default();
    for (areas, patch) in groups {
        patch.validate()?;
        if areas.is_empty() {
            return Err("Select cells to format".into());
        }
        for sheet in areas
            .iter()
            .map(|area| area.sheet())
            .collect::<BTreeSet<_>>()
        {
            if host.model().sheet_by_id(sheet).is_none() && !new_sheets
                || host.loaded().sheet(sheet).is_some_and(|s| s.is_macro_sheet())
            {
                return Err("Editing protected or macro worksheets is unavailable".into());
            }
            // The mark of an apostrophe comes with an entry that the sheet has let through.
            if *patch == (FormatPatch { quote_prefix: patch.quote_prefix, ..FormatPatch::default() }) {
                continue;
            }
            // A program's format has met the object model's Locked rule for the cells it names; a border plan
            // also writes a neighbour's shared edge, which that rule admits (dc-l74t0).
            // A person's format is a cell format, which the sheet's AllowFormattingCells decides.
            let edit = match host.editor() {
                crate::Editor::Person => crate::ProtectedEdit::Format,
                crate::Editor::Program => crate::ProtectedEdit::Checked,
            };
            if host.protection_refuses(sheet, edit)? {
                return Err("Editing protected or macro worksheets is unavailable".into());
            }
        }
        if patch != &empty {
            let table = table.get_or_insert_with(|| (**host.styles()).clone());
            prepare_group(host, areas, patch, table, &mut edits)?;
        }
    }
    if let Some(table) = table.filter(|table| table != host.styles().as_ref()) {
        edits.insert(0, CellEdit::Styles(Arc::new(table)));
    }
    Ok(edits)
}

fn prepare_group(
    host: &HostState,
    areas: &[GridArea],
    patch: &FormatPatch,
    table: &mut StyleTable,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    restyle(host, areas, table, edits, |table, id| patched_style(table, id, patch))?;
    edits.extend(crate::rich_text::format_whole(host, areas, patch)?);
    Ok(())
}

/// Gives the cells of `areas` the format that `change` makes of the one each has.
pub(crate) fn restyle(
    host: &HostState,
    areas: &[GridArea],
    table: &mut StyleTable,
    edits: &mut Vec<CellEdit>,
    change: impl Fn(&mut StyleTable, u32) -> Result<u32, String>,
) -> Result<(), String> {
    let mut mapped = BTreeMap::new();
    for area in areas {
        let mut changes = Vec::new();
        for run in regions(host, *area) {
            let next = if let Some(id) = mapped.get(&run.format) {
                *id
            } else {
                let id = change(table, run.format)?;
                mapped.insert(run.format, id);
                id
            };
            changes.push((run, next));
        }
        if !changes.iter().any(|(run, next)| run.format != *next) {
            continue;
        }
        let whole_axis = (area.first().row() == 1 && area.last().row() == calc_value::MAX_ROWS)
            || (area.first().column() == 1 && area.last().column() == calc_value::MAX_COLUMNS);
        let baseline = if whole_axis {
            let id = if let Some(id) = mapped.get(&0) {
                *id
            } else {
                let id = change(table, 0)?;
                mapped.insert(0, id);
                id
            };
            table.runs.assign(calc_doc_model::StyleRun {
                area: *area,
                format: id,
            });
            Some(id)
        } else {
            None
        };
        for (run, next) in changes {
            if baseline.map_or(next != run.format, |base| next != base) {
                table.runs.assign(calc_doc_model::StyleRun {
                    format: next,
                    ..run
                });
            }
        }
    }
    for (at, old) in host
        .model()
        .definitions()
        .cell_formats()
        .filter(|(at, _)| areas.iter().any(|a| a.contains(*at)))
    {
        let next = if let Some(id) = mapped.get(&old) {
            *id
        } else {
            let id = change(table, old)?;
            mapped.insert(old, id);
            id
        };
        if old != next {
            edits.push(CellEdit::SetFormat {
                at,
                format: Some(next),
            });
        }
    }
    Ok(())
}

/// What gives a sheet's cells their formats, for a copy of the whole sheet: the row and column formats
/// the file declares, where axis edits left them, and the cells with a format record of their own.
pub(crate) fn sheet_format_records(
    host: &HostState,
    sheet: calc_value::SheetId,
) -> (Vec<calc_doc_model::StyleRun>, std::collections::BTreeSet<CellKey>) {
    let mut cells: std::collections::BTreeSet<CellKey> = host
        .model()
        .definitions()
        .cell_formats()
        .map(|(at, _)| at)
        .filter(|at| at.sheet() == sheet)
        .collect();
    let Some(loaded) = host.loaded().sheet(sheet) else {
        return (Vec::new(), cells);
    };
    let edits = || host.axis_edits.iter().filter(|edit| edit.sheet() == sheet);
    let mut defaults = calc_doc_model::StyleRuns::from_layers(loaded.default_styles());
    for edit in edits() {
        defaults = defaults.moved(*edit);
    }
    cells.extend(
        loaded
            .explicit_styles()
            .filter(|&(row, column, format)| format != loaded.default_style(row, column))
            .filter_map(|(row, column, _)| {
                let at = CellKey::new(sheet, row, column).ok()?;
                edits().try_fold(at, |at, edit| calc_doc_model::moved_cell(*edit, at))
            }),
    );
    (defaults.iter().collect(), cells)
}

/// Current uniform styles, including imported axis defaults and existing style points.
/// This visits stored records and their boundaries, not every cell of the requested rectangle.
pub fn format_regions(
    host: &HostState,
    area: GridArea,
) -> Result<Vec<calc_doc_model::StyleRun>, String> {
    if host.model().sheet_by_id(area.sheet()).is_none() {
        return Err("A selected sheet is unavailable".into());
    }
    Ok(regions(host, area))
}

/// The regions of an area, also on a worksheet that the change in hand adds.
pub(crate) fn regions(host: &HostState, area: GridArea) -> Vec<calc_doc_model::StyleRun> {
    regions_after(host, host.styles(), &BTreeMap::new(), area)
}

/// The regions of an area with the style table `styles`, and the cells of `points` with a format of their own or none.
pub(crate) fn regions_after(
    host: &HostState,
    styles: &StyleTable,
    points: &BTreeMap<CellKey, Option<u32>>,
    area: GridArea,
) -> Vec<calc_doc_model::StyleRun> {
    use calc_doc_model::{StyleRun, StyleRuns};
    let mut layers = Vec::new();
    // The file's cells are where they were before the session's edits: no more rows above than were inserted since, and no
    // more below than were deleted.
    let own = || host.axis_edits.iter().filter(|edit| edit.sheet() == area.sheet());
    let moved = own().next().is_some();
    let rows = |change| own().filter(|edit| edit.axis() == calc_doc_model::Axis::Rows && edit.change() == change).map(|edit| edit.count()).fold(0, u32::saturating_add);
    let rows = (
        area.first().row().saturating_sub(rows(calc_doc_model::AxisChange::Insert)).max(1),
        area.last().row().saturating_add(rows(calc_doc_model::AxisChange::Delete)).min(calc_value::MAX_ROWS),
    );
    if let Some(sheet) = host.loaded().sheet(area.sheet()) {
        layers.extend(sheet.default_styles());
        // One record per cell is how a file holds a formatted rectangle: join them into
        // rectangles before the region search, whose cost grows with its sources (dc-0f1k.11.3).
        layers.extend(StyleRuns::coalesced_cells(
            area.sheet(),
            sheet.explicit_styles_in_rows(rows.0, rows.1).filter(|&(r, c, format)| {
                (moved || (area.first().column()..=area.last().column()).contains(&c)) && format != sheet.default_style(r, c)
            }),
        ));
    }
    let mut imported = StyleRuns::from_layers(layers);
    for edit in &host.axis_edits {
        imported = imported.moved(*edit);
    }
    let sources = imported.iter().chain(styles.runs.iter()).chain(
        host.model()
            .definitions()
            .cell_formats_in(area)
            .filter(|(at, _)| !points.contains_key(at))
            .chain(points.iter().filter_map(|(at, format)| Some((*at, (*format)?))))
            .map(|(at, format)| StyleRun {
                area: GridArea::cell(at),
                format,
            }),
    );
    StyleRuns::regions(area, sources)
}
const MAX_INDENT: u16 = 250;

fn indent_level(alignment: &calc_doc_model::Alignment) -> Result<u16, String> {
    let level = alignment.indent.as_deref().unwrap_or("0");
    level.parse().map_err(|_| format!("The indent {level} is not a level"))
}

/// What Increase or Decrease Indent does to these areas, or `None` for nothing. Each cell steps from its own
/// level. One cell without an indent keeps all of them from decreasing. Cells that are all Right or all
/// Distributed stay so, and any others become Left (Excel 16.0.20625, dc-ellhu).
pub fn indent_step(host: &HostState, areas: &[GridArea], more: bool) -> Result<Option<FormatPatch>, String> {
    let mut kinds = BTreeSet::new();
    for at in format_samples(host, areas)? {
        let alignment = host.cell_alignment(at).cloned().unwrap_or_default();
        if !more && indent_level(&alignment)? == 0 {
            return Ok(None);
        }
        kinds.insert(alignment.horizontal.unwrap_or_else(|| "general".into()));
    }
    let kept = kinds.len() == 1 && ["left", "right", "distributed"].iter().any(|kind| kinds.contains(*kind));
    Ok(Some(FormatPatch {
        horizontal: (!kept).then(|| "left".into()),
        indent_step: Some(if more { 1 } else { -1 }),
        ..Default::default()
    }))
}

/// Representative cells for exact mixed-property inspection, one per actual style in the areas.
pub fn format_samples(host: &HostState, areas: &[GridArea]) -> Result<Vec<CellKey>, String> {
    if areas.is_empty() {
        return Err("Select cells to format".into());
    }
    let mut styles = BTreeMap::new();
    for area in areas {
        for run in format_regions(host, *area)? {
            styles.entry(run.format).or_insert(run.area.first());
        }
    }
    Ok(styles.into_values().collect())
}
