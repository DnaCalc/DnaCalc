//! Copy, cut and paste. Inside the workbook the contract carries the cells whole. To and from other programs it is
//! text: copied cells go to the terminal's clipboard with the OSC 52 sequence, and a paste of the terminal comes in.

use crate::window::Window;
use calc_skin::clipboard::{COPY_CELL_LIMIT, Separator, decode_text, encode};
use calc_skin::grid::{Area, Key};
use calc_skin::{Interest, ModelChange, Operation, PasteContents, PastePart, Provenance, Refusal, Revision, WorkbookId, query};
use dna_skin_runtime::edits::special;
use dna_skin_runtime::client::{Changes, Seam};
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Clipboard {
    sequence: u64,
    copied: Option<(WorkbookId, u64)>,
    cut: Option<Cut>,
    /// What the terminal's clipboard should hold now. The loop takes it.
    pub out: Option<String>,
    /// The last text this window gave it: when that comes back, the cells are pasted and not the text.
    given: Option<String>,
    /// That copy is over: its text pastes nothing.
    over: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Cut {
    workbook: WorkbookId,
    revision: Revision,
    from: Area,
}

impl Window {
    pub(crate) fn copy(&self) -> Result<(), String> {
        let areas = self.areas();
        let workbook = self.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells first.")?.workbook;
        let copy = self.view(|view| {
            view.clipboard.sequence += 1;
            view.clipboard.over = false;
            view.clipboard.cut = None;
            view.clipboard.copied = Some((workbook, view.clipboard.sequence));
            view.clipboard.sequence
        });
        self.operate(match areas.as_slice() {
            [from] => Operation::CopyCells { workbook, copy, from: *from },
            _ => Operation::CopyAreas { workbook, copy, from: areas.clone() },
        });
        self.give_text(&areas);
        Ok(())
    }

    pub(crate) fn cut(&self) -> Result<(), String> {
        let areas = self.areas();
        let ([from], Some(stamp)) = (areas.as_slice(), self.stamp()) else {
            return Err("Select one rectangular range of worksheet cells.".into());
        };
        let copy = self.view(|view| {
            view.clipboard.sequence += 1;
            view.clipboard.over = false;
            view.clipboard.copied = None;
            view.clipboard.cut = Some(Cut { workbook: stamp.workbook, revision: stamp.model, from: *from });
            view.clipboard.sequence
        });
        self.update(|client| {
            client.cut_cells(stamp.workbook, copy, *from, || {});
            Changes::default()
        });
        self.give_text(&areas);
        Ok(())
    }

    /// The text that the terminal's clipboard should hold since the last time this was asked.
    pub fn copied_text(&self) -> Option<String> {
        self.view(|view| view.clipboard.out.take())
    }

    /// Puts the cells on the terminal's clipboard as the text they show. Several areas close up, as they do when they are
    /// pasted: the rows that some area has, and the columns. What does not go there is said, because the terminal still
    /// holds what was copied before.
    fn give_text(&self, areas: &[Area]) {
        let bands = |rows: bool| -> BTreeSet<(u32, u32)> {
            areas.iter().map(|area| if rows { (area.0.2, area.1.2) } else { (area.0.3, area.1.3) }).collect()
        };
        let (rows_of, columns_of) = (bands(true), bands(false));
        if areas.len() != rows_of.len() * columns_of.len() {
            // Areas that don't line up are not copied at all.
            return;
        }
        let count = |bands: &BTreeSet<(u32, u32)>| bands.iter().map(|(first, last)| u64::from(last - first) + 1).sum::<u64>();
        let few = count(&rows_of).saturating_mul(count(&columns_of)) <= COPY_CELL_LIMIT as u64;
        let each = |bands: BTreeSet<(u32, u32)>| bands.into_iter().flat_map(|(first, last)| first..=last).collect::<Vec<u32>>();
        let (rows_of, columns_of) = if few { (each(rows_of), each(columns_of)) } else {
            return self.say("Copied inside this workbook only: these are too many cells for the terminal's clipboard.");
        };
        self.ask(query::Cells { interest: Interest::Areas(areas.to_vec()) }, move |window, answer| {
            let mut rows = vec![vec![String::new(); columns_of.len()]; rows_of.len()];
            let mut refused = 0;
            for cell in answer.body.cells {
                refused += usize::from(matches!(cell.shown.provenance, Provenance::Refused { .. }));
                if let (Ok(row), Ok(column)) = (rows_of.binary_search(&cell.at.2), columns_of.binary_search(&cell.at.3)) {
                    rows[row][column] = cell.text;
                }
            }
            if refused > 0 {
                window.say(format!("Copied. {refused} of these cells could not be calculated: other programs get them as empty."));
            }
            let mut text = encode(&rows, Separator::Tab);
            // As in Excel's own copied text, so that a last row without a value is still a row when it comes back.
            if rows.len() > 1 {
                text.push_str("\r\n");
            }
            window.view(|view| {
                view.clipboard.given = Some(text.clone());
                view.clipboard.out = Some(text);
            });
        });
    }

    /// Pastes the copied cells, or moves the cut ones. `Ok(false)` when there are none.
    pub(crate) fn paste_cells(&self, label: &str, contents: PasteContents) -> Result<bool, String> {
        let Some(stamp) = self.stamp() else { return Ok(false) };
        let (cut, copied) = self.view(|view| (view.clipboard.cut, view.clipboard.copied));
        let areas = self.areas();
        let one = || match areas.as_slice() {
            [area] => Ok(*area),
            _ => Err("Select one rectangular range of worksheet cells.".to_owned()),
        };
        if let Some(cut) = cut.filter(|cut| cut.workbook == stamp.workbook) {
            self.view(|view| view.clipboard.cut = None);
            if cut.revision != stamp.model {
                self.refuse(Refusal::StaleSelection);
                return Ok(true);
            }
            if contents != special(PastePart::All) {
                return Err("Paste the cut cells before using Paste Special.".into());
            }
            let Area(first, last) = cut.from;
            let Key(sheet, generation, row, column) = one()?.0;
            let to = Area(one()?.0, Key(sheet, generation, row + last.2 - first.2, column + last.3 - first.3));
            to.area().ok_or("The cut cells would extend outside the worksheet.")?;
            if to != cut.from {
                self.submit("Cut and Paste", vec![ModelChange::MoveRange { from: cut.from, to, alert_before_overwriting: true }])?;
            }
            return Ok(true);
        }
        let Some((_, copy)) = copied.filter(|(workbook, _)| *workbook == stamp.workbook) else { return Ok(false) };
        self.submit(label, vec![ModelChange::PasteCopied { copy, to: one()?, contents }])?;
        Ok(true)
    }

    /// Enter on a sheet with copied cells pastes them once, as in Excel.
    pub(crate) fn paste_once(&self) -> Result<bool, String> {
        if self.peek(|client| client.copy_mark().is_none()) || !self.paste_cells("Paste", special(PastePart::All))? {
            return Ok(false);
        }
        self.forget_copy();
        Ok(true)
    }

    /// Escape: the copied cells are marked no more.
    pub(crate) fn forget_copy(&self) {
        self.view(|view| {
            view.clipboard.cut = None;
            view.clipboard.copied = None;
        });
        self.update(|client| {
            client.clear_copy_mark();
            Changes::default()
        });
    }

    /// Typing an entry ends the copy or cut, whoever made it (Excel 16.0.20729, 1 January 2027).
    pub(crate) fn end_copy(&self) {
        let held = self.view(|view| {
            let held = view.clipboard.cut.take().is_some() | view.clipboard.copied.take().is_some();
            view.clipboard.over |= held;
            held
        });
        if held || self.peek(|client| client.copy_mark().is_some()) {
            self.update(|client| {
                client.end_copy();
                Changes::default()
            });
        }
    }

    /// Text that the terminal pasted: into the draft, or over the cells from the active one on.
    pub(crate) fn paste_text(&self, text: &str) -> Result<(), String> {
        if self.mode().editing() {
            self.type_text(&text.replace("\r\n", "\n").replace('\r', "\n"));
            return Ok(());
        }
        let ends = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
        let ends = |text: &str| { let text = ends(text); text.strip_suffix('\n').map(str::to_owned).unwrap_or(text) };
        let ours = self.view(|view| view.clipboard.given.as_deref().is_some_and(|given| ends(given) == ends(text)));
        if ours && self.paste_cells("Paste", special(PastePart::All))? {
            return Ok(());
        }
        if ours && self.view(|view| view.clipboard.over) {
            return Err("Copy worksheet cells before pasting.".into());
        }
        let rows = decode_text(text);
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let areas = self.areas();
        let ([area], false) = (areas.as_slice(), width == 0) else {
            return Err("Select one rectangular range of worksheet cells.".into());
        };
        if rows.len() * width > COPY_CELL_LIMIT {
            return Err(format!("Paste at most {COPY_CELL_LIMIT} cells at a time."));
        }
        if !self.peek(|client| matches!(client.seam(), Seam::Idle)) {
            return Err("Finish the change in progress first.".into());
        }
        let Key(sheet, generation, top, left) = area.0;
        let last = Key(sheet, generation, top + rows.len() as u32 - 1, left + width as u32 - 1);
        last.cell().ok_or("The pasted text would extend outside the worksheet.")?;
        let changes = rows.into_iter().zip(top..).flat_map(|(fields, row)| {
            fields.into_iter().zip(left..).map(move |(text, column)| ModelChange::PasteText { at: Key(sheet, generation, row, column), text })
        }).collect();
        let batch = self.batch("Paste", changes)?;
        let (area, pasted) = (*area, Area(area.0, last));
        self.update(|client| client.paste_external(batch, area));
        self.select(pasted.0, vec![pasted]);
        Ok(())
    }
}
