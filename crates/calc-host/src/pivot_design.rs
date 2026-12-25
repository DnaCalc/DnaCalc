//! The commands of Excel's PivotTable Design and Analyze tabs: report layout, subtotals, grand totals, blank rows, the
//! style, Value Field Settings, Change Data Source and the name. What each writes follows the workbooks of Excel
//! 16.0.20625 in tests/fixtures/pivot/forms (dc-2y7n7).
use crate::pivot::{PivotRecords, free_caption, operation_caption, output_extent, refresh_from, relayout_one, relayout_styled, text_equal};
use crate::{CellEdit, HostState};
use calc_doc_model::pivot::{PivotCache, PivotDataField, PivotItem, PivotState, PivotStyle, PivotTable};
use calc_value::CellKey;
use std::collections::BTreeMap;
use std::sync::Arc;

/// How the row fields stand (Report Layout).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotForm {
    /// All in one column, indented.
    Compact,
    /// A column each, an outer item on a row of its own.
    Outline,
    /// A column each, an outer item on the row of its first inner item.
    Tabular,
}

/// Where the subtotals stand. The tabular form shows them at the bottom in either place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotSubtotals {
    /// No subtotals.
    Off,
    /// Under the items of the group.
    Bottom,
    /// On the group's own row.
    Top,
}

/// One change of the PivotTable Design tab, for every field at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotDesign {
    /// Report Layout: the form.
    Form(PivotForm),
    /// Report Layout: repeat all item labels, or not.
    RepeatLabels(bool),
    /// Subtotals.
    Subtotals(PivotSubtotals),
    /// Grand Totals: those of the rows, in a column at the right, and those of the columns, in a row at the bottom.
    GrandTotals {
        /// Grand totals for rows.
        rows: bool,
        /// Grand totals for columns.
        columns: bool,
    },
    /// Blank Rows: a blank line after each item, or not.
    BlankRows(bool),
    /// The PivotTable style, or none.
    Style(Option<String>),
    /// PivotTable Style Options, in the order of the ribbon.
    StyleOptions {
        /// Row Headers.
        row_headers: bool,
        /// Column Headers.
        column_headers: bool,
        /// Banded Rows.
        banded_rows: bool,
        /// Banded Columns.
        banded_columns: bool,
    },
    /// Field Headers on the Analyze tab.
    FieldHeaders(bool),
}

/// The state behind the Design tab. Where the fields differ, that of the first row field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotLook {
    /// The PivotTable's name.
    pub name: String,
    /// The form of its row fields.
    pub form: PivotForm,
    /// Whether item labels repeat.
    pub repeats_labels: bool,
    /// Its subtotals.
    pub subtotals: PivotSubtotals,
    /// Whether the rows have grand totals.
    pub row_totals: bool,
    /// Whether the columns have grand totals.
    pub column_totals: bool,
    /// Whether a blank line follows each item.
    pub blank_rows: bool,
    /// Its style.
    pub style: Option<String>,
    /// Row Headers.
    pub row_headers: bool,
    /// Column Headers.
    pub column_headers: bool,
    /// Banded Rows.
    pub banded_rows: bool,
    /// Banded Columns.
    pub banded_columns: bool,
    /// Field Headers.
    pub field_headers: bool,
}

/// The base item of a "Show values as" calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotBaseItem {
    /// The item before each.
    Previous,
    /// The item after each.
    Next,
    /// The item at this place in the field's list (`PivotFieldChoices::items`, `PivotValueLook::bases`).
    Item(u32),
}

/// A "Show values as" calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotShowAs {
    /// No Calculation.
    Normal,
    /// % of Grand Total.
    PercentOfTotal,
    /// % of Column Total.
    PercentOfColumn,
    /// % of Row Total.
    PercentOfRow,
    /// % of a base item.
    PercentOf,
    /// % of Parent Row Total.
    PercentOfParentRow,
    /// % of Parent Column Total.
    PercentOfParentColumn,
    /// % of Parent Total, by a base field.
    PercentOfParent,
    /// Difference From a base item.
    Difference,
    /// % Difference From a base item.
    PercentDifference,
    /// Running Total In a base field.
    RunningTotal,
    /// % Running Total In a base field.
    PercentOfRunningTotal,
    /// Rank Smallest to Largest in a base field.
    RankAscending,
    /// Rank Largest to Smallest in a base field.
    RankDescending,
    /// Index.
    Index,
}
impl PivotShowAs {
    /// Every calculation, in the order of Excel's list.
    pub const ALL: [PivotShowAs; 15] = [
        Self::Normal, Self::PercentOfTotal, Self::PercentOfColumn, Self::PercentOfRow, Self::PercentOf, Self::PercentOfParentRow,
        Self::PercentOfParentColumn, Self::PercentOfParent, Self::Difference, Self::PercentDifference, Self::RunningTotal,
        Self::PercentOfRunningTotal, Self::RankAscending, Self::RankDescending, Self::Index,
    ];

    /// Its name in the file, and whether that stands in the extension of Excel 2010.
    fn stored(self) -> (&'static str, bool) {
        match self {
            Self::Normal => ("normal", false),
            Self::PercentOfTotal => ("percentOfTotal", false),
            Self::PercentOfColumn => ("percentOfCol", false),
            Self::PercentOfRow => ("percentOfRow", false),
            Self::PercentOf => ("percent", false),
            Self::PercentOfParentRow => ("percentOfParentRow", true),
            Self::PercentOfParentColumn => ("percentOfParentCol", true),
            Self::PercentOfParent => ("percentOfParent", true),
            Self::Difference => ("difference", false),
            Self::PercentDifference => ("percentDiff", false),
            Self::RunningTotal => ("runTotal", false),
            Self::PercentOfRunningTotal => ("percentOfRunningTotal", true),
            Self::RankAscending => ("rankAscending", true),
            Self::RankDescending => ("rankDescending", true),
            Self::Index => ("index", false),
        }
    }

    /// Whether it needs a base field.
    pub fn has_base_field(self) -> bool {
        self.has_base_item()
            || matches!(self, Self::PercentOfParent | Self::RunningTotal | Self::PercentOfRunningTotal | Self::RankAscending | Self::RankDescending)
    }

    /// Whether it needs a base item too.
    pub fn has_base_item(self) -> bool {
        matches!(self, Self::PercentOf | Self::Difference | Self::PercentDifference)
    }

    /// Whether Excel gives it the number format 0.00%.
    fn percentage(self) -> bool {
        self.stored().0.starts_with("percent")
    }
}

/// What Value Field Settings changes of one value field; what is `None` stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PivotValueChange {
    /// Summarize Values By: `sum`, `count`, `average`, `max`, `min`, `product`, `countNums`, `stdDev`, `stdDevp`,
    /// `var` or `varp`.
    pub subtotal: Option<String>,
    /// Custom Name. Without one, a caption that Excel made follows the summary.
    pub caption: Option<String>,
    /// Number Format.
    pub number_format: Option<String>,
    /// Show Values As, with the base field (its place in the source) and the base item where it needs them.
    pub show: Option<(PivotShowAs, Option<u32>, Option<PivotBaseItem>)>,
}

/// The state behind Value Field Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotValueLook {
    /// The value field, by its place among them.
    pub measure: u32,
    /// The source field's name.
    pub source: String,
    /// Its caption.
    pub caption: String,
    /// Its summary.
    pub subtotal: String,
    /// Its number format.
    pub number_format: String,
    /// Its calculation, with the base field and the base item.
    pub show: (PivotShowAs, Option<u32>, Option<PivotBaseItem>),
    /// The fields that can be a base, those of the rows and columns: place in the source, name, and each item's place
    /// and label.
    pub bases: Vec<(u32, String, Vec<(u32, String)>)>,
}

/// The PivotTable whose output, with its report filters, holds `at`.
pub(crate) fn table_with(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter().find(|table| output_extent(table).contains(at))
}

fn not_here() -> String {
    "Select a cell of a PivotTable first".into()
}

pub(crate) fn on(values: &BTreeMap<String, String>, name: &str, default: bool) -> bool {
    values.get(name).map_or(default, |value| value != "0" && value != "false")
}

/// Writes a setting, or leaves it out where it has its default.
fn set(values: &mut BTreeMap<String, String>, name: &str, value: bool, default: bool) {
    if value == default {
        values.remove(name);
    } else {
        values.insert(name.into(), if value { "1" } else { "0" }.into());
    }
}

fn form(field: &BTreeMap<String, String>) -> PivotForm {
    match (on(field, "compact", true), on(field, "outline", true)) {
        (_, false) => PivotForm::Tabular,
        (true, _) => PivotForm::Compact,
        _ => PivotForm::Outline,
    }
}

/// The state behind the Design tab for the PivotTable at `at`.
pub fn pivot_look(host: &HostState, at: CellKey) -> Option<PivotLook> {
    let table = table_with(host, at)?;
    let nothing = BTreeMap::new();
    let field = table.row_fields.iter().find_map(|&field| table.fields.get(usize::try_from(field).ok()?))
        .or(table.fields.first()).map_or(&nothing, |field| &field.attributes);
    let style = table.style.as_ref().map_or(&nothing, |style| &style.attributes);
    let table_on = |name, default| on(&table.attributes, name, default);
    Some(PivotLook {
        name: table.name.clone(),
        form: form(field),
        repeats_labels: on(field, "fillDownLabels", false),
        subtotals: match (on(field, "defaultSubtotal", true), on(field, "subtotalTop", true)) {
            (false, _) => PivotSubtotals::Off,
            (_, true) => PivotSubtotals::Top,
            _ => PivotSubtotals::Bottom,
        },
        // The file names each for the axis its line stands on, the menu for the axis it adds up.
        row_totals: table_on("colGrandTotals", true),
        column_totals: table_on("rowGrandTotals", true),
        blank_rows: on(field, "insertBlankRow", false),
        style: style.get("name").cloned(),
        row_headers: on(style, "showRowHeaders", false),
        column_headers: on(style, "showColHeaders", false),
        banded_rows: on(style, "showRowStripes", false),
        banded_columns: on(style, "showColStripes", false),
        field_headers: table_on("showHeaders", true),
    })
}

/// What PivotTable Options sets for a whole PivotTable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotSettings {
    /// The PivotTable's name.
    pub name: String,
    /// By how many characters a row label is indented in the compact form for each field outside its own.
    pub indent: u32,
    /// Merge and center cells with labels.
    pub merge_labels: bool,
    /// Report filters stand over and then down, and not down and then over.
    pub filters_across: bool,
    /// How many report filters stand in one column, or in one row where they go over first; 0 for all.
    pub filters_per_line: u32,
    /// What cells show that no record falls into. `None` shows the summary of no records.
    pub empty: Option<String>,
    /// What cells show in place of an error. `None` shows the error.
    pub error: Option<String>,
    /// Grand totals for rows, in a column at the right.
    pub row_totals: bool,
    /// Grand totals for columns, in a row at the bottom.
    pub column_totals: bool,
    /// One field can have several kinds of filters at once.
    pub several_filters: bool,
    /// Items follow the custom lists when they are sorted.
    pub custom_lists: bool,
    /// Field captions and filter buttons.
    pub field_headers: bool,
    /// Show Details lists the records behind a value.
    pub show_details: bool,
    /// The labels of items with others under them have a button that hides or shows these.
    pub buttons: bool,
    /// Every update gives the table's columns the width of their texts.
    pub autofit: bool,
}

/// The state behind PivotTable Options.
pub fn pivot_settings(table: &PivotTable) -> PivotSettings {
    let on = |name, default| on(&table.attributes, name, default);
    let number = |name: &str| table.attributes.get(name).and_then(|value| value.parse::<u32>().ok());
    let caption = |name: &str| table.attributes.get(name).cloned().unwrap_or_default();
    PivotSettings {
        name: table.name.clone(),
        indent: number("indent").map_or(1, |indent| (indent % 128 + 1) % 128),
        merge_labels: on("mergeItem", false),
        filters_across: on("pageOverThenDown", false),
        filters_per_line: number("pageWrap").unwrap_or(0),
        empty: on("showMissing", true).then(|| caption("missingCaption")),
        error: on("showError", false).then(|| caption("errorCaption")),
        row_totals: on("colGrandTotals", true),
        column_totals: on("rowGrandTotals", true),
        several_filters: on("multipleFieldFilters", true),
        custom_lists: on("customListSort", true),
        field_headers: on("showHeaders", true),
        show_details: on("enableDrill", true),
        buttons: on("showDrill", true),
        autofit: on("useAutoFormatting", false),
    }
}

/// Plan PivotTable Options for the PivotTable at `at`.
pub fn prepare_pivot_settings(host: &HostState, at: CellKey, wanted: &PivotSettings) -> Result<Vec<CellEdit>, String> {
    let table = table_with(host, at).ok_or_else(not_here)?;
    let pivots = host.model().definitions().pivots();
    free_name(pivots, table, &wanted.name)?;
    if wanted.indent > 127 || wanted.filters_per_line > 255 {
        return Err("The indent goes up to 127 characters, and a line holds up to 255 report filters".into());
    }
    if [&wanted.empty, &wanted.error].into_iter().flatten().any(|text| text.encode_utf16().count() > 255) {
        return Err("A text for empty cells or errors has up to 255 characters".into());
    }
    let held = pivot_settings(table);
    if held == *wanted {
        return Ok(Vec::new());
    }
    relayout_one(host, pivots, table, None, None, |changed, _| {
        changed.name = wanted.name.clone();
        let values = &mut changed.attributes;
        values.insert("name".into(), wanted.name.clone());
        for (name, now, was, default) in [
            ("mergeItem", wanted.merge_labels, held.merge_labels, false),
            ("pageOverThenDown", wanted.filters_across, held.filters_across, false),
            ("colGrandTotals", wanted.row_totals, held.row_totals, true),
            ("rowGrandTotals", wanted.column_totals, held.column_totals, true),
            ("multipleFieldFilters", wanted.several_filters, held.several_filters, true),
            ("customListSort", wanted.custom_lists, held.custom_lists, true),
            ("showHeaders", wanted.field_headers, held.field_headers, true),
            ("enableDrill", wanted.show_details, held.show_details, true),
            ("showDrill", wanted.buttons, held.buttons, true),
            ("useAutoFormatting", wanted.autofit, held.autofit, false),
        ] {
            if now != was {
                set(values, name, now, default);
            }
        }
        if wanted.indent != held.indent {
            values.insert("indent".into(), ((wanted.indent + 127) % 128).to_string());
        }
        if wanted.filters_per_line != held.filters_per_line {
            values.insert("pageWrap".into(), wanted.filters_per_line.to_string());
        }
        for (now, was, flag, caption, default) in [
            (&wanted.empty, &held.empty, "showMissing", "missingCaption", true),
            (&wanted.error, &held.error, "showError", "errorCaption", false),
        ] {
            if now != was {
                set(values, flag, now.is_some(), default);
                match now.as_ref().filter(|text| !text.is_empty()) {
                    Some(text) => values.insert(caption.into(), text.clone()),
                    None => values.remove(caption),
                };
            }
        }
        crate::pivot::room_above(changed)
    })
}

/// Plan one change of the Design tab for the PivotTable at `at`.
pub fn prepare_pivot_design(host: &HostState, at: CellKey, design: &PivotDesign) -> Result<Vec<CellEdit>, String> {
    let table = table_with(host, at).ok_or_else(not_here)?;
    relayout_one(host, host.model().definitions().pivots(), table, None, None, |changed, _| {
        let every = |changed: &mut PivotTable, change: &dyn Fn(&mut BTreeMap<String, String>)| {
            changed.fields.iter_mut().for_each(|field| change(&mut field.attributes));
        };
        match design {
            PivotDesign::Form(form) => {
                let compact = *form == PivotForm::Compact;
                for name in ["compact", "compactData"] {
                    set(&mut changed.attributes, name, compact, true);
                }
                for name in ["outline", "outlineData"] {
                    set(&mut changed.attributes, name, *form == PivotForm::Outline, false);
                }
                every(changed, &|field| {
                    set(field, "compact", compact, true);
                    set(field, "outline", *form != PivotForm::Tabular, true);
                });
            }
            PivotDesign::RepeatLabels(repeat) => every(changed, &|field| set(field, "fillDownLabels", *repeat, false)),
            PivotDesign::Subtotals(place) => every(changed, &|field| {
                // Chosen subtotals of a field stay chosen unless there are to be none.
                if *place == PivotSubtotals::Off {
                    FUNCTIONS.iter().for_each(|(_, flag)| { field.remove(*flag); });
                }
                set(field, "defaultSubtotal", *place != PivotSubtotals::Off, true);
                if *place != PivotSubtotals::Off {
                    set(field, "subtotalTop", *place == PivotSubtotals::Top, true);
                }
            }),
            PivotDesign::GrandTotals { rows, columns } => {
                set(&mut changed.attributes, "colGrandTotals", *rows, true);
                set(&mut changed.attributes, "rowGrandTotals", *columns, true);
            }
            PivotDesign::BlankRows(blank) => every(changed, &|field| set(field, "insertBlankRow", *blank, false)),
            PivotDesign::FieldHeaders(show) => set(&mut changed.attributes, "showHeaders", *show, true),
            PivotDesign::Style(name) => {
                let style = changed.style.get_or_insert_with(PivotStyle::default);
                match name {
                    Some(name) => style.attributes.insert("name".into(), name.clone()),
                    None => style.attributes.remove("name"),
                };
            }
            PivotDesign::StyleOptions { row_headers, column_headers, banded_rows, banded_columns } => {
                let style = changed.style.get_or_insert_with(PivotStyle::default);
                for (name, value) in [
                    ("showRowHeaders", row_headers), ("showColHeaders", column_headers),
                    ("showRowStripes", banded_rows), ("showColStripes", banded_columns),
                ] {
                    style.attributes.insert(name.into(), if *value { "1" } else { "0" }.into());
                }
            }
        }
        Ok(())
    })
}

/// Whether a value field is shown as a calculation along a base field, and whether it is compared with one item of it.
pub(crate) fn has_base_field(data: &PivotDataField) -> bool {
    show_of(data).0.has_base_field()
}
pub(crate) fn has_base_item(data: &PivotDataField) -> bool {
    matches!(show_of(data).2, Some(PivotBaseItem::Item(_)))
}

/// The value field of the PivotTable at `at` that the cell belongs to, or the first.
pub fn pivot_value_at(host: &HostState, at: CellKey) -> Option<u32> {
    let table = table_with(host, at)?;
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    let line = |axis: &[i32], items: &[calc_doc_model::pivot::PivotAxisItem], from: Option<u32>, at: u32| {
        axis.contains(&-2).then(|| items.get(at.checked_sub(from?)? as usize).map(|item| item.data_index)).flatten()
    };
    let first = table.area.first();
    let column = line(&table.column_fields, &table.col_items, number("firstDataCol"), at.column() - first.column());
    let row = at.row().checked_sub(first.row()).and_then(|row| line(&table.row_fields, &table.row_items, number("firstDataRow"), row));
    (!table.data_fields.is_empty()).then(|| row.or(column).unwrap_or(0))
}

fn show_of(data: &PivotDataField) -> (PivotShowAs, Option<u32>, Option<PivotBaseItem>) {
    let stored = data.extended_show.as_deref().or(data.attributes.get("showDataAs").map(String::as_str)).unwrap_or("normal");
    let show = PivotShowAs::ALL.into_iter().find(|show| show.stored().0 == stored).unwrap_or(PivotShowAs::Normal);
    let number = |name: &str| data.attributes.get(name).and_then(|value| value.parse::<u32>().ok());
    let item = number("baseItem").map(|item| match item {
        1_048_828 => PivotBaseItem::Previous,
        1_048_829 => PivotBaseItem::Next,
        item => PivotBaseItem::Item(item),
    });
    (show, number("baseField").filter(|_| show.has_base_field()), item.filter(|_| show.has_base_item()))
}

/// The state behind Value Field Settings for value field `measure` of the PivotTable at `at`.
pub fn pivot_value_look(host: &HostState, at: CellKey, measure: u32) -> Option<PivotValueLook> {
    let table = table_with(host, at)?;
    let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id)?;
    let data = table.data_fields.get(measure as usize)?;
    let name = |field: usize| {
        table.fields.get(field).and_then(|saved| saved.attributes.get("name")).or_else(|| cache.fields.get(field).map(|field| &field.name))
            .cloned().unwrap_or_default()
    };
    let format = data.attributes.get("numFmtId").and_then(|id| id.parse::<u32>().ok()).unwrap_or(0);
    let number_format = host.styles().number_formats.iter().find(|held| held.id == format).map(|held| held.code.clone())
        .or_else(|| calc_doc_model::builtin_number_format(format).map(str::to_owned))
        .unwrap_or_else(|| "General".into());
    let bases = table.row_fields.iter().chain(&table.column_fields).filter_map(|&field| usize::try_from(field).ok()).map(|field| {
        let items = table.fields[field].items.iter().enumerate()
            .filter(|(_, item)| item.kind == "data" && !item.hidden)
            .filter_map(|(place, _)| Some((place as u32, calc_engine::pivot::item_label(table, cache, field, place).ok()?)))
            .collect();
        (field as u32, name(field), items)
    }).collect();
    Some(PivotValueLook {
        measure,
        source: name(data.field as usize),
        caption: data.name.clone().unwrap_or_else(|| name(data.field as usize)),
        subtotal: data.subtotal.clone(),
        number_format,
        show: show_of(data),
        bases,
    })
}

/// The subtotals of a row or column field: Excel's own, none, or one line for each function (`sum`, `count`, `average`,
/// `max`, `min`, `product`, `countNums`, `stdDev`, `stdDevp`, `var`, `varp`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PivotFieldSubtotals {
    #[default]
    Automatic,
    Off,
    Chosen(Vec<&'static str>),
}

/// What Field Settings shows of a row or column field, and changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotFieldLook {
    /// The field's own name, where it has another one than its column in the source.
    pub caption: Option<String>,
    pub subtotals: PivotFieldSubtotals,
    pub form: PivotForm,
    /// The automatic subtotal stands on the line of its item, which a tabular field doesn't have.
    pub subtotals_on_top: bool,
    pub repeats_labels: bool,
    pub blank_rows: bool,
    /// Its items without a record show too.
    pub shows_empty: bool,
}

/// Each function of a chosen subtotal with its flag in the file.
const FUNCTIONS: [(&str, &str); 11] = [
    ("sum", "sumSubtotal"), ("count", "countASubtotal"), ("average", "avgSubtotal"), ("max", "maxSubtotal"),
    ("min", "minSubtotal"), ("product", "productSubtotal"), ("countNums", "countSubtotal"), ("stdDev", "stdDevSubtotal"),
    ("stdDevp", "stdDevPSubtotal"), ("var", "varSubtotal"), ("varp", "varPSubtotal"),
];

/// Field Settings of the field `field` of `table`.
pub fn pivot_field_look(table: &PivotTable, field: usize) -> Option<PivotFieldLook> {
    let saved = &table.fields.get(field)?.attributes;
    let chosen: Vec<_> = FUNCTIONS.iter().filter(|(_, flag)| on(saved, flag, false)).map(|(function, _)| *function).collect();
    Some(PivotFieldLook {
        caption: saved.get("name").cloned(),
        subtotals: match (chosen.is_empty(), on(saved, "defaultSubtotal", true)) {
            (false, _) => PivotFieldSubtotals::Chosen(chosen),
            (_, true) => PivotFieldSubtotals::Automatic,
            _ => PivotFieldSubtotals::Off,
        },
        form: form(saved),
        subtotals_on_top: on(saved, "subtotalTop", true),
        repeats_labels: on(saved, "fillDownLabels", false),
        blank_rows: on(saved, "insertBlankRow", false),
        shows_empty: on(saved, "showAll", true),
    })
}

/// Whether the field's records are all numbers or blank, so that a new value field of it is a sum and not a count. Without
/// records its list of items says it: a field of numbers alone has none.
pub fn pivot_field_is_numeric(cache: &PivotCache, field: usize) -> bool {
    let number = |item: &PivotItem| match item {
        PivotItem::Index(at) => cache.fields[field].items.get(*at as usize).filter(|item| !matches!(item, PivotItem::Missing))
            .map(|item| matches!(item, PivotItem::Number(_))),
        PivotItem::Missing => None,
        other => Some(matches!(other, PivotItem::Number(_))),
    };
    let own = &cache.fields[field];
    if own.is_grouped() {
        return false;
    }
    if crate::pivot_calculated::is_calculated(cache, field) {
        return true;
    }
    let mut kinds = match &cache.snapshot {
        Some(snapshot) => snapshot.records.iter().filter_map(|record| record.get(field)).filter_map(number).collect::<Vec<_>>(),
        None => own.items.iter().filter_map(number).collect(),
    }.into_iter().peekable();
    kinds.peek().is_some() && kinds.all(|number| number)
}

/// Plan what Field Settings changes of the row or column field `field` of the PivotTable at `at`.
pub fn prepare_pivot_field(host: &HostState, at: CellKey, field: u32, look: &PivotFieldLook) -> Result<Vec<CellEdit>, String> {
    let table = table_with(host, at).ok_or_else(not_here)?;
    let pivots = host.model().definitions().pivots();
    let cache = pivots.caches.caches.get(&table.cache_id).ok_or("The source cache is unavailable (dc-8wp)")?;
    let own = cache.fields.get(field as usize).ok_or("The PivotTable has no such field")?;
    if !table.row_fields.iter().chain(&table.column_fields).any(|&placed| placed == field as i32) {
        return Err("Choose a field of the PivotTable's rows or columns".into());
    }
    let caption = look.caption.as_ref().filter(|caption| **caption != own.name);
    if let Some(caption) = caption {
        if caption.trim().is_empty() || caption.encode_utf16().count() > 255 {
            return Err("The name of a field needs 1 to 255 characters".into());
        }
        let others = cache.fields.iter().enumerate().filter(|(other, _)| *other != field as usize)
            .flat_map(|(other, source)| [Some(&source.name), table.fields.get(other).and_then(|other| other.attributes.get("name"))])
            .chain(table.data_fields.iter().map(|data| data.name.as_ref())).flatten();
        if others.into_iter().any(|other| text_equal(other, caption)) {
            return Err("PivotTable field name already exists.".into());
        }
    }
    if matches!(&look.subtotals, PivotFieldSubtotals::Chosen(chosen) if chosen.is_empty()) {
        return Err("Choose at least one function for the subtotals".into());
    }
    relayout_one(host, pivots, table, None, None, |changed, _| {
        let field = &mut changed.fields[field as usize];
        let saved = &mut field.attributes;
        match caption {
            Some(caption) => saved.insert("name".into(), caption.clone()),
            None => saved.remove("name"),
        };
        // Excel leaves the automatic subtotal's flag as it is beside chosen ones.
        set(saved, "defaultSubtotal", look.subtotals != PivotFieldSubtotals::Off, true);
        for (function, flag) in FUNCTIONS {
            set(saved, flag, matches!(&look.subtotals, PivotFieldSubtotals::Chosen(chosen) if chosen.contains(&function)), false);
        }
        // A tabular field keeps the flag, which has no say there (Excel 16.0.20625, forms/subtotals.xlsx P15).
        if look.form != PivotForm::Tabular {
            set(saved, "compact", look.form == PivotForm::Compact, true);
        }
        set(saved, "outline", look.form != PivotForm::Tabular, true);
        set(saved, "subtotalTop", look.subtotals_on_top, true);
        set(saved, "fillDownLabels", look.repeats_labels, false);
        set(saved, "insertBlankRow", look.blank_rows, false);
        set(saved, "showAll", look.shows_empty, true);
        // The items that stand for the subtotals, which the measured layouts compare with the flags.
        field.items.retain(|item| item.kind == "data" || item.hidden);
        if let PivotFieldSubtotals::Chosen(chosen) = &look.subtotals {
            let kinds = FUNCTIONS.iter().filter(|(function, _)| chosen.contains(function));
            field.items.extend(kinds.map(|(_, flag)| calc_doc_model::pivot::PivotFieldItem {
                index: None, kind: flag.trim_end_matches("Subtotal").into(), hidden: false, missing: false, calculated: false,
                collapsed: false, caption: None,
            }));
        }
        Ok(())
    })
}

/// Plan what Value Field Settings changes of value field `measure` of the PivotTable at `at`.
pub fn prepare_pivot_value(host: &HostState, at: CellKey, measure: u32, change: &PivotValueChange) -> Result<Vec<CellEdit>, String> {
    let table = table_with(host, at).ok_or_else(not_here)?;
    let pivots = host.model().definitions().pivots();
    let cache = pivots.caches.caches.get(&table.cache_id).ok_or("The source cache is unavailable (dc-8wp)")?;
    let data = table.data_fields.get(measure as usize).ok_or("The PivotTable has no such value field")?;
    let names: Vec<String> = cache.fields.iter().map(|field| field.name.clone()).collect();
    let taken: Vec<String> = table.data_fields.iter().enumerate().filter(|(place, _)| *place != measure as usize)
        .filter_map(|(_, other)| other.name.clone())
        .chain(table.fields.iter().filter_map(|field| field.attributes.get("name").cloned())).collect();
    let source = names.get(data.field as usize).ok_or("The value field's source is unavailable")?;
    let mut next = data.clone();
    let caption_of = |subtotal: &str| operation_caption(subtotal).map(|operation| format!("{operation} of {source}"));
    if let Some(subtotal) = &change.subtotal {
        let made = caption_of(subtotal).ok_or("Choose a supported value aggregation")?;
        // A caption that Excel made says what it summarizes; one that the person gave stays.
        let by_excel = data.name.as_ref().is_some_and(|name| caption_of(&data.subtotal)
            .is_some_and(|made| name.strip_prefix(made.as_str()).is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))));
        if by_excel && change.caption.is_none() {
            next.name = Some(free_caption(made, &names, &taken));
        }
        next.subtotal = subtotal.clone();
        if subtotal == "sum" {
            next.attributes.remove("subtotal");
        } else {
            next.attributes.insert("subtotal".into(), subtotal.clone());
        }
    }
    if let Some(caption) = &change.caption {
        if caption.trim().is_empty() || caption.encode_utf16().count() > 255 {
            return Err("The name of a value field needs 1 to 255 characters".into());
        }
        if names.iter().chain(&taken).any(|other| text_equal(other, caption)) {
            return Err("PivotTable field name already exists.".into());
        }
        next.name = Some(caption.clone());
    }
    if let Some(name) = &next.name {
        next.attributes.insert("name".into(), name.clone());
    }
    let mut styles = (**host.styles()).clone();
    if let Some((show, field, item)) = change.show {
        let was = show_of(data).0;
        let (stored, extended) = show.stored();
        next.extended_show = extended.then(|| stored.to_owned());
        next.attributes.remove("showDataAs");
        if !extended && show != PivotShowAs::Normal {
            next.attributes.insert("showDataAs".into(), stored.into());
        }
        let base = match (show.has_base_field(), field) {
            (false, _) => 0,
            (true, Some(field)) if table.row_fields.iter().chain(&table.column_fields).any(|&placed| placed == field as i32) => field,
            _ => return Err("Choose a base field of the PivotTable's rows or columns".into()),
        };
        let item = match (show.has_base_item(), item) {
            (false, _) => 0,
            (true, Some(PivotBaseItem::Previous)) => 1_048_828,
            (true, Some(PivotBaseItem::Next)) => 1_048_829,
            (true, Some(PivotBaseItem::Item(item)))
                if table.fields[base as usize].items.get(item as usize).is_some_and(|held| held.kind == "data") => item,
            _ => return Err("Choose a base item of the base field".into()),
        };
        next.attributes.insert("baseField".into(), base.to_string());
        next.attributes.insert("baseItem".into(), item.to_string());
        // Excel shows a percentage as 0.00%, and takes that format away again with it.
        let format = next.attributes.get("numFmtId").map(String::as_str);
        if show.percentage() && matches!(format, None | Some("0")) {
            next.attributes.insert("numFmtId".into(), "10".into());
        } else if !show.percentage() && was.percentage() && format == Some("10") {
            next.attributes.remove("numFmtId");
        }
    }
    if let Some(code) = &change.number_format {
        match crate::format::number_format_id(&mut styles, code)? {
            0 => next.attributes.remove("numFmtId"),
            id => next.attributes.insert("numFmtId".into(), id.to_string()),
        };
    }
    let styles = (styles != **host.styles()).then_some(styles);
    relayout_styled(host, pivots, table, None, None, styles, &[], |changed, _| {
        changed.data_fields[measure as usize] = next;
        Ok(())
    })
}

/// Plan a new name for the PivotTable at `at`.
pub fn prepare_pivot_rename(host: &HostState, at: CellKey, name: &str) -> Result<Vec<CellEdit>, String> {
    let table = table_with(host, at).ok_or_else(not_here)?;
    let pivots = host.model().definitions().pivots();
    free_name(pivots, table, name)?;
    relayout_one(host, pivots, table, None, None, |changed, _| {
        changed.name = name.into();
        changed.attributes.insert("name".into(), name.into());
        Ok(())
    })
}

/// Whether `table` can have this name beside the others of its worksheet.
fn free_name(pivots: &PivotState, table: &PivotTable, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("A PivotTable needs a name".into());
    }
    if pivots.sheet(table.area.sheet()).is_some_and(|sheet| sheet.tables.iter().any(|other| other.part != table.part && text_equal(&other.name, name))) {
        return Err("A PivotTable with that name already exists on the worksheet".into());
    }
    Ok(())
}

/// Plan another source for the PivotTable at `at` (Change Data Source): its fields follow the new headers by name, as
/// in a refresh.
pub fn prepare_pivot_source(host: &HostState, at: CellKey, records: impl Into<PivotRecords>) -> Result<Vec<CellEdit>, String> {
    let table = table_with(host, at).ok_or_else(not_here)?;
    let pivots = host.model().definitions().pivots();
    let mut state = (**pivots).clone();
    let mut id = table.cache_id;
    // PivotTables that share the old source keep it: this one gets a cache of its own (Excel 16.0.20625, dc-2y7n7).
    if pivots.tables().filter(|other| other.cache_id == table.cache_id).count() > 1 {
        let mut own = pivots.caches.caches.get(&table.cache_id).map(|cache| (**cache).clone()).ok_or("The source cache is unavailable (dc-8wp)")?;
        let (new, part, records_part) = crate::pivot::new_cache_names(host, pivots)?;
        (own.id, own.part, own.records_part) = (new, part, Some(records_part));
        state.caches.caches.insert(new, Arc::new(own));
        let changed = state.sheets.values_mut().flat_map(|sheet| &mut sheet.tables).find(|other| other.part == table.part).ok_or_else(not_here)?;
        changed.cache_id = new;
        changed.attributes.insert("cacheId".into(), new.to_string());
        id = new;
    }
    let cache = state.caches.caches.get_mut(&id).ok_or("The source cache is unavailable (dc-8wp)")?;
    let changed = Arc::make_mut(cache);
    if changed.source_type != "worksheet" {
        return Err("Only a PivotTable of worksheet cells can take another source (dc-2y7n7)".into());
    }
    (changed.source_sheet, changed.source_range, changed.source_name) = records.into().of(host)?.1;
    changed.source_part = None;
    refresh_from(host, &state, table.area.sheet(), &table.part)
}
