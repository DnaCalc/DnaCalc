//! The application's clipboard for macros (dc-oxh8w.15): `Range.Copy` and `Range.Cut` without a
//! Destination capture the source as the host's immutable copy snapshot, and `Range.PasteSpecial` and
//! `Worksheet.Paste` write it through the host's one paste planner (`prepare_paste_oriented`, the route the
//! applications' paste takes). A Copy stays on the clipboard for further pastes; a pasted Cut is spent.
use super::*;
use crate::{
    CopySnapshot, PasteArithmetic, PasteCellOptions, PasteMode, PasteOptionsRefusal, PasteSource,
    SessionCommand, WorkbookCommand, prepare_paste_column_widths, prepare_paste_oriented,
};

/// The open bead that owns the clipboard remainders this file refuses.
const OWNER: &str = "dc-oxh8w.43";

const XL_PASTE_ALL: i64 = -4104;
const XL_PASTE_VALUES: i64 = -4163;
const XL_PASTE_FORMULAS: i64 = -4123;
const XL_PASTE_FORMATS: i64 = -4122;
const XL_PASTE_COMMENTS: i64 = -4144;
const XL_PASTE_VALIDATION: i64 = 6;
const XL_PASTE_ALL_EXCEPT_BORDERS: i64 = 7;
const XL_PASTE_FORMULAS_AND_NUMBER_FORMATS: i64 = 11;
const XL_PASTE_VALUES_AND_NUMBER_FORMATS: i64 = 12;
const XL_PASTE_COLUMN_WIDTHS: i64 = 8;
const XL_PASTE_COMMENTS_AND_NOTES: i64 = 21;
const XL_PASTE_ALL_USING_SOURCE_THEME: i64 = 13;
const XL_PASTE_ALL_MERGING_CONDITIONAL_FORMATS: i64 = 14;
const XL_PASTE_OPERATION_NONE: i64 = -4142;
const XL_PASTE_OPERATION_ADD: i64 = 2;
const XL_PASTE_OPERATION_SUBTRACT: i64 = 3;
const XL_PASTE_OPERATION_MULTIPLY: i64 = 4;
const XL_PASTE_OPERATION_DIVIDE: i64 = 5;
const NO_COMBINE: Combine = Combine {
    options: PasteCellOptions {
        arithmetic: None,
        skip_blanks: false,
    },
    column_widths: false,
    link: false,
};

/// What Paste Special does on top of the paste plan.
#[derive(Clone, Copy)]
struct Combine {
    options: PasteCellOptions,
    /// xlPasteColumnWidths: only the source columns' widths are pasted.
    column_widths: bool,
    /// The cells read the copied ones.
    link: bool,
}

/// What the last Copy or Cut left.
pub(crate) struct Clip {
    snapshots: Rc<[CopySnapshot]>,
    pub(super) cut: bool,
    /// Set when a page's Copy left it: the page's token for pasting it back.
    page: Option<PageCopy>,
    /// The tokens of the pages of other workbooks that took it over, one for each.
    lent: Vec<PageCopy>,
    /// What is marked. `None` once a person ended the mark with Esc: the page can still paste its own copy, and
    /// `CutCopyMode` reads False.
    marked: Option<MarkedArea>,
    /// Whether `Range.Insert` put it in once. The next Insert makes room only.
    inserted: bool,
    /// Set while Cut with a Destination in another workbook pastes it.
    straight: bool,
}

/// A page's Copy (the skin's clipboard token): which workbook and copy request left it, and the areas copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageCopy {
    /// The workbook the page copied from.
    pub workbook: u64,
    /// The page's copy request number.
    pub id: u64,
    /// The copied areas, as the page named them.
    pub areas: Vec<GridArea>,
}

impl Clip {
    pub(crate) fn page(&self) -> Option<&PageCopy> {
        self.page.as_ref()
    }
    pub(crate) fn page_of(&self, workbook: u64) -> Option<&PageCopy> {
        self.page.iter().chain(&self.lent).find(|page| page.workbook == workbook)
    }
    /// `page` can paste it from now on. A page of the workbook with the cells takes the place of the one that had it.
    pub(crate) fn give_to(&mut self, page: PageCopy) {
        if self.marked.is_some_and(|mark| mark.workbook == page.workbook) {
            self.page = Some(page);
        } else {
            self.lent.retain(|held| held.workbook != page.workbook);
            self.lent.push(page);
        }
    }
    pub(crate) fn snapshots(&self) -> Rc<[CopySnapshot]> {
        Rc::clone(&self.snapshots)
    }
    /// The marked cells were copied again, as they are now.
    pub(crate) fn renew(&mut self, now: CopySnapshot) {
        self.snapshots = Rc::from([now]);
    }
    pub(crate) fn from_page(snapshots: Vec<CopySnapshot>, page: PageCopy, cut: bool) -> Self {
        Self { snapshots: snapshots.into(), cut, page: Some(page), lent: Vec::new(), marked: None, inserted: false, straight: false }
    }
    pub(crate) fn marked(&self) -> Option<MarkedArea> {
        self.marked
    }
    pub(crate) fn mark(&mut self, area: MarkedArea) {
        self.marked = Some(area);
    }
    pub(crate) fn go_straight(&mut self) {
        self.straight = true;
    }
    pub(crate) fn was_inserted(&self) -> bool {
        self.inserted
    }
    /// It was put in, and the marked cells stand at `area` now.
    pub(crate) fn inserted(&mut self, area: GridArea) {
        self.inserted = true;
        if let Some(marked) = &mut self.marked {
            (marked.top, marked.left) = (area.first().row(), area.first().column());
            (marked.bottom, marked.right) = (area.last().row(), area.last().column());
        }
    }
    /// End the mark. Whether anything is left to keep: only a page's own copy is.
    pub(crate) fn unmark(&mut self) -> bool {
        self.marked = None;
        self.page.is_some() && !self.cut
    }
    pub(crate) fn is_cut(&self) -> bool {
        self.cut
    }
}

/// Where the copy of `named`, of which `copied` was taken, goes when `to` too reaches the last row: the same rows.
/// It fails where the whole of `named` doesn't fit under `to`.
pub(super) fn pasted_part(member: &str, named: GridArea, copied: GridArea, to: GridArea) -> Result<GridArea, AutoError> {
    let first = to.first();
    let all = named.row_count() == calc_value::MAX_ROWS && named.column_count() == calc_value::MAX_COLUMNS;
    if all && first != CellKey::new(to.sheet(), 1, 1).expect("A1") {
        return Err(AutoError::excel(1004, ALL_CELLS));
    }
    if named.row_count() > calc_value::MAX_ROWS - first.row() + 1 {
        return Err(if member == "Copy" { AutoError::excel(1004, NOT_THE_SAME_SIZE) } else { failed(member) });
    }
    Ok(if named != copied && to.last().row() == calc_value::MAX_ROWS && to.row_count() >= copied.row_count() {
        first_rows(to, copied.row_count())
    } else {
        to
    })
}

/// Excel's words for `Columns(1).Copy Range("F2")` (16.0.20729).
/// A paste that the host refuses, in Excel's own words where they are known.
pub(super) fn paste_failed(member: &str, why: String) -> AutoError {
    match crate::tables::says::found_in(&why) {
        Some(sentence) => AutoError::excel(1004, sentence),
        None => AutoError::excel(1004, format!("{member} failed: {why}")),
    }
}

pub(super) const NOT_THE_SAME_SIZE: &str = "You can't paste this here because the Copy area and paste area aren't the same size.  Select just one cell in the paste area or an area that's the same size, and try pasting again.";

/// Excel's words for the cells of a whole worksheet pasted on B2 (16.0.20729).
const ALL_CELLS: &str = "To copy all cells from another worksheet to this worksheet, make sure you paste them into the first cell (A1 or R1C1).";

fn first_rows(area: GridArea, rows: u32) -> GridArea {
    let last = CellKey::new(area.sheet(), area.first().row() + rows - 1, area.last().column()).expect("a row of the sheet");
    GridArea::new(area.first(), last).expect("one sheet")
}

fn failed(member: &str) -> AutoError {
    AutoError::excel(1004, format!("{member} method of Range class failed"))
}

impl WorkbookAutomation {
    pub(super) fn register_clipboard(handlers: &mut Handlers<Self>) {
        handlers.on(
            "Range",
            "PasteSpecial",
            InvokeKind::Method,
            Self::range_paste_special,
        );
        handlers.on(
            "Worksheet",
            "Paste",
            InvokeKind::Method,
            Self::worksheet_paste,
        );
        handlers.on(
            "Worksheet",
            "PasteSpecial",
            InvokeKind::Method,
            Self::worksheet_paste_special,
        );
    }

    /// Copy or Cut without a Destination: the source goes to the clipboard.
    pub(super) fn copy_to_clipboard(&self, target: &ObjectRef, cut: bool) -> Reply {
        self.with_range(target, |access, _, range, _| {
            if range.area_count() != 1 {
                return Err(AutoError::not_modelled(
                    "Range.Copy of several areas to the clipboard",
                    OWNER,
                ));
            }
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Range.Copy inside a worksheet invocation",
                    OWNER,
                ));
            };
            let area = range.areas()[0];
            let taken = if cut { CopySnapshot::capture(session.host(), area) } else { CopySnapshot::capture_copy(session.host(), &[area]) };
            let snapshot =
                taken.map_err(|e| {
                    AutoError::excel(
                        1004,
                        format!(
                            "{} method of Range class failed: {e}",
                            if cut { "Cut" } else { "Copy" }
                        ),
                    )
                })?;
            let clip = Clip { snapshots: Rc::from([snapshot]), cut, page: None, lent: Vec::new(), marked: None, inserted: false, straight: false };
            let marked = MarkedCopy::new(self.workbook_identity()?, range.areas()[0], clip);
            self.runtime().execute_app(self.actor(), AppCommand::MarkCopy(marked))?;
            Ok(AutoValue::Bool(true))
        })
    }

    /// Range.PasteSpecial(Paste, Operation, SkipBlanks, Transpose) onto the range.
    fn range_paste_special(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let given =
            |index: usize| !matches!(call.arg(index), AutoValue::Missing | AutoValue::Empty);
        let paste = if given(0) {
            geometry::integer(call.arg(0))?
        } else {
            XL_PASTE_ALL
        };
        let mode = match paste {
            // Within one workbook the source theme is the destination's.
            XL_PASTE_ALL | XL_PASTE_ALL_USING_SOURCE_THEME => PasteMode::AllSpecial,
            XL_PASTE_ALL_MERGING_CONDITIONAL_FORMATS => PasteMode::AllMergingConditionalFormats,
            // Excel ww22: xlPasteCommentsAndNotes is a 1004 and leaves the destination's note.
            XL_PASTE_COMMENTS_AND_NOTES => return Err(failed("PasteSpecial")),
            XL_PASTE_COLUMN_WIDTHS => PasteMode::Formats,
            XL_PASTE_VALIDATION => PasteMode::Validation,
            XL_PASTE_COMMENTS => PasteMode::Comments,
            XL_PASTE_VALUES => PasteMode::Values,
            XL_PASTE_FORMULAS => PasteMode::Formulas,
            XL_PASTE_FORMATS => PasteMode::Formats,
            XL_PASTE_ALL_EXCEPT_BORDERS => PasteMode::AllExceptBorders,
            XL_PASTE_FORMULAS_AND_NUMBER_FORMATS => PasteMode::FormulasAndNumberFormats,
            XL_PASTE_VALUES_AND_NUMBER_FORMATS => PasteMode::ValuesAndNumberFormats,
            _ => {
                return Err(AutoError::not_modelled(
                    format!("Range.PasteSpecial Paste:={paste} "),
                    "dc-2rjye",
                ));
            }
        };
        let operation = if given(1) {
            geometry::integer(call.arg(1))?
        } else {
            XL_PASTE_OPERATION_NONE
        };
        let arithmetic = match operation {
            XL_PASTE_OPERATION_NONE => None,
            XL_PASTE_OPERATION_ADD => Some(PasteArithmetic::Add),
            XL_PASTE_OPERATION_SUBTRACT => Some(PasteArithmetic::Subtract),
            XL_PASTE_OPERATION_MULTIPLY => Some(PasteArithmetic::Multiply),
            XL_PASTE_OPERATION_DIVIDE => Some(PasteArithmetic::Divide),
            _ => return Err(failed("PasteSpecial")),
        };
        // A copied shape comes too, its corner in the first cell.
        if paste == XL_PASTE_ALL && self.runtime().app.copied_objects.borrow().is_some() {
            let mut first = None;
            self.with_range(target, |_, _, range, _| {
                first = Some(range.areas()[0].first());
                Ok(AutoValue::Empty)
            })?;
            let sheet = self.invoke_named(target, "Worksheet", InvokeKind::Get, &[])?;
            if let AutoValue::Object(sheet) = sheet
                && let Some(pasted) = self.paste_objects(&sheet, call, first)
            {
                return pasted;
            }
        }
        // Cells that were cut go by Paste alone.
        if self.runtime().app.clipboard.borrow().as_ref().is_some_and(|clip| clip.is_cut() && !clip.straight && clip.marked().is_some()) {
            return Err(failed("PasteSpecial"));
        }
        let flag = |index: usize| geometry::flag(call.arg(index), false);
        let combine = Combine {
            options: PasteCellOptions {
                arithmetic,
                skip_blanks: flag(2)?,
            },
            ..NO_COMBINE
        };
        let transpose = flag(3)?;
        if paste == XL_PASTE_COLUMN_WIDTHS {
            // Excel ww21/ww24: Transpose and every Operation are ignored when pasting column widths.
            return self.paste_clip(
                target,
                call,
                mode,
                false,
                false,
                Combine {
                    column_widths: true,
                    ..combine
                },
            );
        }
        let pasted = self.paste_clip(target, call, mode, transpose, false, combine)?;
        if paste == XL_PASTE_FORMATS {
            self.looks_changed(target, call, false)?;
        }
        Ok(pasted)
    }

    /// Worksheet.PasteSpecial(Format, Link, DisplayAsIcon, IconFileName, IconIndex, IconLabel, NoHTMLFormatting):
    /// the clipboard's cells pasted at the selection. Link is not modelled.
    fn worksheet_paste_special(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 7 {
            return Err(geometry::bad_count());
        }
        let given =
            |index: usize| !matches!(call.arg(index), AutoValue::Missing | AutoValue::Empty);
        if given(0) {
            call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
            // Copied cells go by no format at all, "Text" neither: that is for what another program put on the clipboard, which
            // a macro doesn't reach here (Excel 16.0.20729).
            return Err(AutoError::excel(1004, ""));
        }
        for (index, what) in [(1, "Link"), (2, "DisplayAsIcon")] {
            if geometry::flag(call.arg(index), false)? {
                return Err(AutoError::not_modelled(
                    format!("Worksheet.PasteSpecial {what}"),
                    OWNER,
                ));
            }
        }
        if (3..7).any(given) {
            return Err(AutoError::not_modelled(
                "Worksheet.PasteSpecial icon and HTML options",
                OWNER,
            ));
        }
        self.paste_clip(target, call, PasteMode::All, false, true, NO_COMBINE)
    }

    /// Worksheet.Paste(Destination, Link): everything, at Destination or at the selection.
    fn worksheet_paste(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        if matches!(call.arg(1), AutoValue::Bool(true)) {
            // A link goes to the selection only.
            if !matches!(call.arg(0), AutoValue::Missing | AutoValue::Empty) {
                return Err(AutoError::excel(1004, "Paste method of Worksheet class failed"));
            }
            return self.paste_clip(target, call, PasteMode::All, false, true, Combine { link: true, ..NO_COMBINE });
        }
        let at = match call.arg(0) {
            AutoValue::Object(destination) => {
                let mut first = None;
                self.with_range(destination, |_, _, range, _| {
                    first = Some(range.areas()[0].first());
                    Ok(AutoValue::Empty)
                })?;
                first
            }
            _ => None,
        };
        if let Some(pasted) = self.paste_objects(target, call, at) {
            return pasted;
        }
        match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => {
                self.paste_clip(target, call, PasteMode::All, false, true, NO_COMBINE)
            }
            AutoValue::Object(destination) => {
                let destination = destination.clone();
                self.paste_clip(&destination, call, PasteMode::All, false, false, NO_COMBINE)
            }
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn paste_clip(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        mode: PasteMode,
        transpose: bool,
        at_selection: bool,
        combine: Combine,
    ) -> Reply {
        let member = call.label().to_string();
        let mut cut = false;
        // What the workbook of cells cut in another one does afterwards.
        let leaving = std::cell::RefCell::new(None);
        let opened = std::cell::Cell::new(None);
        // The sheet's protection leaves nothing of the paste, which is no error.
        let nothing = std::cell::Cell::new(false);
        let intent = |session: &HostSession, range: Option<ReferenceLike>| {
            let runtime = self.runtime();
            let clipboard = runtime.app.clipboard.borrow();
            let Some((clip, marked)) = clipboard.as_ref().and_then(|clip| Some((clip, clip.marked()?))) else {
                return Err(failed("PasteSpecial"));
            };
            let [taken] = clip.snapshots.as_ref() else {
                return Err(failed("PasteSpecial"));
            };
            let now = self.marked_now(session, clip);
            let snapshot = now.as_ref().unwrap_or(taken);
            let to = if at_selection {
                *session
                    .selection()
                    .areas
                    .first()
                    .ok_or_else(|| failed("Paste"))?
            } else {
                let range = range.ok_or_else(geometry::type_mismatch)?;
                if range.area_count() != 1 {
                    return Err(AutoError::not_modelled(
                        format!("{member} onto several areas"),
                        OWNER,
                    ));
                }
                range.areas()[0]
            };
            // Whole columns go as such; the cells from one down to the last row, as many as there are.
            let to = pasted_part("PasteSpecial", marked.area(), snapshot.area(), to)?;
            // One cell's values go into no merged area (Excel 16.0.20729).
            if matches!(mode.base(), PasteMode::Values | PasteMode::Formulas) && snapshot.area().cell_count() == 1 && snapshot.merges.is_empty() {
                let into = |merge: &GridArea| merge.contains(to.first()) && merge.contains(to.last());
                if session.host().merged_areas(to.sheet()).iter().any(into) {
                    return Err(AutoError::excel(1004, crate::tables::says::MERGED_SIZES));
                }
            }
            // Values keep the merged cell they go to, so they must be as large as it is (Excel 16.0.20729).
            if mode == PasteMode::Values && to.cell_count() == 1 {
                let merged = session.host().merged_areas(to.sheet()).iter().copied().find(|merge| merge.contains(to.first()));
                let from = snapshot.area();
                let turned = if transpose { (from.column_count(), from.row_count()) } else { (from.row_count(), from.column_count()) };
                if from.cell_count() > 1 && merged.is_some_and(|merge| (merge.row_count(), merge.column_count()) != turned) {
                    return Err(AutoError::excel(1004, NOT_THE_SAME_SIZE));
                }
            }
            // The paste writes its destination, and a Cut also clears its source.
            let written = Self::written_area(snapshot.area(), to, transpose);
            self.guard_area(session, written)?;
            let mode = if Self::protects_from_macros(session, to.sheet()) && !combine.column_widths {
                let Some(mode) = Self::mode_under_protection(session, to.sheet(), mode) else {
                    nothing.set(true);
                    return Err(geometry::type_mismatch());
                };
                if matches!(mode, PasteMode::All | PasteMode::AllSpecial | PasteMode::Formats | PasteMode::AllExceptBorders | PasteMode::AllMergingConditionalFormats) {
                    opened.set(Some(written));
                }
                mode
            } else {
                mode
            };
            let own = snapshot.is_of(session.host());
            if clip.cut && own {
                self.guard_area(session, snapshot.area())?;
            }
            if clip.cut && !own {
                let ready = crate::between_books::Leaving::new(&runtime, snapshot, session.host(), to.first());
                *leaving.borrow_mut() = Some(ready.map_err(|why| AutoError::excel(1004, format!("{member} failed: {why}")))?);
            }
            cut = clip.cut;
            if combine.column_widths {
                if clip.cut {
                    return Err(failed("PasteSpecial"));
                }
                let (target, edits) =
                    prepare_paste_column_widths(session.host(), snapshot, to)
                        .map_err(|_| failed("PasteSpecial"))?;
                self.guard_area(session, target)?;
                return Ok(SessionCommand::Edit { edits });
            }
            if combine.link && clip.cut {
                return Err(AutoError::excel(1004, "Paste method of Worksheet class failed"));
            }
            let plan = if combine.link {
                prepare_paste_oriented(session.host(), PasteSource::Link(snapshot), to, mode, transpose)
            } else if combine.options == PasteCellOptions::default() {
                session.host().prepare_range_transfer(snapshot, to, clip.cut, transpose, mode)
            } else {
                prepare_paste_oriented(session.host(), PasteSource::Snapshot { snapshot, cut: clip.cut }, to, mode, transpose)
            }
            .map_err(|why| paste_failed(&member, why))?;
            let plan = if combine.options != PasteCellOptions::default() {
                if clip.cut {
                    return Err(failed("PasteSpecial"));
                }
                plan.with_cell_options(session.host(), combine.options)
                    .map_err(|reason| match reason {
                        PasteOptionsRefusal::NotModelled(what) => AutoError::not_modelled(
                            format!("Range.PasteSpecial Operation {what}"),
                            OWNER,
                        ),
                        _ => failed("PasteSpecial"),
                    })?
            } else {
                plan
            };
            Ok(SessionCommand::Command(WorkbookCommand::Paste(plan)))
        };
        let fills = !matches!(mode, PasteMode::Formats | PasteMode::Validation | PasteMode::Comments);
        let pasted = self.mutate_table_pasting(target, call, fills, intent);
        if nothing.get() {
            return Ok(AutoValue::Bool(true));
        }
        pasted?;
        if let Some(area) = opened.take() {
            self.keep_unlocked(target, call, area)?;
        }
        if let Some(leaving) = leaving.take() {
            leaving.finish(crate::CommandIngress::Automation).map_err(|why| AutoError::excel(1004, format!("{member} failed: {why}")))?;
        }
        if cut {
            // A pasted Cut is spent; a Copy stays for further pastes.
            self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?;
        }
        Ok(AutoValue::Bool(true))
    }
}
