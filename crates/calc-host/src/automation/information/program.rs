//! GET.WORKBOOK, GET.WORKSPACE, GET.WINDOW, DOCUMENTS and WINDOWS: the program with its workbooks and windows.
use super::*;
use calc_func::locale::{CurrencyNegativePattern, CurrencyPlacement, CurrencySpacing, DateComponentOrder, FormatProfile};
use std::collections::{BTreeMap, BTreeSet};

/// What the information functions say about the program around a workbook. A workbook that is calculated on its own has
/// the program Excel starts as, and refuses what only a program could say.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProgramView {
    /// The name of a workbook that has no file yet.
    pub(crate) book: String,
    pub(crate) r1c1: bool,
    pub(crate) user_name: Option<String>,
    pub(crate) default_file_path: Option<String>,
    pub(crate) screen_updating: bool,
    /// Whether cells are marked to be copied (2) or cut (3).
    pub(crate) mark: u8,
    /// Whether the workbook has no change since it was saved.
    pub(crate) saved: Option<bool>,
    pub(crate) read_only: bool,
    /// The sheets with rows that an advanced filter hides.
    pub(crate) advanced_filter: BTreeSet<SheetId>,
    pub(crate) selected_sheets: Vec<SheetId>,
    pub(crate) circular: Vec<CellKey>,
    /// The one of them that Excel names.
    pub(crate) circular_named: Option<CellKey>,
    /// The open workbooks' names, and whether each is an add-in.
    pub(crate) books: Vec<(String, bool)>,
    /// The windows, the active one first.
    pub(crate) windows: Vec<WindowView>,
    /// The settings of the program that a macro changed.
    pub(crate) kept: BTreeMap<String, CalcValue>,
    /// The functions of the loaded XLLs in lower case, since a workbook taken from a calculation has none.
    pub(crate) xll_functions: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowView {
    pub(crate) caption: String,
    pub(crate) book: String,
    pub(crate) addin: bool,
    /// Whether it shows the workbook that is asked about.
    pub(crate) own: bool,
    pub(crate) number: u32,
    /// `XlWindowState`.
    pub(crate) state: Option<i32>,
    pub(crate) flags: Vec<(&'static str, bool)>,
}

impl Default for ProgramView {
    fn default() -> Self {
        Self {
            book: "Book1".into(),
            r1c1: false,
            user_name: None,
            default_file_path: None,
            screen_updating: true,
            mark: 0,
            saved: None,
            read_only: false,
            advanced_filter: BTreeSet::new(),
            selected_sheets: Vec::new(),
            circular: Vec::new(),
            circular_named: None,
            books: Vec::new(),
            windows: Vec::new(),
            kept: BTreeMap::new(),
            xll_functions: BTreeSet::new(),
        }
    }
}

impl ProgramView {
    pub(super) fn open_book(&self, name: &str) -> bool {
        self.books.iter().any(|(own, _)| calc_value::workbook_names_equal(own, name))
    }

    pub(super) fn kept_flag(&self, member: &str, default: bool) -> bool {
        self.kept.get(member).and_then(CalcValue::as_logical).unwrap_or(default)
    }

    /// A setting of the program: what a macro set, else what Excel starts with.
    fn setting(&self, member: &str) -> Answer {
        self.kept.get(member).cloned().or_else(|| kept::application_default(member))
            .ok_or_else(|| unmodelled(format!("Application.{member}")))
    }
}

impl Asking<'_> {
    pub(super) fn get_workbook(&mut self, item: i64, name: Option<&CalcValue>) -> Answer {
        if !(1..=38).contains(&item) {
            return Err(NO_SUCH_ITEM);
        }
        // The name of a sheet names no workbook here.
        if self.text_of(name)?.is_some() && !self.sheet_of(name)?.1 {
            return Err(NOT_AVAILABLE);
        }
        let host = self.host;
        let logical = |on: bool| Ok(CalcValue::logical(on));
        let property = |read: fn(calc_doc::DocumentProperties) -> Option<String>| -> Answer {
            let own = host.document_properties().map_err(|_| unmodelled("the properties of this file"))?;
            Ok(text(&read(own).unwrap_or_default()))
        };
        match item {
            1 => across(host.sheets().iter().map(|sheet| self.sheet_in_book(sheet.id())).collect::<Result<Vec<_>, _>>()?.iter().map(|own| text(own))),
            3 => {
                let mut sheets = self.program.selected_sheets.clone();
                if sheets.is_empty() {
                    sheets.push(self.active_sheet()?);
                }
                across(sheets.into_iter().map(|sheet| self.sheet_in_book(sheet)).collect::<Result<Vec<_>, _>>()?.iter().map(|own| text(own)))
            }
            4 => Ok(number(host.sheets().len() as f64)),
            // There is no routing slip, nor a mail of Apple's PowerTalk: what GetInfoSample.xls has in a book without them.
            5 | 11 => logical(false),
            13 => Ok(number(0)),
            2 | 6..=10 | 12 | 23 | 25..=32 => Err(NOT_AVAILABLE),
            14 => logical(host.structure_protected()),
            15 => logical(host.book_protection().is_some_and(|own| own.windows)),
            16 => Ok(text(&self.book_text())),
            17 => logical(self.program.read_only),
            18 => self.get_document(35, None),
            19 => match self.get_document(35, None)?.as_logical() {
                Some(true) => Err(unmodelled("who may write a workbook that is reserved")),
                _ => Ok(text("")),
            },
            20 => self.file_type(),
            21 => logical(self.in_file("workbookPr", "backupFile", false)),
            22 => logical(self.in_file("workbookPr", "saveExternalLinkValues", true)),
            24 => self.changed(),
            33 => property(|own| own.title),
            34 => property(|own| own.subject),
            35 => property(|own| own.author),
            36 => property(|own| own.keywords),
            37 => property(|own| own.description),
            38 => Ok(text(&self.sheet_text(self.active_sheet()?)?)),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    pub(super) fn get_workspace(&mut self, item: i64) -> Answer {
        let host = self.host;
        let program = self.program;
        let logical = |on: bool| Ok(CalcValue::logical(on));
        let application = |read: fn(&calc_fml::ApplicationFacts) -> &Option<String>| {
            host.application.as_ref().and_then(|own| read(own).as_deref()).map(text).ok_or_else(|| unmodelled("this fact about the program"))
        };
        match item {
            1 => application(|own| &own.os_version),
            2 => application(|own| &own.release),
            // Fixed decimals are not modelled, so none are set.
            3 | 22 => Ok(number(0)),
            4 => logical(program.r1c1),
            5 => program.setting("DisplayScrollBars"),
            6 => program.setting("DisplayStatusBar"),
            7 => program.setting("DisplayFormulaBar"),
            8 => logical(!program.kept_flag("IgnoreRemoteRequests", false)),
            9 => match program.setting("TransitionMenuKey")? {
                none if none.as_text().is_none_or(|own| own.to_string_lossy().is_empty()) => Err(NOT_AVAILABLE),
                own => Ok(own),
            },
            10 => Ok(number(program.mark)),
            11 => program.setting("Left"),
            12 => program.setting("Top"),
            13 => program.setting("UsableWidth"),
            14 => program.setting("UsableHeight"),
            15 => Ok(number(match program.setting("WindowState")?.as_number() {
                Some(-4137.0) => 3,
                Some(-4140.0) => 2,
                _ => 1,
            })),
            // The alternate startup folder, unless the program was given one, and the places Go To went to.
            24 => match program.setting("AltStartupPath")? {
                none if none.as_text().is_none_or(|own| own.to_string_lossy().is_empty()) => Err(NOT_AVAILABLE),
                own => Ok(own),
            },
            41 => Err(NOT_AVAILABLE),
            34 => across([(); 5].map(|()| CalcValue::error(WorksheetErrorCode::NA))),
            16 | 17 | 39 | 49 | 53 | 62 => Err(NOT_AVAILABLE),
            // GetInfoSample.xls has large icons too, although Application.LargeButtons is False.
            18 | 19 | 21 | 42 | 43 | 69 => logical(true),
            20 => match program.selected_sheets.as_slice() {
                [] | [_] => Err(NOT_AVAILABLE),
                sheets => across(sheets.iter().map(|sheet| self.sheet_in_book(*sheet)).collect::<Result<Vec<_>, _>>()?.iter().map(|own| text(own))),
            },
            23 | 32 | 48 => Err(unmodelled("the folders Excel is installed in and starts from")),
            25 => program.setting("RecordRelative"),
            29 => program.setting("TransitionNavigKeys"),
            31 | 35 | 45 | 51 | 52 | 59 | 60 | 71 => logical(false),
            26 => self.user(),
            27 => Ok(text("")),
            28 => program.setting("TransitionMenuKeyAction"),
            38 => Ok(number(1)),
            // What the macro function LINE.PRINT starts with: setup, margins, lines on a page, and how it ends lines.
            30 => across([text(""), number(4), number(76), number(2), number(2), number(66), CalcValue::logical(false), CalcValue::logical(false), number(1)]),
            33 => across(["Worksheet", "Chart", "MS Excel 4.0 Macro", "International Macro Sheet", "MS Excel 5.0 Dialog"].map(text)),
            37 => {
                let environment = host.entry_environment();
                let fallback = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
                international(environment.profile.as_ref().unwrap_or(&fallback))
            }
            40 => logical(program.screen_updating),
            44 => Err(unmodelled("the functions that add-ins registered, asked for from a formula of the workbook")),
            46 => program.setting("MoveAfterReturn"),
            47 => Err(NO_SUCH_ITEM),
            50 => program.setting("DisplayFullScreen"),
            54 => program.setting("EditDirectlyInCell"),
            55 => program.setting("AlertBeforeOverwriting"),
            36 => program.setting("CellDragAndDrop"),
            56 => host.default_font().map(|(name, _)| text(name)).ok_or_else(|| unmodelled("the standard font")),
            57 => host.default_font().map(|(_, size)| number(size)).ok_or_else(|| unmodelled("the standard font")),
            58 => program.setting("DisplayRecentFiles"),
            // Excel's own four lists of days and months.
            61 => Ok(number(4)),
            // The program sends no mail.
            63 => Ok(number(0)),
            64 => program.setting("AskToUpdateLinks"),
            65 => program.setting("CopyObjectsWithCells"),
            66 => program.setting("SheetsInNewWorkbook"),
            67 => {
                let own = program.default_file_path.clone().or_else(|| host.application.as_ref()?.directory.clone());
                let own = own.ok_or_else(|| unmodelled("the default folder"))?;
                let plain = own.trim_end_matches(['/', '\\']);
                Ok(text(if plain.is_empty() || plain.ends_with(':') { &own } else { plain }))
            }
            68 => program.setting("ShowToolTips"),
            70 => program.setting("PromptForSummaryInfo"),
            72 => program.setting("ColorButtons"),
            73 => Ok(number(1)),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    pub(super) fn get_window(&mut self, item: i64, name: Option<&CalcValue>) -> Answer {
        let named = self.text_of(name)?;
        // The name of a sheet is as good as its workbook's: the window as it shows that sheet.
        let shown = if named.is_some() { self.sheet_of(name).ok().filter(|(_, names_book)| !names_book).map(|(sheet, _)| sheet) } else { None };
        let single = WindowView { caption: self.book_text(), book: self.book_text(), own: true, number: 1, ..Default::default() };
        let windows = if self.program.windows.is_empty() { std::slice::from_ref(&single) } else { &self.program.windows };
        let window = match named.as_deref() {
            _ if shown.is_some() => windows.iter().find(|window| window.own),
            None => windows.iter().find(|window| window.own),
            Some(name) => windows.iter().find(|window| calc_value::workbook_names_equal(&window.caption, name))
                .or_else(|| windows.iter().find(|window| calc_value::workbook_names_equal(&window.book, name))),
        }.ok_or(NO_SUCH_ITEM)?;
        if !window.own || window.number != 1 {
            return Err(unmodelled("GET.WINDOW of another workbook's window or of a second window"));
        }
        let sheet = shown.map_or_else(|| self.active_sheet(), Ok)?;
        // A chart sheet has no cells, headings or panes.
        if matches!(item, 8..=19 | 22 | 24) && crate::chart::is_chart_sheet(self.host, sheet) {
            return Err(NO_SUCH_ITEM);
        }
        let view = self.host.sheet_view(sheet).unwrap_or_default();
        let logical = |on: bool| Ok(CalcValue::logical(on));
        let frozen = view.frozen;
        let split = view.split.map(|(x, y)| (f64::from_bits(x), f64::from_bits(y)));
        let columns_split = frozen.map_or_else(|| split.is_some_and(|(x, _)| x > 0.0), |own| own.columns() > 0);
        let rows_split = frozen.map_or_else(|| split.is_some_and(|(_, y)| y > 0.0), |own| own.rows() > 0);
        let state = window.state.unwrap_or(-4143);
        let flag = |name: &str, default: bool| {
            Ok(CalcValue::logical(window.flags.iter().find(|(own, _)| *own == name).map_or(default, |(_, on)| *on)))
        };
        match item {
            1 => Ok(text(&self.sheet_or_book(sheet)?)),
            2 => Ok(number(window.number)),
            3..=6 | 28 => {
                let member = match item { 3 => "Left", 4 => "Top", 5 => "Width", 6 => "Height", _ => "TabRatio" };
                self.program.kept.get(&format!("Window {} {member}", window.number)).cloned().or_else(|| kept::window_default(member))
                    .ok_or_else(|| unmodelled(format!("Window.{member}")))
            }
            7 => logical(self.program.kept_flag("Window hidden", false)),
            8 => logical(view.show_formulas == Some(true)),
            9 => logical(view.show_grid_lines != Some(false)),
            10 => logical(view.show_row_col_headers != Some(false)),
            11 => logical(view.show_zeros != Some(false)),
            // The first eight indexes are the palette's own first colours a second time.
            12 => Ok(number(view.grid_color.filter(|own| *own < 64).map_or(0, |own| if own < 8 { own + 1 } else { own - 7 }))),
            13 | 14 => {
                let (top, left) = view.top_left.unwrap_or((1, 1));
                let (pane_top, pane_left) = view.pane_top_left.unwrap_or_else(|| {
                    frozen.map_or((top, left), |own| (top + own.rows(), left + own.columns()))
                });
                let (first, second) = if item == 13 { (left, pane_left) } else { (top, pane_top) };
                let list = match (columns_split, rows_split) {
                    (false, false) => {
                        let none = || CalcValue::error(WorksheetErrorCode::NA);
                        return across([number(first), none(), none(), none()]);
                    }
                    // Upper left, upper right, lower left, lower right.
                    (true, true) => if item == 13 { vec![first, second, first, second] } else { vec![first, first, second, second] },
                    (true, false) => if item == 13 { vec![first, second] } else { vec![first, first] },
                    (false, true) => if item == 13 { vec![first, first] } else { vec![first, second] },
                };
                across(list.into_iter().map(number))
            }
            15 | 16 => Err(unmodelled("how many rows and columns a pane shows")),
            // Column bit 0, row bit 1.
            17 => Ok(number(view.active_pane + 1)),
            18 => logical(columns_split),
            19 => logical(rows_split),
            20 => logical(state == -4137),
            21 => logical(false),
            22 => logical(view.show_outline_symbols != Some(false)),
            23 => Ok(number(match state { -4137 => 3, -4140 => 2, _ => 1 })),
            24 => logical(frozen.is_some()),
            25 => Ok(number(view.display_zoom())),
            26 => flag("DisplayHorizontalScrollBar", true),
            27 => flag("DisplayVerticalScrollBar", true),
            29 => flag("DisplayWorkbookTabs", true),
            30 => Ok(text(&self.sheet_in_book(sheet)?)),
            31 => Ok(text(&window.book)),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    /// Which entries a list function takes: 1 those of ordinary workbooks, 2 those of add-ins, 3 all.
    fn kinds(&mut self, operand: Option<&CalcValue>) -> Result<fn(bool) -> bool, Missing> {
        Ok(match self.count_of(operand)?.unwrap_or(1) {
            1 => |addin| !addin,
            2 => |addin| addin,
            3 => |_| true,
            _ => return Err(NO_SUCH_ITEM),
        })
    }

    /// DOCUMENTS(kind, pattern): the names of the open workbooks in the order in which they opened.
    /// Microsoft's help says alphabetic, but Excel 16.0 answers {"play.xlsx","Book2"}.
    pub(super) fn documents(&mut self, operands: &[CalcValue]) -> Answer {
        let kind = self.kinds(operands.first())?;
        let pattern = self.text_of(operands.get(1))?;
        let mut names: Vec<String> = if self.program.books.is_empty() {
            Some(self.book_text()).filter(|_| kind(false)).into_iter().collect()
        } else {
            self.program.books.iter().filter(|(_, addin)| kind(*addin)).map(|(name, _)| name.clone()).collect()
        };
        names.retain(|name| fits(name, pattern.as_deref()));
        across(names.iter().map(|name| text(name)))
    }

    /// WINDOWS(kind, pattern): the titles of the windows, the active one first.
    pub(super) fn windows(&mut self, operands: &[CalcValue]) -> Answer {
        let kind = self.kinds(operands.first())?;
        let pattern = self.text_of(operands.get(1))?;
        if self.program.windows.is_empty() {
            return across(Some(self.book_text()).filter(|name| kind(false) && fits(name, pattern.as_deref())).iter().map(|name| text(name)));
        }
        across(self.program.windows.iter().filter(|own| kind(own.addin) && fits(&own.caption, pattern.as_deref())).map(|own| text(&own.caption)))
    }
}

/// GET.WORKSPACE(37), the 45 items of Microsoft's page about the country, from the regional settings that the workbook calculates with.
/// Item 1 is the country of the program's language, English; item 2, the country chosen in Windows, has no counterpart
/// in the settings, so it is that of the locale. Excel 16.0 has a 46th item, the locale's name. The array separators are those of a region's English formulas.
fn international(profile: &FormatProfile) -> Answer {
    let flag = CalcValue::logical;
    let pattern = profile.short_date_pattern;
    let count = |letter: char| pattern.chars().filter(|own| own.eq_ignore_ascii_case(&letter)).count();
    let time = profile.system_time.unwrap_or("h:mm:ss AM/PM");
    let day_clock = !time.to_ascii_uppercase().contains("AM/PM") && !time.contains("tt");
    let comma = profile.decimal_separator == ",";
    let order = match profile.short_date_order {
        DateComponentOrder::Mdy => 0,
        DateComponentOrder::Dmy => 1,
        DateComponentOrder::Ymd => 2,
    };
    let negative = match profile.currency_negative_pattern {
        CurrencyNegativePattern::Parentheses => 0,
        CurrencyNegativePattern::LeadingMinus => 1,
        CurrencyNegativePattern::MinusOnAmount => 2,
        CurrencyNegativePattern::TrailingMinus => 3,
    };
    let before = matches!(profile.currency_placement, CurrencyPlacement::Before);
    let spaced = matches!(profile.currency_spacing, CurrencySpacing::Space);
    let country = country_code(profile.id.stable_name()).ok_or_else(|| unmodelled("the country number of this region"))?;
    let american = country == 1;
    across([
        number(1), number(country), text(profile.decimal_separator), text(&profile.thousands_separator.replace('\u{a0}', " ")),
        text(profile.list_separator), text("R"), text("C"), text("r"), text("c"), text("["), text("]"), text("{"), text("}"),
        text(if comma { "\\" } else { "," }), text(";"), text("@"), text(profile.date_separator), text(profile.time_separator),
        text("y"), text("m"), text("d"), text("h"), text("m"), text("s"), text(profile.currency_symbol), text("General"),
        number(profile.currency_decimals), number(negative), number(2), number(3), number(3), number(order),
        flag(day_clock), flag(false), flag(!american), flag(!before && spaced), flag(before), flag(negative != 0),
        flag(true), flag(true), flag(count('m') >= 2), flag(count('d') >= 2), flag(count('y') >= 4), flag(order == 0),
        flag(time.starts_with("hh") || time.starts_with("HH")), text(profile.id.stable_name()),
    ])
}

/// The number Windows has for a region's country, which is the one it is telephoned with.
fn country_code(tag: &str) -> Option<u16> {
    const CODES: [(&str, u16); 44] = [
        ("US", 1), ("GB", 44), ("IE", 353), ("AU", 61), ("NZ", 64), ("ZA", 27), ("IN", 91), ("CA", 1), ("PH", 63), ("DE", 49),
        ("CH", 41), ("TR", 90), ("RU", 7), ("FI", 358), ("EE", 372), ("LV", 371), ("LT", 370), ("SK", 421), ("CZ", 420),
        ("NO", 47), ("FR", 33), ("ES", 34), ("PT", 351), ("IT", 39), ("NL", 31), ("PL", 48), ("BR", 55), ("JP", 81),
        ("KR", 82), ("CN", 86), ("HU", 36), ("SE", 46), ("DK", 45), ("MX", 52), ("CO", 57), ("CL", 56), ("AR", 54),
        ("TW", 886), ("RO", 40), ("GR", 30), ("HR", 385), ("SI", 386), ("UA", 380), ("BG", 359),
    ];
    let region = tag.rsplit_once('-')?.1;
    CODES.iter().find(|(own, _)| *own == region).map(|(_, code)| *code)
}
