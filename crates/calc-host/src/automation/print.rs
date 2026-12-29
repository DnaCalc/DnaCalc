//! Printing for macro workbooks (dc-oxh8w.8): `Worksheet.PageSetup` and its members, the
//! `HPageBreaks` / `VPageBreaks` collections and `ResetAllPageBreaks`. Each member maps onto the
//! one stored `PageSetup` and the scoped `Print_Area` / `Print_Titles` names through
//! [`crate::print_members`], and writes go through `WorkbookCommand::PageSetup`, the command the
//! Page Setup UI uses. Handlers register where the descriptor describes the interface (see
//! `report.rs`); the others stay pending until the descriptor is regenerated on Windows.
//!
//! The collections list the automatic breaks of the pagination route print preview takes
//! (`crate::printing::paginate` through [`crate::print_plan`]) with the stored manual ones
//! (dc-oxh8w.11).

use super::report::report;
use super::*;
use crate::print_members::{self, PrintError, PrintValue};
use crate::print_plan;
use crate::{PageBreak, PageSetupChange, SessionCommand, WorkbookCommand};
use calc_object_model::{Descriptor, Handler, ReportItem};

/// What `PrintOut` or `PrintPreview` asks the page for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintJob {
    /// The sheets, in the order they print in.
    pub sheets: Vec<SheetId>,
    /// The cells to print, of a range on the one sheet; nothing for whole sheets.
    pub areas: Vec<calc_doc_model::value::GridArea>,
    /// The first and the last page of the whole job.
    pub pages: (Option<u32>, Option<u32>),
    /// How many times the job prints, one whole copy after another.
    pub copies: u32,
    /// Show the pages and leave printing to the person.
    pub preview: bool,
}

/// Whether the call asks for a preview, its first and last page, and how many copies.
fn output_mode(call: &Call<'_>) -> Result<(bool, (Option<u32>, Option<u32>), u32), AutoError> {
    let unsupported = || AutoError::not_modelled(format!("{} output options", call.label()), "dc-eqdas");
    if call.member.name == "PrintPreview" {
        return match call.arg(0) {
            AutoValue::Missing | AutoValue::Bool(_) => Ok((true, (None, None), 1)),
            _ => Err(unsupported()),
        };
    }
    for (index, value) in call.args.iter().enumerate() {
        match (index, value) {
            (0..=2, _)
            | (_, AutoValue::Missing)
            | (3 | 6, AutoValue::Bool(_))
            | (5 | 8, AutoValue::Bool(false)) => {}
            _ => return Err(unsupported()),
        }
    }
    let page = |at| match call.arg(at) {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        given => u32::try_from(geometry::integer(given)?).ok().filter(|page| *page > 0).map(Some).ok_or_else(refused),
    };
    Ok((matches!(call.arg(3), AutoValue::Bool(true)), (page(0)?, page(1)?), page(2)?.unwrap_or(1)))
}

const XL_PAGE_BREAK_MANUAL: i64 = -4135;
const XL_PAGE_BREAK_AUTOMATIC: i64 = -4105;
const XL_PAGE_BREAK_NONE: i64 = -4142;

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn error(e: PrintError) -> AutoError {
    match e {
        PrintError::Refused => refused(),
        PrintError::Mismatch => geometry::type_mismatch(),
    }
}

fn to_auto(value: PrintValue, member: &str) -> AutoValue {
    match value {
        PrintValue::Bool(b) => AutoValue::Bool(b),
        PrintValue::Int(n) => AutoValue::I4(n as i32),
        PrintValue::Real(r) => AutoValue::R8(r),
        PrintValue::Text(t) => {
            let _ = member;
            AutoValue::text(&t)
        }
    }
}

fn from_auto(value: &AutoValue) -> Result<PrintValue, AutoError> {
    Ok(match value {
        AutoValue::Bool(b) => PrintValue::Bool(*b),
        AutoValue::I2(v) => PrintValue::Int(i64::from(*v)),
        AutoValue::I4(v) => PrintValue::Int(i64::from(*v)),
        AutoValue::R4(v) => PrintValue::Real(f64::from(*v)),
        AutoValue::R8(v) => PrintValue::Real(*v),
        AutoValue::Text(_) => PrintValue::Text(value.as_text().unwrap_or_default()),
        _ => return Err(geometry::type_mismatch()),
    })
}

/// What Excel answers for the settings of a sheet's page that the page of a chart has none of.
fn chart_answer(member: &str) -> Option<Reply> {
    match member {
        "FitToPagesWide" | "FitToPagesTall" | "PrintArea" => Some(Err(refused())),
        "PrintGridlines" | "PrintHeadings" | "Order" | "PrintTitleRows" | "PrintTitleColumns" => Some(Ok(AutoValue::Error(2042))),
        _ => None,
    }
}

/// Whether Excel refuses to change this setting of a chart's page.
fn chart_refusal(member: &str, value: &PrintValue, on_a_sheet: bool) -> Result<(), AutoError> {
    match member {
        "PrintComments" | "PrintErrors" => Err(AutoError::excel(5, "Invalid procedure call or argument")),
        "Order" | "PrintArea" | "PrintTitleRows" | "PrintTitleColumns" => Err(refused()),
        "PrintGridlines" | "PrintHeadings" if !on_a_sheet => Err(refused()),
        "Zoom" if *value == PrintValue::Bool(false) => Err(refused()),
        _ => Ok(()),
    }
}

/// One page break as the collections list it: where it falls, the stored manual break when there is one.
struct BreakLine {
    line: u32,
    stored: Option<PageBreak>,
    partial: bool,
}

/// The attributes of `pageSetup` that hold `PrintQuality`.
const QUALITIES: [&str; 2] = ["horizontalDpi", "verticalDpi"];

impl WorkbookAutomation {
    pub(super) fn register_print(handlers: &mut Handlers<Self>) -> Vec<String> {
        let mut pending = Vec::new();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            let descriptor = Descriptor::get();
            let present = descriptor.id(interface).is_some_and(|id| {
                let id = descriptor.default_interface(id);
                descriptor.member(id, member, kind).is_some()
            });
            if present {
                handlers.on(interface, member, kind, handler);
            } else {
                pending.push(format!("{interface}.{member} ({kind:?})"));
            }
        };
        use InvokeKind::{Get, Method, Put};
        on("Worksheet", "PageSetup", Get, Self::sheet_page_setup);
        on("Worksheet", "PrintPreview", Method, Self::worksheet_print);
        on("Worksheet", "PrintOut", Method, Self::worksheet_print);
        on("Range", "PrintPreview", Method, Self::range_print);
        on("Range", "PrintOut", Method, Self::range_print);
        on("Worksheet", "HPageBreaks", Get, Self::sheet_h_breaks);
        on("Sheets", "HPageBreaks", Get, Self::selected_sheets_breaks);
        on("Sheets", "VPageBreaks", Get, Self::selected_sheets_breaks);
        on("Worksheet", "VPageBreaks", Get, Self::sheet_v_breaks);
        on(
            "Worksheet",
            "ResetAllPageBreaks",
            Method,
            Self::sheet_reset_breaks,
        );
        for member in print_members::MEMBERS {
            on("PageSetup", member, Get, Self::page_setup_get);
            on("PageSetup", member, Put, Self::page_setup_put);
        }
        for page in ["FirstPage", "EvenPage"] {
            on("PageSetup", page, Get, |m, t, c| {
                no_args(c)?;
                m.collection(t, "Page", ReportItem::HeaderPage(c.member.name == "FirstPage"))
            });
        }
        for place in print_members::HEADER_PLACES {
            on("Page", place, Get, |m, t, c| {
                no_args(c)?;
                let ReportItem::HeaderPage(first) = Self::report_key(t)?.2 else {
                    return Err(AutoError::not_modelled(format!("{} of one of the printed pages", c.label()), "dc-3zb90"));
                };
                let at = print_members::HEADER_PLACES.iter().position(|name| *name == c.member.name).unwrap_or(0);
                m.collection(t, "HeaderFooter", ReportItem::HeaderText(first, at as u8))
            });
        }
        on("HeaderFooter", "Text", Get, |m, t, c| {
            no_args(c)?;
            let member = Self::header_member(t)?;
            m.read_host(t, |s, sheet, _| print_members::read(s.host(), sheet, &member).map(|v| to_auto(v, &member)).ok_or_else(refused))
        });
        on("HeaderFooter", "Text", Put, |m, t, c| {
            if c.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            let (_, sheet, _) = Self::report_key(t)?;
            let (member, value) = (Self::header_member(t)?, from_auto(c.arg(0))?);
            m.print_change(sheet, c.label(), |s| print_members::write(s.host(), sheet, &member, &value).map_err(error))
        });
        on("PageSetup", "PrintQuality", Get, |m, t, c| {
            let side = Self::quality_side(c.args.first())?;
            m.read_host(t, |s, sheet, _| {
                let setup = s.host().model().definitions().page_setup(sheet);
                let dpi = |name| setup.get("pageSetup", name).and_then(|dpi| dpi.parse().ok()).unwrap_or(600);
                let both = QUALITIES.map(|name| AutoValue::I4(dpi(name)));
                match side {
                    Some(side) => Ok(both[side].clone()),
                    None => Ok(AutoValue::Array(Box::new(AutoArray::vector(1, both.into())))),
                }
            })
        });
        on("PageSetup", "PrintQuality", Put, |m, t, c| {
            let (sides, value) = match c.args.as_slice() {
                [value] => (0..2, value),
                [side, value] => match Self::quality_side(Some(side))? {
                    Some(side) => (side..side + 1, value),
                    None => (0..2, value),
                },
                _ => return Err(geometry::bad_count()),
            };
            let (_, sheet, _) = Self::report_key(t)?;
            let given = |side: usize| match value {
                AutoValue::Array(both) => both.values.get(side).ok_or_else(refused),
                value => Ok(value),
            };
            let mut attributes = Vec::new();
            for side in sides {
                let dpi = geometry::integer(given(side)?)?;
                if !(1..=9600).contains(&dpi) {
                    return Err(refused());
                }
                attributes.push(("pageSetup".to_owned(), QUALITIES[side].to_owned(), Some(dpi.to_string())));
            }
            m.print_change(sheet, c.label(), |_| Ok(PageSetupChange { attributes: attributes.clone(), ..Default::default() }))
        });
        on("Range", "PageBreak", Get, Self::range_page_break);
        on("Range", "PageBreak", Put, Self::range_put_page_break);
        // The pages that the notes take at the end of the sheet.
        on("Worksheet", "PrintedCommentPages", Get, |m, t, c| {
            no_args(c)?;
            let AutoValue::Object(setup) = m.invoke_named(t, "PageSetup", Get, &[])? else { return Err(geometry::type_mismatch()) };
            if geometry::integer(&m.invoke_named(&setup, "PrintComments", Get, &[])?)? != 1 {
                return Ok(AutoValue::I4(0));
            }
            m.read_host(&setup, |session, sheet, _| {
                let (host, limits) = (session.host(), crate::printing::PrintLimits::FILE);
                print_plan::print_plan(host, sheet, &print_plan::print_geometry(host, sheet), (0, 0), limits)
                    .and_then(|plan| print_plan::note_pages(host, sheet, &plan, limits, |_| true))
                    .map(|pages| AutoValue::I4(pages.len() as i32))
                    .map_err(|reason| AutoError::excel(1004, reason))
            })
        });
        on("PageSetup", "Pages", Get, Self::page_setup_pages);
        on("Pages", "Count", Get, Self::pages_count);
        on("Pages", "Item", Get, Self::pages_item);
        on("Pages", "_Default", Get, Self::pages_item);
        for (collection, one) in [("HPageBreaks", "HPageBreak"), ("VPageBreaks", "VPageBreak")] {
            on(collection, "Count", Get, Self::breaks_count);
            on(collection, "Item", Get, Self::breaks_item);
            on(collection, "_Default", Get, Self::breaks_item);
            on(collection, "Add", Method, Self::breaks_add);
            on(one, "Location", Get, Self::break_location);
            on(one, "Type", Get, Self::break_type);
            on(one, "Type", Put, Self::break_put_type);
            on(one, "Extent", Get, Self::break_extent);
            on(one, "Delete", Method, Self::break_delete);
        }
        pending
    }

    /// The text of a first or even page that `target` stands for, as `print_members` names it.
    fn header_member(target: &ObjectRef) -> Result<String, AutoError> {
        let ReportItem::HeaderText(first, at) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        Ok(format!("{}.{}", if first { "FirstPage" } else { "EvenPage" }, print_members::HEADER_PLACES[usize::from(at)]))
    }

    /// `PrintQuality(1)` is the horizontal one and 2 the vertical one; without an index it is both.
    fn quality_side(index: Option<&AutoValue>) -> Result<Option<usize>, AutoError> {
        match index {
            None | Some(AutoValue::Missing | AutoValue::Empty) => Ok(None),
            Some(index) => match geometry::integer(index)? {
                side @ 1..=2 => Ok(Some(side as usize - 1)),
                _ => Err(refused()),
            },
        }
    }

    /// The printing members the committed descriptor does not describe yet.
    pub fn print_members_pending(&self) -> Vec<String> {
        Self::register_print(&mut Handlers::new())
    }

    fn sheet_page_setup(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.collection(target, "PageSetup", ReportItem::PageSetup)
    }

    fn worksheet_print(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let ObjectKey::Worksheet { sheet, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        self.print_sheets(target, call, &[sheet], &[])
    }

    /// `Range.PrintOut`: the cells of the range, each of its areas from a page of its own, whatever the print area is.
    fn range_print(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let mut areas = Vec::new();
        self.with_range(target, |_, _, range, _| {
            areas = range.areas().to_vec();
            Ok(AutoValue::Empty)
        })?;
        let sheet = areas.first().ok_or_else(geometry::type_mismatch)?.sheet();
        self.print_sheets(target, call, &[sheet], &areas)
    }

    /// Prints `areas` of the one worksheet, or the whole of each sheet as one job without any.
    pub(super) fn print_sheets(&self, target: &ObjectRef, call: &Call<'_>, sheets: &[SheetId], areas: &[calc_doc_model::value::GridArea]) -> Reply {
        self.with_write(|session| {
            let metadata = self.metadata()?;
            self.validate(target, &metadata)?;
            if session.automation_print_active() {
                return Err(AutoError::not_modelled("Printing from a BeforePrint handler", "dc-oxh8w.55"));
            }
            let mut begin = || {
                let cancelled = session.notify_before_automation_print();
                self.context_changed(session);
                cancelled == Some(false)
            };
            // The workbook hears of a job that this carrier then cannot do.
            let asked = output_mode(call).and_then(|asked| match asked {
                (_, (None, None), 1) => Ok(asked),
                _ if areas.is_empty() => Ok(asked),
                _ => Err(AutoError::not_modelled("Range.PrintOut of some pages, or several copies,", "dc-eqdas")),
            });
            let (preview, pages, copies) = match asked {
                Ok(asked) => asked,
                Err(error) => return if begin() { Err(error) } else { Ok(AutoValue::Empty) },
            };
            let job = PrintJob { sheets: sheets.to_vec(), areas: areas.to_vec(), pages, copies, preview };
            if let Some(printed) = self.host.print_sheets(&job, &mut begin) {
                return printed.map(|()| AutoValue::Empty);
            }
            if !begin() {
                return Ok(AutoValue::Empty);
            }
            Err(AutoError::NotAvailableHere {
                capability: calc_object_model::descriptor::Need::Print,
                route: Some("DNA Calc in a browser or on the desktop"),
                subject: call.label(),
            })
        })
    }

    fn page_setup_pages(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (workbook, sheet, item) = Self::report_key(target)?;
        if matches!(item, ReportItem::ChartPage(_)) {
            return Ok(report(workbook, sheet, "Pages", item.clone()));
        }
        self.collection(target, "Pages", ReportItem::Pages)
    }

    fn printed_page_count(session: &HostSession, sheet: SheetId) -> Result<u32, AutoError> {
        print_plan::page_count(session.host(), sheet).map_err(|error| {
            AutoError::not_modelled(format!("PageSetup.Pages: {error}"), "dc-oxh8w.45")
        })
    }

    fn pages_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if matches!(Self::report_key(target)?.2, ReportItem::ChartPage(_)) {
            return Ok(AutoValue::I4(1));
        }
        self.read_host(target, |session, sheet, _| {
            let count = Self::printed_page_count(session, sheet)?;
            Ok(AutoValue::I4(count as i32))
        })
    }

    fn pages_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let index = geometry::integer(call.arg(0))?;
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |session, sheet, _| {
            let count = Self::printed_page_count(session, sheet)?;
            if !(1..=i64::from(count)).contains(&index) {
                return Err(AutoError::Status(0x8002_000B_u32 as i32));
            }
            Ok(report(
                workbook,
                sheet,
                "Page",
                ReportItem::Page(index as u32),
            ))
        })
    }

    /// `ActiveWindow.SelectedSheets.HPageBreaks`, as Excel's macro recorder writes it: one more goes to each of the sheets,
    /// and what it holds is the first one's (Excel 16.0.20729).
    fn selected_sheets_breaks(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let breaks = object(&call.member.name, target.key.clone());
        self.first_sheets_breaks(&breaks)?;
        Ok(AutoValue::Object(breaks))
    }

    /// The breaks of each worksheet of a collection of sheets, `None` for those of one sheet.
    fn breaks_of_sheets(&self, breaks: &ObjectRef) -> Result<Option<Vec<ObjectRef>>, AutoError> {
        if matches!(breaks.key, ObjectKey::Report { .. }) {
            return Ok(None);
        }
        let class = super::ownership::class_name(breaks);
        let mut found = Vec::new();
        for tab in self.tabs(&object("Sheets", breaks.key.clone()))? {
            if matches!(tab.key, ObjectKey::Worksheet { .. })
                && let Ok(AutoValue::Object(own)) = self.invoke_named(&tab, class, InvokeKind::Get, &[])
            {
                found.push(own);
            }
        }
        if found.is_empty() { Err(refused()) } else { Ok(Some(found)) }
    }

    fn first_sheets_breaks(&self, breaks: &ObjectRef) -> Result<Option<ObjectRef>, AutoError> {
        Ok(self.breaks_of_sheets(breaks)?.map(|mut found| found.remove(0)))
    }

    fn sheet_h_breaks(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.collection(target, "HPageBreaks", ReportItem::PageBreaks(true))
    }
    fn sheet_v_breaks(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.collection(target, "VPageBreaks", ReportItem::PageBreaks(false))
    }

    /// Dispatch one `PageSetupChange` as the Automation ingress; a change that changes nothing is
    /// not an error in Excel.
    pub(super) fn print_change(
        &self,
        sheet: SheetId,
        label: String,
        mut make: impl FnMut(&HostSession) -> Result<PageSetupChange, AutoError>,
    ) -> Reply {
        self.with_write(|session| {
            let change = make(session)?;
            let revision = session.host().revision().get();
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::PageSetup {
                    sheet,
                    revision,
                    change,
                }),
            );
            if let Some(e) = receipt.error {
                let text = format!("{e:?}");
                if !text.contains(crate::page_setup::NO_CHANGES) {
                    return Err(AutoError::not_modelled(
                        format!("{label}: {text}"),
                        "dc-oxh8w",
                    ));
                }
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn page_setup_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let member = call.member.name.clone();
        if matches!(Self::report_key(target)?.2, ReportItem::ChartPage(_)) {
            return self.chart_page_get(target, &member);
        }
        self.read_host(target, |s, sheet, _| {
            if crate::chart::is_chart_sheet(s.host(), sheet)
                && let Some(answer) = chart_answer(&member)
            {
                return answer;
            }
            if crate::chart::is_chart_sheet(s.host(), sheet)
                && let Some(PrintValue::Int(number)) = print_members::read(s.host(), sheet, &member)
                && (matches!(member.as_str(), "Orientation" | "PaperSize") || member == "FirstPageNumber" && number > 0)
            {
                return Ok(AutoValue::R8(number as f64));
            }
            print_members::read(s.host(), sheet, &member)
                .map(|v| to_auto(v, &member))
                .ok_or_else(refused)
        })
    }

    fn page_setup_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (_, sheet, _) = Self::report_key(target)?;
        let member = call.member.name.clone();
        let value = from_auto(call.arg(0))?;
        if matches!(Self::report_key(target)?.2, ReportItem::ChartPage(_)) {
            return self.chart_page_put(target, call, &value);
        }
        self.print_change(sheet, call.label(), |s| {
            // Excel 20625 ignores RightFooter writes in the object model's BeforePrint.
            if member.eq_ignore_ascii_case("RightFooter") && s.automation_print_active() {
                return Ok(PageSetupChange::default());
            }
            if crate::chart::is_chart_sheet(s.host(), sheet) {
                if s.host().held_protection(sheet).is_some_and(|held| !held.user_interface_only) {
                    return Err(refused());
                }
                chart_refusal(&member, &value, false)?;
                // A chart fills its page, which a macro can't change.
                if matches!(member.as_str(), "FitToPagesWide" | "FitToPagesTall" | "CenterHorizontally" | "CenterVertically") {
                    return Ok(PageSetupChange::default());
                }
            }
            print_members::write(s.host(), sheet, &member, &value).map_err(error)
        })
    }

    /// The page setup of a chart on a worksheet. Excel takes every value and keeps the paper's direction, the scale and
    /// the headers; a chart prints on the page of its sheet, so nothing here prints by them. They last until the
    /// workbook is closed.
    fn chart_page_get(&self, target: &ObjectRef, member: &str) -> Reply {
        if let Some(answer) = chart_answer(member) {
            return self.real_chart(target, |_| ()).and(answer);
        }
        self.real_chart(target, |chart| {
            let held = chart.settings.get(&format!("page/{member}"));
            let number = |usual: i32| held.and_then(|held| held.parse().ok()).unwrap_or(usual);
            match member {
                "Orientation" => AutoValue::R8(f64::from(number(2))),
                "PaperSize" => AutoValue::R8(1.0),
                "Zoom" => AutoValue::I4(number(100)),
                "LeftMargin" | "RightMargin" => AutoValue::R8(50.4),
                "TopMargin" | "BottomMargin" => AutoValue::R8(54.0),
                "HeaderMargin" | "FooterMargin" => AutoValue::R8(21.6),
                "FirstPageNumber" => AutoValue::I4(-4105),
                "PrintComments" => AutoValue::I4(-4142),
                "PrintErrors" => AutoValue::I4(0),
                "ScaleWithDocHeaderFooter" | "AlignMarginsHeaderFooter" => AutoValue::Bool(true),
                _ if print_members::HEADER_PLACES.contains(&member) => AutoValue::text(held.map_or("", String::as_str)),
                _ => AutoValue::Bool(false),
            }
        })
    }

    fn chart_page_put(&self, target: &ObjectRef, call: &Call<'_>, value: &PrintValue) -> Reply {
        let member = call.member.name.as_str();
        chart_refusal(member, value, true)?;
        let kept = match value {
            PrintValue::Int(number @ 1..=2) if member == "Orientation" => number.to_string(),
            PrintValue::Int(number @ 10..=400) if member == "Zoom" => number.to_string(),
            PrintValue::Text(text) if print_members::HEADER_PLACES.contains(&member) => text.clone(),
            _ if matches!(member, "Orientation" | "Zoom") => return Err(refused()),
            _ => return self.real_chart(target, |_| AutoValue::Empty),
        };
        self.change_chart(target, call, |chart| {
            chart.settings.insert(format!("page/{member}"), kept.clone());
            Ok(())
        })
    }

    // --- page breaks ---------------------------------------------------------------------

    fn breaks_direction(target: &ObjectRef) -> Result<bool, AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::PageBreaks(h) | ReportItem::PageBreak(h, _) => Ok(h),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn manual_lines(s: &HostSession, sheet: SheetId, horizontal: bool) -> Vec<PageBreak> {
        print_members::manual_breaks(
            &s.host().model().definitions().page_setup(sheet),
            horizontal,
        )
    }

    /// The breaks of one direction as Excel lists them (dc-oxh8w.11): the automatic breaks of the pagination route
    /// print preview takes, with the stored manual breaks, in position order. A pagination the route refuses
    /// (a partial-span manual break, titles inside the area) is refused here and not answered with a guess.
    fn break_lines(
        s: &HostSession,
        sheet: SheetId,
        horizontal: bool,
    ) -> Result<Vec<BreakLine>, AutoError> {
        let host = s.host();
        let manual = Self::manual_lines(s, sheet, horizontal);
        let geometry = print_plan::print_geometry(host, sheet);
        let plan = print_plan::print_plan(host, sheet, &geometry, (0, 0), crate::printing::PrintLimits::FILE)
            .map_err(|e| AutoError::not_modelled(format!("page breaks: {e}"), "dc-oxh8w"))?;
        // Excel calls a break partial when the print range does not start in the first column (row) of the sheet.
        let partial = if horizontal {
            plan.pages
                .iter()
                .map(|p| p.body.0.3)
                .min()
                .is_some_and(|c| c > 1)
        } else {
            plan.pages
                .iter()
                .map(|p| p.body.0.2)
                .min()
                .is_some_and(|r| r > 1)
        };
        let breaks = plan.breaks();
        let mut lines: std::collections::BTreeMap<u32, BreakLine> =
            std::collections::BTreeMap::new();
        for &(line, _) in if horizontal {
            &breaks.rows
        } else {
            &breaks.columns
        } {
            lines.insert(
                line,
                BreakLine {
                    line,
                    stored: None,
                    partial,
                },
            );
        }
        for b in manual {
            lines.insert(
                b.id + 1,
                BreakLine {
                    line: b.id + 1,
                    stored: Some(b),
                    partial,
                },
            );
        }
        Ok(lines.into_values().collect())
    }

    /// How many of the breaks count: a break right behind the last cell that prints does, one further off doesn't
    /// (Excel 16.0.20729).
    fn counted(s: &HostSession, sheet: SheetId, horizontal: bool, lines: &[BreakLine]) -> usize {
        let geometry = print_plan::print_geometry(s.host(), sheet);
        let printed = print_plan::print_areas(s.host(), sheet, "", &geometry, (0, 0)).unwrap_or_default();
        let used = printed.first().map_or((0, 0), |area| (area.last().row(), area.last().column()));
        let last = if horizontal { used.0 } else { used.1 };
        lines.iter().filter(|line| last > 0 && line.line <= last + 1).count()
    }

    fn breaks_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if let Some(own) = self.first_sheets_breaks(target)? {
            return self.breaks_count(&own, call);
        }
        let horizontal = Self::breaks_direction(target)?;
        self.read_host(target, |s, sheet, _| {
            let lines = Self::break_lines(s, sheet, horizontal)?;
            Ok(AutoValue::I4(Self::counted(s, sheet, horizontal, &lines) as i32))
        })
    }

    fn breaks_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        if let Some(own) = self.first_sheets_breaks(target)? {
            return self.breaks_item(&own, call);
        }
        let horizontal = Self::breaks_direction(target)?;
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |s, sheet, _| {
            let index = geometry::integer(call.arg(0))?;
            let lines = Self::break_lines(s, sheet, horizontal)?;
            let counted = &lines[..Self::counted(s, sheet, horizontal, &lines)];
            let found = usize::try_from(index - 1).ok().and_then(|n| counted.get(n));
            let b = found.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?;
            Ok(report(
                workbook,
                sheet,
                if horizontal {
                    "HPageBreak"
                } else {
                    "VPageBreak"
                },
                ReportItem::PageBreak(horizontal, b.line),
            ))
        })
    }

    /// `HPageBreaks.Add(Before)` / `VPageBreaks.Add(Before)`: a manual break before the row (or
    /// column) of the cell. A break already there stays one.
    fn breaks_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        if let Some(all) = self.breaks_of_sheets(target)? {
            let mut made = Ok(AutoValue::Empty);
            for own in all.iter().rev() {
                made = self.breaks_add(own, call);
                made.as_ref().map_err(Clone::clone)?;
            }
            return made;
        }
        let horizontal = Self::breaks_direction(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let range = self.source_range(target, call.arg(0), sheet)?;
        if range.area_count() != 1 {
            return Err(refused());
        }
        let first = range.areas()[0].first();
        let line = if horizontal {
            first.row()
        } else {
            first.column()
        };
        self.print_change(sheet, call.label(), |s| {
            let setup = s.host().model().definitions().page_setup(sheet);
            let areas = print_members::break_areas(s.host(), sheet, None).map_err(|_| refused())?;
            let breaks = print_members::with_break_in_areas(&setup, horizontal, line, &areas)
                .map_err(error)?;
            Ok(Self::break_change(horizontal, breaks))
        })?;
        Ok(report(
            workbook,
            sheet,
            if horizontal {
                "HPageBreak"
            } else {
                "VPageBreak"
            },
            ReportItem::PageBreak(horizontal, line),
        ))
    }

    fn break_change(horizontal: bool, breaks: Vec<PageBreak>) -> PageSetupChange {
        if horizontal {
            PageSetupChange {
                row_breaks: Some(breaks),
                ..Default::default()
            }
        } else {
            PageSetupChange {
                column_breaks: Some(breaks),
                ..Default::default()
            }
        }
    }

    fn break_of(target: &ObjectRef) -> Result<(bool, u32), AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::PageBreak(h, line) => Ok((h, line)),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn break_here(
        s: &HostSession,
        sheet: SheetId,
        horizontal: bool,
        line: u32,
    ) -> Result<BreakLine, AutoError> {
        Self::break_lines(s, sheet, horizontal)?
            .into_iter()
            .find(|b| b.line == line)
            .ok_or_else(refused)
    }

    fn break_location(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (horizontal, line) = Self::break_of(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.read_host(target, |s, sheet, _| {
            Self::break_here(s, sheet, horizontal, line).map(|_| ())
        })?;
        let at = if horizontal {
            CellKey::new(sheet, line, 1)
        } else {
            CellKey::new(sheet, 1, line)
        }
        .map_err(|_| refused())?;
        let area = GridArea::new(at, at).map_err(|_| refused())?;
        self.with_target(target, |access, _| {
            self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells)
        })
    }

    fn break_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (horizontal, line) = Self::break_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let b = Self::break_here(s, sheet, horizontal, line)?;
            let kind = if b.stored.is_some() {
                XL_PAGE_BREAK_MANUAL
            } else {
                XL_PAGE_BREAK_AUTOMATIC
            };
            Ok(AutoValue::I4(kind as i32))
        })
    }

    fn break_extent(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (horizontal, line) = Self::break_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let b = Self::break_here(s, sheet, horizontal, line)?;
            Ok(AutoValue::I4(match &b.stored {
                Some(stored) => print_members::break_extent(stored, horizontal),
                None if b.partial => 2,
                None => 1,
            } as i32))
        })
    }

    fn break_remove(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (horizontal, line) = Self::break_of(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.print_change(sheet, call.label(), |s| {
            if Self::break_here(s, sheet, horizontal, line)?
                .stored
                .is_none()
            {
                return Err(refused());
            }
            let setup = s.host().model().definitions().page_setup(sheet);
            Ok(Self::break_change(
                horizontal,
                print_members::without_break(&setup, horizontal, line),
            ))
        })
    }

    fn break_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.break_remove(target, call)
    }

    /// Whether the break of `Range.PageBreak` is above the first row, or left of the first column of whole columns, with
    /// the line it is at.
    fn range_break(range: &ReferenceLike) -> (bool, u32) {
        let area = range.areas()[0];
        let columns = area.row_count() == calc_value::MAX_ROWS && area.column_count() < calc_value::MAX_COLUMNS;
        if columns { (false, area.first().column()) } else { (true, area.first().row()) }
    }

    fn range_page_break(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let session = Self::session_of(access, call)?;
            let (horizontal, line) = Self::range_break(range);
            if Self::manual_lines(session, range.sheet(), horizontal).iter().any(|held| held.id + 1 == line) {
                return Ok(AutoValue::I4(XL_PAGE_BREAK_MANUAL as i32));
            }
            let lines = Self::break_lines(session, range.sheet(), horizontal)?;
            Ok(AutoValue::I4(if lines.iter().any(|held| held.line == line) { XL_PAGE_BREAK_AUTOMATIC } else { XL_PAGE_BREAK_NONE } as i32))
        })
    }

    fn range_put_page_break(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [kind] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let kind = geometry::integer(kind)?;
        let mut place = None;
        self.with_range(target, |_, meta, range, _| {
            place = Some((meta.workbook, range.sheet(), Self::range_break(range)));
            Ok(AutoValue::Empty)
        })?;
        let (workbook, sheet, (horizontal, line)) = place.ok_or_else(refused)?;
        match kind {
            XL_PAGE_BREAK_MANUAL => {
                let (class, item) = (if horizontal { "HPageBreaks" } else { "VPageBreaks" }, ReportItem::PageBreaks(horizontal));
                let AutoValue::Object(breaks) = report(workbook, sheet, class, item) else { return Err(refused()) };
                self.invoke_named(&breaks, "Add", InvokeKind::Method, &[AutoValue::Object(target.clone())])?;
                Ok(AutoValue::Empty)
            }
            // Only a break that somebody set can be taken away.
            XL_PAGE_BREAK_NONE | XL_PAGE_BREAK_AUTOMATIC => self.print_change(sheet, call.label(), |s| {
                let mut held = Self::manual_lines(s, sheet, horizontal);
                held.retain(|held| held.id + 1 != line);
                Ok(Self::break_change(horizontal, held))
            }),
            _ => Err(refused()),
        }
    }

    /// `HPageBreak.Type = xlPageBreakAutomatic` removes the manual break; `xlPageBreakManual`
    /// keeps it.
    fn break_put_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let kind = geometry::integer(call.arg(0))?;
        match kind {
            XL_PAGE_BREAK_MANUAL => {
                let (horizontal, line) = Self::break_of(target)?;
                let (_, sheet, _) = Self::report_key(target)?;
                let found = self.read_host(target, |s, sheet, _| {
                    Self::break_here(s, sheet, horizontal, line)
                        .map(|b| AutoValue::Bool(b.stored.is_some()))
                })?;
                if matches!(found, AutoValue::Bool(true)) {
                    return Ok(AutoValue::Empty);
                }
                // An automatic break set to manual stays where it is and is stored.
                self.print_change(sheet, call.label(), |s| {
                    let setup = s.host().model().definitions().page_setup(sheet);
                    let areas = print_members::break_areas(s.host(), sheet, None).map_err(|_| refused())?;
                    let breaks = print_members::with_break_in_areas(&setup, horizontal, line, &areas)
                        .map_err(error)?;
                    Ok(Self::break_change(horizontal, breaks))
                })
            }
            XL_PAGE_BREAK_AUTOMATIC => {
                let (horizontal, line) = Self::break_of(target)?;
                let stored = self.read_host(target, |s, sheet, _| {
                    Self::break_here(s, sheet, horizontal, line)
                        .map(|b| AutoValue::Bool(b.stored.is_some()))
                })?;
                if matches!(stored, AutoValue::Bool(true)) {
                    self.break_remove(target, call)
                } else {
                    Ok(AutoValue::Empty)
                }
            }
            _ => Err(refused()),
        }
    }

    fn sheet_reset_breaks(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.print_change(sheet, call.label(), |s| {
            let setup = s.host().model().definitions().page_setup(sheet);
            let automatic =
                |v: &[PageBreak]| v.iter().filter(|b| !b.manual).copied().collect::<Vec<_>>();
            Ok(PageSetupChange {
                row_breaks: Some(automatic(&setup.row_breaks)),
                column_breaks: Some(automatic(&setup.column_breaks)),
                ..Default::default()
            })
        })
    }
}
