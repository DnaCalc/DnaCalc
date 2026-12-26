//! GET.DOCUMENT: what a sheet and its workbook are set to.
use super::*;
use crate::print_members::PrintValue;
use calc_doc_model::{Axis, SheetKind};

/// The functions of a consolidation in the order that CONSOLIDATE numbers them, by their names in a file.
const FUNCTIONS: [&str; 11] =
    ["average", "countNums", "count", "max", "min", "product", "stdDev", "stdDevp", "sum", "var", "varp"];

impl Asking<'_> {
    pub(super) fn get_document(&mut self, item: i64, name: Option<&CalcValue>) -> Answer {
        let (sheet, names_book) = self.sheet_of(name)?;
        let host = self.host;
        let definitions = host.model().definitions();
        let logical = |on: bool| Ok(CalcValue::logical(on));
        let chart = crate::chart::is_chart_sheet(host, sheet);
        let settings = host.app_settings();
        if chart && matches!(item, 20..=29 | 31 | 32 | 38 | 39 | 45..=47 | 57 | 58 | 61 | 63..=66 | 69..=71 | 80..=86) {
            return Err(NOT_AVAILABLE);
        }
        match item {
            1 => Ok(text(&self.sheet_or_book(sheet)?)),
            2 => self.folder(),
            3 => {
                let loaded = host.loaded().sheet(sheet);
                Ok(number(match host.model().sheet_by_id(sheet).map(|sheet| sheet.kind()) {
                    _ if names_book && self.sheet_or_book(sheet)? != self.book_text() => 5,
                    Some(SheetKind::Chart) => 2,
                    _ if loaded.is_some_and(|sheet| sheet.is_macro_sheet()) => 3,
                    _ if loaded.is_some_and(|sheet| sheet.preserved_kind() == Some("dialog sheet")) => 7,
                    _ => 1,
                }))
            }
            4 => self.changed(),
            5 => logical(self.program.read_only),
            6 => logical(host.sheet_password(sheet)),
            7 => logical(host.sheet_limits(sheet).is_some()),
            8 => logical(host.book_protection().is_some_and(|own| own.windows)),
            // The type of the chart and its number of series, then those of a chart laid over it.
            9..=12 if chart => {
                let own = self.charts(sheet, matches!(item, 9 | 10))?;
                match (item, own.as_slice()) {
                    (9 | 11, [first]) => Ok(first.clone()),
                    (10 | 12, [_]) => Ok(number(0)),
                    _ => Err(unmodelled("a combined chart in GET.DOCUMENT")),
                }
            }
            9..=12 => {
                let used = self.used(sheet);
                Ok(number(used.map_or(0, |area| match item {
                    9 => area.first().row(),
                    10 => area.last().row(),
                    11 => area.first().column(),
                    _ => area.last().column(),
                })))
            }
            13 => Ok(number(self.program.windows.iter().filter(|window| window.own).count().max(1) as f64)),
            14 => Ok(number(match settings.calculation { -4135 => 3, 2 => 2, _ => 1 })),
            15 => logical(settings.iteration),
            16 => Ok(number(settings.max_iterations)),
            17 => Ok(number(f64::from_bits(settings.max_change_bits))),
            18 | 67 => logical(true),
            19 => logical(settings.precision_as_displayed),
            20 => logical(settings.date1904),
            // The four fonts of Excel 3 are all the standard font: name, size, bold, italic, underlined, struck out,
            // colour, outlined and shadowed.
            21..=29 => {
                let (name, size) = host.default_font().ok_or_else(|| unmodelled("the standard font"))?;
                across([(); 4].map(|()| match item { 21 => text(name), 22 => number(size), 27 => number(9), _ => CalcValue::logical(false) }))
            }
            30..=32 => {
                if let Some(own) = host.loaded().sheet(sheet).and_then(|own| own.consolidation()) {
                    return match item {
                        // `Data!$A$1:$C$6`, in the order of the file.
                        30 => across(own.areas.iter().map(|area| {
                            let Some((sheet, cells)) = area else {
                                return Err(unmodelled("a consolidation of a named area or another workbook"));
                            };
                            let corner = |own: &str| {
                                let row = own.find(|sign: char| sign.is_ascii_digit()).unwrap_or(own.len());
                                format!("${}${}", &own[..row], &own[row..])
                            };
                            let cells = cells.split(':').map(corner).collect::<Vec<_>>().join(":");
                            Ok(text(&format!("{}!{cells}", crate::automation::application::quoted_sheet(sheet))))
                        }).collect::<Result<Vec<_>, _>>()?),
                        31 => FUNCTIONS.iter().position(|name| *name == own.function).map(|at| number((at + 1) as f64))
                            .ok_or_else(|| unmodelled(format!("the function {} of a consolidation", own.function))),
                        _ if own.start_labels => Err(unmodelled("the starting labels of a consolidation")),
                        _ => across([own.top_labels, own.left_labels, own.links].map(CalcValue::logical)),
                    };
                }
                match item {
                    30 => Err(NOT_AVAILABLE),
                    // SUM, as GetInfoSample.xls has it.
                    31 => Ok(number(9)),
                    _ => across([false; 3].map(CalcValue::logical)),
                }
            }
            33 => logical(settings.calculate_before_save),
            34 => logical(self.in_file("fileSharing", "readOnlyRecommended", false)),
            35 => logical(self.file_has("fileSharing", "reservationPassword") || self.file_has("fileSharing", "hashValue")),
            36 => self.user(),
            37 => self.file_type(),
            38 => logical(definitions.axis_layouts().summary_after(sheet, Axis::Rows)),
            39 => logical(definitions.axis_layouts().summary_after(sheet, Axis::Columns)),
            40 => logical(self.in_file("workbookPr", "backupFile", false)),
            41 => Ok(number(match host.display_objects() {
                calc_doc::DisplayObjects::All => 1,
                calc_doc::DisplayObjects::Placeholders => 2,
                _ => 3,
            })),
            42 => across(self.objects(sheet).into_iter().map(|own| text(&own.name))),
            43 => logical(self.in_file("workbookPr", "saveExternalLinkValues", true)),
            44 => logical(host.held_protection(sheet).is_some_and(|held| held.objects)),
            // Windows arranged to scroll together, which no window here is.
            45 => Ok(number(0)),
            // What the macro function LINE.PRINT starts with.
            46 => across([text(""), number(4), number(76), number(2), number(2), number(66), CalcValue::logical(true)]),
            47 => logical(host.loaded().sheet(sheet).is_some_and(|own| own.lotus_evaluation())),
            48 => {
                let own = definitions.axis_layouts();
                let format = own.get(sheet, Axis::Columns, 0);
                Ok(number(host.column_characters_of(sheet, format)))
            }
            49..=65 | 69 | 77..=82 => self.printing(item, sheet, chart),
            66 => logical(host.loaded().sheet(sheet).is_some_and(|own| own.lotus_entry())),
            68 | 88 => Ok(text(&self.book_text())),
            70 => {
                let mut names: Vec<_> = definitions.pivots().sheet(sheet).into_iter().flat_map(|own| &own.tables).map(|own| text(&own.name)).collect();
                if names.len() == 1 { Ok(names.remove(0)) } else { across(names) }
            }
            71 => {
                // Excel lists its own styles whether or not the workbook uses them, but the two of links once they are used.
                let own = host.styles().cell_styles.iter().filter(|own| !own.hidden).map(|own| own.name.as_str());
                let built_in = calc_doc::cell_styles::built_in_cell_styles().iter().map(|own| own.name).filter(|name| !name.contains("Hyperlink"));
                let mut names: Vec<&str> = own.chain(built_in).collect();
                names.sort_by_key(|name| name.to_lowercase());
                names.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
                across(names.into_iter().map(text))
            }
            // Of the active chart only: an embedded chart is not active here.
            72 | 73 if chart && self.active_sheet()? == sheet => across(self.charts(sheet, item == 72)?),
            72 | 73 => Err(NOT_AVAILABLE),
            // No dialog of a dialog sheet runs.
            74 | 75 => Err(NOT_AVAILABLE),
            76 => Ok(text(&self.sheet_in_book(sheet)?)),
            83 => logical(host.held_protection(sheet).is_some_and(|held| held.scenarios)),
            84 => match self.program.circular_named.filter(|at| at.sheet() == sheet) {
                Some(at) => Ok(CalcValue::reference(ReferenceLike::cell(at))),
                None if self.program.circular.iter().any(|at| at.sheet() == sheet) => {
                    Err(unmodelled("GET.DOCUMENT(84) of a sheet with a circular reference beside another's"))
                }
                None => Err(NOT_AVAILABLE),
            },
            85 => logical(self.program.advanced_filter.contains(&sheet)),
            86 => logical(definitions.auto_filter(sheet).is_some()),
            87 => host.sheets().iter().position(|own| own.id() == sheet).map(|at| number((at + 1) as f64)).ok_or(NOT_AVAILABLE),
            // Undocumented, and FALSE everywhere.
            89 => logical(false),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    /// The items of the page setup and of the pages it gives.
    fn printing(&self, item: i64, sheet: SheetId, chart: bool) -> Answer {
        let host = self.host;
        let logical = |on: bool| Ok(CalcValue::logical(on));
        let read = |member: &str| crate::print_members::read(host, sheet, member).ok_or_else(|| unmodelled(format!("PageSetup.{member}")));
        let value = |member: &str| -> Answer {
            Ok(match read(member)? {
                PrintValue::Bool(on) => CalcValue::logical(on),
                PrintValue::Int(value) => number(value as f64),
                PrintValue::Real(value) => number(value),
                PrintValue::Text(value) => text(&value),
            })
        };
        let setup = host.model().definitions().page_setup(sheet);
        let failed = |why: String| unmodelled(format!("the pages of this sheet ({why})"));
        match item {
            49 => match read("FirstPageNumber")? {
                PrintValue::Int(crate::print_members::XL_AUTOMATIC) => Err(NOT_AVAILABLE),
                _ => value("FirstPageNumber"),
            },
            50 | 51 if chart => if item == 50 { Ok(number(1)) } else { Err(NOT_AVAILABLE) },
            // An empty sheet has no page to print.
            50 | 51 if self.used(sheet).is_none() => Ok(number(0)),
            50 | 51 | 64 | 65 => {
                let geometry = crate::print_plan::print_geometry(host, sheet);
                let limits = crate::printing::PrintLimits::FILE;
                let plan = crate::print_plan::print_plan(host, sheet, &geometry, (0, 0), limits).map_err(failed)?;
                match item {
                    50 => Ok(number(plan.pages.len() as f64)),
                    51 => crate::print_plan::note_pages(host, sheet, &plan, limits, |_| true).map(|pages| number(pages.len() as f64)).map_err(failed),
                    64 | 65 => {
                        let mut breaks: Vec<u32> = if item == 64 {
                            plan.breaks.rows.iter().map(|(row, _)| *row).collect()
                        } else {
                            plan.breaks.columns.iter().map(|(column, _)| *column).collect()
                        };
                        // A print area's end counts too.
                        breaks.extend(self.print_areas(sheet, "_xlnm.Print_Area")?.iter().map(|area| if item == 64 { area.last().row() + 1 } else { area.last().column() + 1 }));
                        breaks.sort_unstable();
                        breaks.dedup();
                        across(breaks.into_iter().map(number))
                    }
                    _ => Err(NO_SUCH_ITEM),
                }
            }
            52 => across(["left", "right", "top", "bottom", "header", "footer"].map(|side| number(crate::print_members::margin_inches(&setup, side)))),
            // PageSetup.Orientation says landscape of a chart sheet without a page setup, and Excel 16.0.20729 says portrait
            // here, until a macro reads that property. Which macros have read it is not kept.
            53 if chart && !setup.sections.contains_key("pageSetup") => Ok(number(1)),
            53 => value("Orientation"),
            54 | 55 => {
                let field = if item == 54 { "oddHeader" } else { "oddFooter" };
                Ok(text(&setup.headers.get(field).map(|own| own.to_string_lossy()).unwrap_or_default()))
            }
            56 => across(["CenterHorizontally", "CenterVertically"].map(value).into_iter().collect::<Result<Vec<_>, _>>()?),
            57 => value("PrintHeadings"),
            58 => value("PrintGridlines"),
            59 => value("BlackAndWhite"),
            // As large as on the screen: a file has no other choice since Excel 2007.
            60 if chart => Ok(number(1)),
            60 => Err(NOT_AVAILABLE),
            62 if chart => Ok(number(100)),
            61 => value("Order"),
            62 => match read("Zoom")? {
                PrintValue::Int(percent) => Ok(number(percent as f64)),
                _ => Err(NOT_AVAILABLE),
            },
            63 if matches!(read("Zoom")?, PrintValue::Int(_)) => Err(NOT_AVAILABLE),
            63 => across(["FitToPagesWide", "FitToPagesTall"].map(|member| match read(member) {
                Ok(PrintValue::Int(pages)) => number(pages as f64),
                _ => CalcValue::error(WorksheetErrorCode::NA),
            })),
            69 => logical(self.program.kept_flag(&format!("{sheet:?} DisplayPageBreaks"), false)),
            77 => value("PaperSize"),
            78 => {
                let dots = |name: &str| setup.get("pageSetup", name).and_then(|own| own.parse::<u16>().ok()).unwrap_or(600);
                across([number(dots("horizontalDpi")), number(dots("verticalDpi"))])
            }
            79 => value("Draft"),
            80 => logical(!matches!(read("PrintComments")?, PrintValue::Int(-4142))),
            81 => Ok(text(&self.print_areas(sheet, "_xlnm.Print_Area")?.into_iter().map(a1).collect::<Vec<_>>().join(","))),
            // The rows, then the columns.
            _ => {
                let titles = self.print_areas(sheet, "_xlnm.Print_Titles")?;
                let line = |letter: char, first: u32, last: u32| if first == last { format!("{letter}{first}") } else { format!("{letter}{first}:{letter}{last}") };
                let rows = titles.iter().find(|area| area.last().column() == calc_value::MAX_COLUMNS).map(|area| line('R', area.first().row(), area.last().row()));
                let columns = titles.iter().find(|area| area.last().row() == calc_value::MAX_ROWS).map(|area| line('C', area.first().column(), area.last().column()));
                across([rows, columns].map(|own| text(&own.unwrap_or_default())))
            }
        }
    }

    /// The areas of a sheet's print area or of its print titles.
    fn print_areas(&self, sheet: SheetId, name: &str) -> Result<Vec<GridArea>, Missing> {
        match crate::print_name(self.host, sheet, name).filter(|own| !own.is_empty()) {
            None => Ok(Vec::new()),
            Some(own) => crate::print_references(self.host, sheet, &own).map_err(|why| unmodelled(format!("the pages of this sheet ({why})"))),
        }
    }

    /// The type of each chart on the sheet, or its number of series.
    fn charts(&self, sheet: SheetId, types: bool) -> Result<Vec<CalcValue>, Missing> {
        self.host.model().definitions().charts(sheet).iter().map(|chart| {
            let first = chart.plots.first();
            if !types {
                return Ok(number(chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>() as f64));
            }
            let plot = first.ok_or_else(|| unmodelled("the type of an empty chart"))?;
            let across = plot.bar_direction.as_deref() == Some("bar");
            Ok(number(match plot.kind.as_str() {
                "areaChart" => 1,
                "barChart" => if across { 2 } else { 3 },
                "lineChart" => 4,
                "pieChart" => 5,
                "scatterChart" => 6,
                "area3DChart" => 7,
                "bar3DChart" => if across { 12 } else { 8 },
                "line3DChart" => 9,
                "pie3DChart" => 10,
                "radarChart" => 11,
                "surface3DChart" => 13,
                "doughnutChart" => 14,
                kind => return Err(unmodelled(format!("the number of the chart type {kind}"))),
            }))
        }).collect()
    }

    /// The workbook's folder, without a separator at its end.
    pub(super) fn folder(&self) -> Answer {
        let folder = self.host.file.as_ref().and_then(|file| file.folder.as_deref()).ok_or(NOT_AVAILABLE)?;
        let plain = folder.trim_end_matches(['/', '\\']);
        // The root of a drive or of the file system keeps its own.
        Ok(text(if plain.is_empty() || plain.ends_with(':') { folder } else { plain }))
    }

    pub(super) fn changed(&self) -> Answer {
        self.program.saved.map(|saved| CalcValue::logical(!saved)).ok_or_else(|| unmodelled("whether this workbook has changes"))
    }

    pub(super) fn user(&self) -> Answer {
        self.program.user_name.as_deref().map(text).ok_or_else(|| unmodelled("the user's name of a workbook without a program"))
    }

    /// The number of the file's type in SAVE.AS.
    pub(super) fn file_type(&self) -> Answer {
        let name = self.host.file.as_ref().filter(|file| file.folder.is_some()).map(|file| file.name.as_str());
        // A workbook that was never saved is of the type it would be saved in.
        let Some(name) = name else { return Ok(number(51)) };
        if name.to_lowercase().ends_with(".xls") {
            return Ok(number(56));
        }
        saving::format_number(name, self.host).map(|kind| number(kind as f64)).ok_or_else(|| unmodelled("this kind of file"))
    }

    pub(super) fn in_file(&self, element: &str, attribute: &str, default: bool) -> bool {
        self.host.loaded().workbook_attribute(element, attribute).map_or(default, |own| own != "0" && own != "false")
    }

    fn file_has(&self, element: &str, attribute: &str) -> bool {
        self.host.loaded().workbook_attribute(element, attribute).is_some()
    }
}
