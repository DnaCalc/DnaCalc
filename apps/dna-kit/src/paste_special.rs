//! Classic's workbook clipboard commands and Paste Special on the shared dialog frame.

use crate::dialog::{
    self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value,
};
use crate::edits::{pasted, special};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Batch, ModelChange, Operation, PasteArithmetic, PasteContents, PastePart, Refusal, Revision,
    Stamp, WorkbookId,
};
use leptos::prelude::*;
use std::sync::Arc;

pub const OPEN: &str = "classic.paste-special";
pub const SELECT_VALUES: &str = "classic.select-paste-special-values";
pub const LINK: &str = "classic.paste-link";
pub const FORMAT_PAINTER: &str = "classic.format-painter";
pub const PAINT_FORMATS: &str = "classic.paint-formats";
/// Paste (Ctrl+V): the copied cells, or text from another program (crate::system_clipboard).
pub const PASTE: &str = "classic.paste-all";

const PART: FieldId = "paste.part";
const ARITHMETIC: FieldId = "paste.operation";
const SKIP_BLANKS: FieldId = "paste.skip-blanks";
const TRANSPOSE: FieldId = "paste.transpose";
const LINK_BUTTON: FieldId = "paste.link";
const LINK_REQUESTED: FieldId = "paste.link-requested";
const COPY: FieldId = "paste.copy";
const PASTE_ALL: PasteContents = special(PastePart::All);
const PAINT: PasteContents = special(PastePart::Painted);

/// Cut and Paste also work while worksheet objects are selected.
const WITH_OBJECTS: &str = "!editing && !mode:key-tips && !mode:notebook-command && writable";

fn objects_selected(session: Session) -> bool {
    session.mode() == crate::InputMode::Object
}

struct Destination {
    target: Target,
    copy: u64,
}

impl Destination {
    fn batch(&self, label: &str, contents: PasteContents) -> Batch {
        paste_batch(&self.target, self.copy, label, contents)
    }
}

#[derive(Clone, Copy, Default)]
struct Clipboard(RwSignal<ClipboardState>);

#[derive(Clone, PartialEq, Eq)]
struct CopySource {
    workbook: WorkbookId,
    id: u64,
    areas: Arc<[Area]>,
    formats_only: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CutSource {
    workbook: WorkbookId,
    revision: Revision,
    id: u64,
    area: Area,
    grouped: bool,
    /// Whether the application holds this cut as its marked copy, so that a later mark ends it.
    marked: bool,
    /// The cells are in another open workbook.
    elsewhere: bool,
}

/// What someone else marked: a macro, a COM client or another page, in this workbook or in another open one. It has a
/// number of this page from the start and becomes the page's own copy when the page pastes it ([`Clipboard::take`]).
#[derive(Clone, Copy)]
struct ForeignMark {
    /// The workbook that can paste it.
    workbook: WorkbookId,
    id: u64,
    area: Area,
    cut: bool,
    elsewhere: bool,
}

/// Cells of another workbook that this page holds under its own number `id`.
#[derive(Clone, Copy)]
struct Elsewhere {
    id: u64,
    /// The number on the system clipboard: the one the other workbook's page gave them. `None` when a macro marked them.
    written: Option<u64>,
    area: Area,
}

impl Elsewhere {
    /// Whether text without a table is that of these cells: a large copy has no table on the system clipboard. Until the
    /// other page says what it wrote there, the text only has to have the size of the cells.
    fn is(&self, text: &str, written: Option<&calc_skin::WrittenCopy>) -> bool {
        if let Some(written) = written.filter(|written| self.written.is_none_or(|id| id == written.copy)) {
            return written.text == calc_skin::clipboard::text_name(text);
        }
        let rows = crate::system_clipboard::decode_text(text);
        self.area.area().is_some_and(|area| {
            rows.len() as u32 <= area.row_count() && rows.first().is_some_and(|row| row.len() as u32 == area.column_count())
        })
    }
}

/// Charts, pictures and shapes this page copied or cut.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ObjectSource {
    workbook: WorkbookId,
    id: u64,
}

#[derive(Clone, Copy)]
struct Painter {
    workbook: WorkbookId,
    copy: u64,
    locked: bool,
}

#[derive(Default)]
struct ClipboardState {
    sequence: u64,
    /// The last cut, or a copy that is over: its text on the system clipboard isn't pasted as another program's.
    last_spent: u64,
    pending: Option<CopySource>,
    copied: Option<CopySource>,
    outline: Option<CopySource>,
    cut: Option<CutSource>,
    /// The worksheets the cut was made on, when they were grouped.
    cut_sheets: Vec<Sheet>,
    foreign: Option<ForeignMark>,
    elsewhere: Option<Elsewhere>,
    /// The charts, pictures and shapes to paste. They and copied cells replace one another.
    objects: Option<ObjectSource>,
    painter: Option<Painter>,
    /// The text the last copy or cut put on the system clipboard: `text` is `None` until the
    /// clipboard took it, and stays `None` when it refused.
    system: Option<SystemText>,
    /// The number of the other page's copy that the clipboard can still hold until it takes this page's.
    before: Option<u64>,
}

struct SystemText {
    id: u64,
    text: Option<String>,
}

pub(crate) fn number_copies_from(session: Session, first: u64) {
    session.local::<Clipboard>().0.update(|state| {
        state.sequence = state.sequence.max(first);
    });
}

impl Clipboard {
    fn next_id(self) -> Result<u64, String> {
        self.0.with_untracked(|state| state.sequence.checked_add(1))
            .ok_or_else(|| "The workbook clipboard has no available identity.".into())
    }

    /// Before a copy or cut made here replaces what this page knows of the system clipboard: remember whose table is there.
    fn succeed(self, session: Session) {
        let written = session.written_copy().map(|written| written.copy);
        self.0.update(|state| {
            let waiting = state.system.as_ref().filter(|system| system.text.is_none()).and(state.before);
            state.before = written.or_else(|| state.elsewhere.and_then(|held| held.written)).or(waiting);
        });
    }

    /// The cut to paste next: this page's, or one someone else marked, which moves the cells as they are now.
    fn cut_for(self, stamp: Stamp) -> Option<CutSource> {
        self.0.with(|state| {
            state.cut.filter(|cut| cut.workbook == stamp.workbook).or_else(|| {
                state.foreign.filter(|mark| mark.cut && mark.workbook == stamp.workbook).map(|mark| CutSource {
                    workbook: mark.workbook,
                    revision: stamp.model,
                    id: mark.id,
                    area: mark.area,
                    grouped: false,
                    marked: true,
                    elsewhere: mark.elsewhere,
                })
            })
        })
    }

    fn painter_for(self, workbook: WorkbookId) -> Option<Painter> {
        self.0.with(|state| state.painter.filter(|painter| painter.workbook == workbook))
    }

    fn copy_for(self, stamp: Stamp) -> Result<u64, String> {
        let workbook = stamp.workbook;
        if self.painter_for(workbook).is_some() {
            return Err("Finish Format Painter or press Esc before pasting.".into());
        }
        if self.cut_for(stamp).is_some() {
            return Err("Paste the cut cells or press Esc before using Paste Special.".into());
        }
        self.0.with_untracked(|state| {
            if let Some(mark) = state.foreign.filter(|mark| mark.workbook == workbook) {
                return Some(mark.id);
            }
            [state.pending.as_ref(), state.copied.as_ref()].into_iter().flatten()
                .find(|copy| copy.workbook == workbook && !copy.formats_only).map(|copy| copy.id)
        })
            .ok_or_else(|| "Copy worksheet cells before pasting.".into())
    }

    fn destination(self, session: Session) -> Result<Destination, String> {
        let target = Target::selection(session)?;
        let copy = self.copy_for(session.stamp().ok_or("The workbook is unavailable.")?)?;
        if target.areas.len() != 1 {
            return Err("Select one rectangular range of worksheet cells.".into());
        }
        self.take(session);
        Ok(Destination { target, copy })
    }

    /// Make the copy someone else marked this page's own, so that it can be pasted as any copy of the page.
    fn take(self, session: Session) {
        let Some(mark) = self.0.with_untracked(|state| state.foreign.filter(|mark| !mark.cut)) else { return };
        let ForeignMark { workbook, id, area, elsewhere, .. } = mark;
        let copy = CopySource { workbook, id, areas: Arc::from([area]), formats_only: false };
        self.0.update(|state| {
            state.foreign = None;
            state.pending = Some(copy.clone());
            state.outline = (!elsewhere).then(|| copy.clone());
        });
        session.operate_then(Operation::TakeMarkedCopy { workbook, copy: id, from: area, elsewhere }, None, move |result| {
            self.settle(session, &copy, result.is_ok());
        });
    }

    /// The host answered for `copy`: it holds the cells now, or the page is back to what is marked.
    fn settle(self, session: Session, copy: &CopySource, accepted: bool) {
        self.0.update(|state| {
            if accepted && copy.id > state.last_spent && state.copied.as_ref().is_none_or(|older| older.id < copy.id) {
                state.copied = Some(copy.clone());
            }
            if state.pending.as_ref() == Some(copy) {
                state.pending = None;
            }
            if !accepted {
                if state.outline.as_ref() == Some(copy) {
                    state.outline = None;
                }
                if state.painter.is_some_and(|painter| painter.copy == copy.id) {
                    state.painter = None;
                }
            }
        });
        if !accepted {
            self.follow_foreign(session, untrack(|| session.copy_mark()));
        }
    }

    /// Hold what someone else marked, and put its text on the system clipboard as a copy made here does.
    fn follow_foreign(self, session: Session, mark: Option<calc_skin::CopyMarkArea>) {
        let mark = mark.filter(|mark| mark.elsewhere || mark.copy.is_none());
        let area = mark.map(|mark| (marked_area(mark), mark.cut));
        let elsewhere = mark.filter(|mark| mark.elsewhere);
        let workbook = untrack(|| session.stamp()).map(|stamp| stamp.workbook);
        let (Some((area, cut)), Some(workbook), Ok(id)) = (area, workbook, self.next_id()) else {
            if self.0.with_untracked(|state| state.foreign.is_some()) {
                self.0.update(|state| state.foreign = None);
            }
            return;
        };
        self.0.update(|state| {
            state.sequence = id;
            state.foreign = Some(ForeignMark { workbook, id, area, cut, elsewhere: elsewhere.is_some() });
            state.elsewhere = elsewhere.map(|mark| Elsewhere { id, written: mark.copy, area });
            state.objects = None;
            // The host holds one copy, and it is no longer the page's.
            state.copied = None;
            state.system = elsewhere.is_none().then_some(SystemText { id, text: None });
            if cut {
                state.last_spent = id;
            }
        });
        // The other workbook's page puts its cells on the system clipboard.
        if elsewhere.is_none() {
            self.publish(session, id, vec![area], true);
        }
    }

    fn copy(self, session: Session, paint: Option<bool>) -> Result<(), String> {
        let Target { workbook, areas, sheet, .. } = Target::selection(session)?;
        let group = session.selection().ok_or("Select worksheet cells first.")?.grouped;
        let id = self.next_id()?;
        let copy = CopySource {
            workbook, id, areas: Arc::from(areas.as_slice()), formats_only: paint.is_some(),
        };
        // Keep the system export on the active tab. The workbook clipboard and
        // recovery journal need the actual source on every tab, active first.
        let operation = match areas.as_slice() {
            _ if !group.is_empty() => {
                let mut from = areas.clone();
                for member in group.into_iter().filter(|member| *member != sheet) {
                    let on_member = |at: Key| Key(member.0, member.1, at.2, at.3);
                    from.extend(areas.iter().map(|area| Area(on_member(area.0), on_member(area.1))));
                }
                Operation::CopyAreas { workbook, copy: id, from }
            }
            [from] => Operation::CopyCells { workbook, copy: id, from: *from },
            _ => Operation::CopyAreas { workbook, copy: id, from: areas },
        };
        self.succeed(session);
        self.0.update(|state| {
            state.sequence = id;
            state.pending = Some(copy.clone());
            state.outline = Some(copy.clone());
            state.cut = None;
            state.foreign = None;
            state.elsewhere = None;
            state.objects = None;
            state.painter = paint.map(|locked| Painter { workbook, copy: id, locked });
            if paint.is_none() && matches!(operation, Operation::CopyCells { .. }) {
                state.system = Some(SystemText { id, text: None });
            }
        });
        let publish_after_capture = matches!(operation, Operation::CopyAreas { .. });
        if paint.is_none() && !publish_after_capture {
            self.publish(session, id, copy.areas.to_vec(), false);
        }
        session.operate_then(
            operation,
            paint.is_none().then(|| "Copied worksheet cells.".into()),
            move |result| {
                let accepted = result.is_ok_and(|stamp| stamp.workbook == workbook);
                // Only the host knows whether closing the gaps between
                // selected rows and columns gives a complete rectangle.
                // Keep the last published copy when it refuses a diagonal.
                let publish = accepted && paint.is_none() && publish_after_capture
                    && self.0.with_untracked(|state| state.sequence == id);
                if publish {
                    self.0.update(|state| state.system = Some(SystemText { id, text: None }));
                }
                self.settle(session, &copy, accepted);
                if publish {
                    self.publish(session, id, copy.areas.to_vec(), false);
                }
            },
        );
        Ok(())
    }

    fn toggle_painter(self, session: Session, locked: bool) -> Result<(), String> {
        let workbook = session.stamp().ok_or("The workbook is unavailable.")?.workbook;
        if let Some(painter) = self.painter_for(workbook) {
            self.0.update(|state| {
                if locked {
                    state.painter = Some(Painter { locked, ..painter });
                } else {
                    clear_painter(state, painter);
                }
            });
            if !locked {
                session.clear_copy_mark();
            }
            Ok(())
        } else {
            self.copy(session, Some(locked))
        }
    }

    fn paint(self, session: Session) -> Result<(), String> {
        let target = Target::selection(session)?;
        let Some(painter) = self.painter_for(target.workbook) else {
            return Err("Choose Format Painter first.".into());
        };
        if target.areas.len() != 1 {
            return Err("Select one rectangular target for Format Painter.".into());
        }
        let batch = paste_batch(&target, painter.copy, "Format Painter", PAINT);
        session.submit_then(batch, move || {
            let done = self.0.try_update(|state| {
                state.painter.is_some_and(|active| !active.locked) && clear_painter(state, painter)
            });
            if done == Some(true) {
                session.clear_copy_mark();
            }
        });
        Ok(())
    }

    fn cut(self, session: Session) -> Result<(), String> {
        let Target { workbook, revision, areas, .. } = Target::selection(session)?;
        let cut_sheets = session.selection().map(|selection| selection.grouped).unwrap_or_default();
        let grouped = !cut_sheets.is_empty();
        let [area] = areas.as_slice() else {
            return Err("Select one rectangular range of worksheet cells.".into());
        };
        let id = self.next_id()?;
        self.succeed(session);
        self.0.update(|state| {
            state.sequence = id;
            state.last_spent = id;
            state.cut = Some(CutSource { workbook, revision, id, area: *area, grouped, marked: false, elsewhere: false });
            state.cut_sheets = cut_sheets;
            state.foreign = None;
            state.elsewhere = None;
            state.objects = None;
            state.painter = None;
            state.pending = None;
            state.copied = None;
            state.outline = None;
            state.system = Some(SystemText { id, text: None });
        });
        self.publish(session, id, vec![*area], false);
        if grouped {
            // The application's mark is one sheet's, and a cut from a group must not look like that.
            session.clear_copy_mark();
        } else {
            session.mark_cut(workbook, id, *area, move || self.0.update(|state| {
                if let Some(cut) = state.cut.as_mut().filter(|cut| cut.id == id) {
                    cut.marked = true;
                }
            }));
        }
        Ok(())
    }

    /// The number of the copied objects to paste next.
    fn objects_for(self, stamp: Stamp) -> Option<u64> {
        self.0.with(|state| state.objects.filter(|held| held.workbook == stamp.workbook).map(|held| held.id))
    }

    /// Copy the selected charts, pictures and shapes. Cut takes them off the sheet once the workbook holds them, and they
    /// can be pasted more than once, as in Excel.
    fn copy_objects(self, session: Session, cut: bool) -> Result<(), String> {
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        let selection = session.selection().ok_or("Select a worksheet object first.")?;
        let (sheet, names) = selection.target.object_names().ok_or("Select a worksheet object first.")?;
        let names = names.to_vec();
        let id = self.next_id()?;
        let workbook = stamp.workbook;
        self.succeed(session);
        // The workbook takes the copy before anything asked for after it, so a Paste right behind it finds it.
        let before = self.0.try_update(|state| {
            state.sequence = id;
            (state.objects.replace(ObjectSource { workbook, id }), state.system.replace(SystemText { id, text: None }))
        });
        let copy = Operation::CopyObjects { workbook, copy: id, sheet, names: names.clone() };
        let notice = (!cut).then(|| "Copied worksheet objects.".into());
        session.operate_then(copy, notice, move |result| {
            if self.0.with_untracked(|state| state.sequence != id) {
                return;
            }
            if !result.is_ok_and(|stamp| stamp.workbook == workbook) {
                if let Some((objects, system)) = before {
                    self.0.update(|state| (state.objects, state.system) = (objects, system));
                }
                return;
            }
            let ended = self.0.try_update(|state| {
                let marked = state.cut.is_some() || state.outline.is_some() || state.foreign.is_some();
                (state.pending, state.copied, state.outline, state.cut, state.foreign, state.painter) = (None, None, None, None, None, None);
                marked
            });
            if ended == Some(true) {
                session.clear_copy_mark();
            }
            self.publish_objects(session, id, sheet, names.clone());
            if cut && let Some(stamp) = untrack(|| session.stamp()) {
                session.submit(crate::charts::batch(stamp, "Cut", ModelChange::DeleteObjects { sheet, names }));
            }
        });
        Ok(())
    }

    /// Other programs get the text in the shapes, and the name of an object without any.
    fn publish_objects(self, session: Session, id: u64, sheet: Sheet, names: Vec<String>) {
        session.ask_once(calc_skin::query::Objects { sheet }, move |answer| {
            let Ok(answer) = answer else { return };
            let rows = names.into_iter().map(|name| {
                let drawing = answer.body.drawings.iter().find(|drawing| drawing.name == name);
                vec![drawing.and_then(|drawing| Some(drawing.text.as_ref()?.join("\n"))).filter(|text| !text.is_empty()).unwrap_or(name)]
            }).collect();
            crate::system_clipboard::publish_rows(session, id, rows, move |text| self.published(session, id, text));
        });
    }

    /// Paste the copied objects: at the active cell, or beside the copied ones while an object is selected.
    fn paste_objects(self, session: Session) -> Result<bool, String> {
        let Some(stamp) = session.stamp() else { return Ok(false) };
        let Some(copy) = self.objects_for(stamp) else { return Ok(false) };
        let selection = session.selection().ok_or("Select a worksheet cell first.")?;
        let (sheet, at) = match selection.target.object_names() {
            Some((sheet, _)) => (sheet, None),
            None => {
                let at = selection.active.ok_or("Select a worksheet cell first.")?;
                (Sheet(at.0, at.1), Some(at))
            }
        };
        crate::charts::expect(session, sheet);
        session.submit(crate::charts::batch(stamp, "Paste", ModelChange::PasteObjects { copy, sheet, at }));
        Ok(true)
    }

    /// The system clipboard took the text of copy or cut `id`. The application's other pages hear of it, unless a newer
    /// one was made here.
    fn published(self, session: Session, id: u64, text: String) {
        let written = self.0.try_update(|state| {
            let system = state.system.as_mut().filter(|system| system.id == id)?;
            let name = calc_skin::clipboard::text_name(&text);
            system.text = Some(text);
            // The cells cut from grouped worksheets stay with this page: another one can only paste their text.
            let grouped = state.cut.is_some_and(|cut| cut.id == id && cut.grouped);
            Some(calc_skin::WrittenCopy { copy: id, text: name, cut: state.last_spent == id && !grouped })
        });
        if let Some(written) = written.flatten() {
            session.wrote_copy(written);
        }
    }

    /// Copy and Cut also put the cells' shown text on the system clipboard, for other programs.
    fn publish(self, session: Session, id: u64, areas: Vec<Area>, quiet: bool) {
        crate::system_clipboard::publish(session, id, areas, quiet, move |text| self.published(session, id, text));
    }

    /// Paste the payload captured by the browser. A plain text match, or text received
    /// while Copy is pending, uses the workbook's own snapshot. External tables retain
    /// the row and cell boundaries decoded from their markup.
    fn paste_system(self, session: Session, args: &serde_json::Value) -> Result<(), String> {
        use crate::system_clipboard::{ERROR_ARG, TABLE_ARG, TEXT_ARG, decode_text};
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        if self.painter_for(stamp.workbook).is_some() {
            return Err("Finish Format Painter or press Esc before pasting.".into());
        }
        if let Some(reason) = args.get(ERROR_ARG).and_then(|v| v.as_str()) {
            return Err(reason.to_owned());
        }
        let active = self.objects_for(stamp).or_else(|| self.cut_for(stamp).map(|cut| cut.id)).or_else(|| self.copy_for(stamp).ok());
        let written = session.written_copy();
        // A cut that another page wrote there and that is over now: its cells moved, or the mark was ended. This page knows
        // its own by the whole text.
        let own = self.0.with_untracked(|state| state.system.as_ref().map(|system| system.id));
        let spent = written.as_ref().filter(|written| written.cut && active.is_none() && own != Some(written.copy));
        if let Some(table) = args.get(TABLE_ARG) {
            use crate::system_clipboard::{COPY_ARG, STYLES_ARG, is_text_of};
            let rows: Vec<Vec<String>> = serde_json::from_value(table.clone()).map_err(|_| "Invalid clipboard table.")?;
            calc_skin::clipboard::matrix_shape(&rows)?;
            // A different program can copy the same visible numbers. Use the
            // workbook snapshot only for our own unaltered table. A consumed
            // cut still goes through paste_all so it cannot be entered twice.
            if let Some(id) = args.get(COPY_ARG).and_then(|v| v.as_u64()) {
                let ours = spent.is_some_and(|written| written.copy == id) || self.0.with_untracked(|state| {
                    if let Some(held) = state.elsewhere.filter(|held| active == Some(held.id) || state.last_spent == held.id) {
                        return held.written.is_none_or(|written| written == id);
                    }
                    let Some(system) = &state.system else { return false };
                    // A fast paste can still see the previous table while the
                    // browser is accepting the next Copy or Cut. Its number
                    // doesn't tell its age, and a page that is closed by now
                    // can have written it. Only a table that another page says
                    // it wrote since this copy is newer.
                    let newer = written.as_ref().is_some_and(|written| written.copy == id && state.before != Some(id));
                    let previous = id != system.id && !newer;
                    if active == Some(system.id) && system.text.is_none() && previous {
                        return true;
                    }
                    system.id == id && (active == Some(id) || state.last_spent == id)
                        // Both sides use our encoder. A trailing empty row
                        // here is a cell, unlike the platform's TSV terminator.
                        && system.text.as_ref().is_none_or(|written| is_text_of(written, &rows))
                });
                if ours {
                    return self.paste_all(session);
                }
            }
            let styles = args.get(STYLES_ARG).map(|value| serde_json::from_value(value.clone()))
                .transpose().map_err(|_| "Invalid clipboard styles.")?.unwrap_or_default();
            return self.paste_external(session, &rows, &styles);
        }
        let text = args.get(TEXT_ARG).and_then(|v| v.as_str()).ok_or("Missing clipboard text.")?;
        let internal = active.is_some();
        let elsewhere = self.0.with_untracked(|state| internal && state.elsewhere.is_some_and(|held| held.is(text, written.as_ref())));
        let spent = spent.is_some_and(|written| written.text == calc_skin::clipboard::text_name(text));
        let ours = spent || elsewhere || self.0.with_untracked(|state| match &state.system {
            // The browser can still return our cut text after the move consumed
            // the cut. Treat it as an internal paste so it cannot reinsert the
            // old display value as if another program had copied it.
            Some(SystemText { id, text: Some(written) }) =>
                (internal || *id == state.last_spent) && crate::system_clipboard::same_text(written, text),
            Some(SystemText { text: None, .. }) => internal,
            None => text.is_empty(),
        });
        if ours || text.is_empty() {
            return self.paste_all(session);
        }
        self.paste_external(session, &decode_text(text), &Default::default())
    }

    fn paste_external(self, session: Session, rows: &[Vec<String>], styles: &calc_skin::clipboard::TableStyles) -> Result<(), String> {
        crate::system_clipboard::enter_rows(session, rows, styles)?;
        // Another program has the clipboard now: the workbook's copy is over, as in Excel.
        self.0.update(|state| {
            state.pending = None;
            state.copied = None;
            state.outline = None;
            state.cut = None;
            state.foreign = None;
            state.elsewhere = None;
            state.objects = None;
            state.system = None;
        });
        session.forget_written_copy();
        session.clear_copy_mark();
        Ok(())
    }

    /// Paste inside the workbook: the cut cells move, the copied cells are pasted.
    fn paste_all(self, session: Session) -> Result<(), String> {
        if self.paste_objects(session)? || self.paste_cut(session)? {
            return Ok(());
        }
        let to = self.destination(session)?;
        session.submit(to.batch("Paste", PASTE_ALL));
        Ok(())
    }

    fn clear_cut(self, session: Session, cut: CutSource) {
        let foreign = self.0.try_update(|state| {
            if state.cut.is_some_and(|held| held.id == cut.id) {
                state.cut = None;
            }
            state.foreign.take_if(|held| held.id == cut.id).is_some()
        });
        if foreign == Some(true) {
            session.clear_copy_mark();
        }
    }

    fn paste_cut(self, session: Session) -> Result<bool, String> {
        let Some(stamp) = session.stamp() else { return Ok(false) };
        let Some(cut) = self.cut_for(stamp) else { return Ok(false) };
        if cut.elsewhere {
            let target = Target::selection(session)?;
            let [to] = target.areas.as_slice() else {
                return Err("Select one rectangular destination for the cut cells.".into());
            };
            session.operate_then(Operation::PasteCut { workbook: stamp.workbook, to: *to }, None, move |result| {
                if result.is_ok() {
                    self.0.update(|state| {
                        state.foreign.take_if(|held| held.id == cut.id);
                    });
                }
            });
            return Ok(true);
        }
        if cut.revision != stamp.model {
            self.clear_cut(session, cut);
            session.refuse(Refusal::StaleSelection);
            return Ok(true);
        }
        // Ungrouping must never turn a multi-sheet Cut into a move of just one layer.
        let grouped = session.selection().map(|selection| selection.grouped).unwrap_or_default();
        if cut.grouped && grouped.is_empty() {
            session.refuse(Refusal::Excel {
                reason: "You can't paste cells cut from grouped worksheets onto a single sheet.".into(),
            });
            return Ok(true);
        }
        let sheets = if cut.grouped { self.0.with_untracked(|state| state.cut_sheets.clone()) } else { Vec::new() };
        if grouped != sheets {
            return Err("Select the worksheets you cut from.".into());
        }
        let target = Target::selection(session)?;
        let [selected] = target.areas.as_slice() else {
            return Err("Select one rectangular destination for the cut cells.".into());
        };
        // Every sheet of the group moves its own cells: the page names those of the active one.
        let mut source = cut.area;
        if cut.grouped {
            for at in [&mut source.0, &mut source.1] {
                (at.0, at.1) = (selected.0.0, selected.0.1);
            }
        }
        let from = source.area().ok_or("The cut cells are outside the worksheet.")?;
        // Cut cells take their own size from the first selected cell on, whatever is selected (Excel 16.0.20625).
        let Key(slot, generation, row, column) = selected.0;
        let to = Area(selected.0, Key(slot, generation, row + from.row_count() - 1, column + from.column_count() - 1));
        let destination = to.area().ok_or("The cut cells would extend outside the worksheet.")?;
        if destination == from {
            self.clear_cut(session, cut);
        } else {
            session.submit_then(
                target.batch("Cut and Paste", ModelChange::MoveRange {
                    from: source, to, alert_before_overwriting: true,
                }),
                move || self.clear_cut(session, cut),
            );
        }
        Ok(true)
    }
}

fn clear_painter(state: &mut ClipboardState, painter: Painter) -> bool {
    if state.painter.is_none_or(|current| current.copy != painter.copy) {
        return false;
    }
    state.painter = None;
    if state.outline.as_ref().is_some_and(|outline| outline.id == painter.copy) {
        state.outline = None;
    }
    true
}

/// Whether the current workbook has an active Format Painter.
pub fn painter_active(session: Session) -> bool {
    session.layout().places("grid") && session.mode() == crate::InputMode::Ready
        && session.stamp().and_then(|stamp| session.local::<Clipboard>().painter_for(stamp.workbook)).is_some()
}

/// Availability for the worksheet menu. External paste still arrives through
/// the browser's paste event. A cut can only be moved, never pasted specially.
pub fn can_paste(session: Session, special: bool) -> bool {
    let Some(stamp) = session.stamp() else { return false };
    let clipboard = session.local::<Clipboard>();
    if clipboard.objects_for(stamp).is_some() {
        return !special;
    }
    if let Some(cut) = clipboard.cut_for(stamp) {
        return !special && cut.revision == stamp.model;
    }
    clipboard.copy_for(stamp).is_ok()
}

/// The application's marked copy changed (`mark` is what is marked now). It ends this page's own copy or cut, unless
/// it is that one, or the application has not taken that one in yet.
pub(crate) fn follow_mark(session: Session, mark: Option<calc_skin::CopyMarkArea>) {
    let named = mark.and_then(|mark| mark.copy);
    let clipboard = session.local::<Clipboard>();
    clipboard.0.update(|state| {
        let ended = |id: u64| named != Some(id);
        if state.cut.is_some_and(|cut| cut.marked && ended(cut.id)) {
            state.cut = None;
        }
        if state.outline.as_ref().is_some_and(|outline| ended(outline.id) && state.copied.as_ref() == Some(outline)) {
            let id = state.outline.take().map(|outline| outline.id);
            if state.painter.is_some_and(|painter| Some(painter.copy) == id) {
                state.painter = None;
            }
        }
    });
    clipboard.follow_foreign(session, mark);
}

fn marked_area(mark: calc_skin::CopyMarkArea) -> Area {
    let Sheet(slot, generation) = mark.sheet;
    Area(Key(slot, generation, mark.top, mark.left), Key(slot, generation, mark.bottom, mark.right))
}

/// The marked area another face made: a macro, a COM client or another page.
fn foreign_mark(session: Session) -> Option<Area> {
    session.copy_mark().filter(|mark| mark.copy.is_none() && !mark.elsewhere).map(marked_area)
}

/// The outline around what is marked: this page's cut range or last accepted copy, or what a macro or another face
/// copied or cut in this workbook.
pub fn clipboard_outline(session: Session) -> Option<Arc<[Area]>> {
    let stamp = session.stamp()?;
    let foreign = foreign_mark(session);
    session.local::<Clipboard>().0.with(|state| {
        if let Some(cut) = state.cut.filter(|cut| cut.workbook == stamp.workbook && cut.revision == stamp.model) {
            return Some(Arc::from([cut.area]));
        }
        state.outline.as_ref()
            .filter(|outline| outline.workbook == stamp.workbook && state.copied.as_ref() == Some(outline))
            .map(|outline| Arc::clone(&outline.areas))
            .or_else(|| foreign.map(|area| Arc::from([area])))
    })
}

pub fn clipboard_notice(session: Session) -> Option<&'static str> {
    let stamp = session.stamp()?;
    let clipboard = session.local::<Clipboard>();
    if let Some(painter) = clipboard.painter_for(stamp.workbook) {
        return Some(if painter.locked {
            "Format Painter is locked. Click cells to paint or press Esc."
        } else {
            "Format Painter. Click the cells to paint."
        });
    }
    let cut = clipboard.cut_for(stamp)?;
    (cut.revision == stamp.model).then_some("Cut worksheet cells. Choose a destination and paste.")
}

/// Cancel the pending cut or copy outline, whoever made it, keeping this page's last accepted copy.
pub fn cancel_clipboard(session: Session) -> bool {
    let cancelled = cancel_own(session) || untrack(|| foreign_mark(session)).is_some();
    if cancelled {
        session.clear_copy_mark();
    }
    cancelled
}

/// Typing an entry ends the copy or cut, whoever made it, and its text on the system clipboard is not pasted either
/// (Excel 16.0.20729, 1 January 2027). Copied charts, pictures and shapes stay.
pub(crate) fn end_copy(session: Session) {
    let clipboard = session.local::<Clipboard>();
    let marked = untrack(|| session.copy_mark()).is_some();
    let written = session.written_copy();
    let over = clipboard.0.with_untracked(|state| {
        let held = state.pending.is_some() || state.copied.is_some() || state.outline.is_some() || state.cut.is_some() || state.foreign.is_some();
        (marked || held) && state.objects.is_none()
    });
    if !over {
        return;
    }
    let text = clipboard.0.try_update(|state| {
        (state.pending, state.copied, state.outline, state.cut, state.foreign, state.painter) = (None, None, None, None, None, None);
        state.last_spent = state.sequence;
        // The application's other pages don't paste it either.
        let own = state.system.as_ref().and_then(|system| {
            Some(calc_skin::WrittenCopy { copy: system.id, text: calc_skin::clipboard::text_name(system.text.as_ref()?), cut: true })
        });
        own.or_else(|| {
            let held = state.elsewhere?;
            written.filter(|written| held.written.is_none_or(|id| id == written.copy)).map(|written| calc_skin::WrittenCopy { cut: true, ..written })
        })
    });
    session.end_copy();
    if let Some(text) = text.flatten() {
        session.wrote_copy(text);
    }
}

fn cancel_own(session: Session) -> bool {
    let clipboard = session.local::<Clipboard>();
    let workbook = session.stamp().map(|stamp| stamp.workbook);
    clipboard.0.try_update(|state| {
        if let Some(painter) = state.painter.filter(|painter| Some(painter.workbook) == workbook) {
            return clear_painter(state, painter);
        }
        if workbook.is_some_and(|book| state.cut.is_some_and(|cut| cut.workbook == book)) {
            state.cut = None;
            return true;
        }
        if workbook.is_some_and(|book| state.outline.as_ref().is_some_and(|copy| copy.workbook == book)) {
            state.outline = None;
            true
        } else {
            false
        }
    }).unwrap_or(false)
}

/// Enter pastes an outlined range through the workbook seam and clears it on success.
pub fn paste_once(session: Session) -> Result<bool, String> {
    let clipboard = session.local::<Clipboard>();
    if painter_active(session) {
        return Ok(false);
    }
    if clipboard.paste_cut(session)? {
        return Ok(true);
    }
    let Some(workbook) = session.stamp().map(|stamp| stamp.workbook) else { return Ok(false) };
    let foreign = clipboard.0.with_untracked(|state| state.foreign.is_some_and(|mark| mark.workbook == workbook));
    let to = foreign.then(|| clipboard.destination(session)).transpose()?;
    let Some(outline) = clipboard.0.with_untracked(|state| state.outline.clone())
        .filter(|copy| copy.workbook == workbook)
    else {
        return Ok(false);
    };
    let to = to.map_or_else(|| clipboard.destination(session), Ok)?;
    session.submit_then(to.batch("Paste", PASTE_ALL), move || {
        let used = clipboard.0.try_update(|state| {
            let used = state.outline.as_ref() == Some(&outline);
            if used {
                state.outline = None;
            }
            used
        });
        if used == Some(true) {
            session.clear_copy_mark();
        }
    });
    Ok(true)
}

fn paste_batch(target: &Target, copy: u64, label: &str, contents: PasteContents) -> Batch {
    target.batch(
        label,
        ModelChange::PasteCopied {
            copy,
            to: target.areas[0],
            contents,
        },
    )
}

pub fn commands(view: &crate::view::Scope, session: Session) -> [ViewCommand; 14] {
    let clipboard = session.local::<Clipboard>();
    let paste = |id, label, chords: &[&'static str]| {
        let contents = pasted(id).expect("a command that pastes");
        ViewCommand::new(view, id, label, chords, move |invocation| {
            if contents == PASTE_ALL && dialog::open(session) != Some(FAMILY.id) {
                use crate::system_clipboard::{ERROR_ARG, TABLE_ARG, TEXT_ARG, UNREAD_ARG, read_then_paste};
                if [TEXT_ARG, TABLE_ARG, ERROR_ARG].iter().any(|key| invocation.args.get(*key).is_some()) {
                    return clipboard.paste_system(session, &invocation.args);
                }
                // A button or menu: the system clipboard may hold another program's text.
                let unread = invocation.args.get(UNREAD_ARG).is_some();
                // The same goes for cells of another window: that one wrote the clipboard, and another program can have since.
                let written = clipboard.0.with_untracked(|state| {
                    state.elsewhere.is_some() || state.system.as_ref().is_some_and(|system| system.text.is_some())
                });
                let internal = session.stamp().is_some_and(|stamp| {
                    clipboard.objects_for(stamp).is_some() || clipboard.cut_for(stamp).is_some() || clipboard.copy_for(stamp).is_ok()
                });
                if !unread && (written || !internal) && read_then_paste(session) {
                    return Ok(());
                }
            }
            if dialog::open(session) == Some(FAMILY.id) {
                let target = dialog::target(session).ok_or("Open Paste Special first.")?;
                let copy =
                    dialog::read(session, copied_snapshot).ok_or("Open Paste Special first.")??;
                return dialog::complete(
                    session,
                    Commit::Edit(paste_batch(&target, copy, label, contents)),
                );
            }
            if contents == PASTE_ALL && (clipboard.paste_objects(session)? || clipboard.paste_cut(session)?) {
                return Ok(());
            }
            let to = clipboard.destination(session)?;
            session.submit(to.batch(label, contents));
            Ok(())
        })
            .args(crate::commands::Args::Any)
        .when(if contents == PASTE_ALL { WITH_OBJECTS } else { "mode:ready && writable" })
    };
    [
        ViewCommand::new(
            view,
            "classic.copy-cells",
            "Copy cells",
            &["Ctrl+C"],
            move |_| if objects_selected(session) { clipboard.copy_objects(session, false) } else { clipboard.copy(session, None) },
        )
        .when("!editing && !mode:key-tips && !mode:notebook-command"),
        ViewCommand::new(view, "classic.cut-cells", "Cut cells", &["Ctrl+X"], move |_| {
            if objects_selected(session) { clipboard.copy_objects(session, true) } else { clipboard.cut(session) }
        })
        .when(WITH_OBJECTS),
        ViewCommand::new(view, FORMAT_PAINTER, "Format Painter", &[], move |invocation| {
            let locked = invocation.args.get("click_count").and_then(|value| value.as_i64()) == Some(2);
            clipboard.toggle_painter(session, locked)
        })
        .args(crate::commands::Args::Schema(serde_json::json!({
            "type": ["object", "null"], "properties": { "click_count": { "type": "integer" } }, "additionalProperties": false,
        })))
        .when("mode:ready && writable"),
        ViewCommand::new(view, PAINT_FORMATS, "Paint formats", &[], move |_| clipboard.paint(session))
            .when("mode:ready && writable"),
        paste("classic.paste-values", "Paste Values", &["Ctrl+Shift+V"]),
        paste("classic.paste-formulas", "Paste Formulas", &[]),
        paste("classic.paste-transpose", "Paste Transpose", &[]),
        paste("classic.paste-all", "Paste", &["Ctrl+V"]),
        paste("classic.paste-values-number-formats", "Paste Values and Number Formatting", &[]),
        paste("classic.paste-formulas-number-formats", "Paste Formulas and Number Formatting", &[]),
        paste("classic.paste-formatting", "Paste Formatting", &[]),
        paste("classic.paste-no-borders", "Paste No Borders", &[]),
        ViewCommand::new(
            view,
            SELECT_VALUES,
            "Select Values in Paste Special",
            &[],
            move |_| {
                if dialog::open(session) != Some(FAMILY.id) {
                    return Err("Open Paste Special first.".into());
                }
                dialog::change(session, PART, Value::Choice(Some("values".into())));
                Ok(())
            },
        )
        .when("mode:ready && writable"),
        paste(LINK, "Paste Link", &[]),
    ]
}

const PARTS: &[(PastePart, &str, &str)] = &[
    (PastePart::All, "all", "&All"),
    (PastePart::Formulas, "formulas", "&Formulas"),
    (PastePart::Values, "values", "&Values"),
    (PastePart::Formats, "formats", "Forma&ts"),
    (PastePart::Comments, "comments", "&Comments and notes"),
    (PastePart::Validation, "validation", "Validatio&n"),
    (
        PastePart::AllUsingSourceTheme,
        "source-theme",
        "All using source t&heme",
    ),
    (
        PastePart::AllExceptBorders,
        "no-borders",
        "All e&xcept borders",
    ),
    (PastePart::ColumnWidths, "column-widths", "Column &widths"),
    (
        PastePart::FormulasAndNumberFormats,
        "formula-formats",
        "Fo&rmulas and number formats",
    ),
    (
        PastePart::ValuesAndNumberFormats,
        "value-formats",
        "Val&ues and number formats",
    ),
    (
        PastePart::AllMergingConditionalFormats,
        "merge-formats",
        "All merging conditional formats",
    ),
];

const OPERATIONS: &[(Option<PasteArithmetic>, &str, &str)] = &[
    (None, "none", "None"),
    (Some(PasteArithmetic::Add), "add", "A&dd"),
    (Some(PasteArithmetic::Subtract), "subtract", "&Subtract"),
    (Some(PasteArithmetic::Multiply), "multiply", "&Multiply"),
    (Some(PasteArithmetic::Divide), "divide", "D&ivide"),
];

pub static FAMILY: Family = Family {
    id: "paste-special",
    command: OPEN,
    label: "Paste Special",
    chords: &["Ctrl+Alt+V"],
    when: "mode:ready && writable",
    target: |session| {
        session
            .local::<Clipboard>()
            .destination(session)
            .map(|destination| destination.target)
    },
    spec,
    begin: Family::no_read,
    poll: read_copy,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: paste_link,
    commit: paste_special,
    done: Family::no_done,
    modal: true,
};

fn spec(_: &Target) -> Spec {
    Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "OK",
        tabs: vec![Tab {
            id: "paste",
            label: "Paste Special",
            fields: vec![
                Field::new(
                    PART,
                    "Paste",
                    Kind::Options(
                        PARTS
                            .iter()
                            .map(|(_, id, label)| Choice::new(*id, *label))
                            .collect(),
                    ),
                ),
                Field::new(SKIP_BLANKS, "&Skip blanks", Kind::Check),
                Field::new(
                    ARITHMETIC,
                    "Operation",
                    Kind::Options(
                        OPERATIONS
                            .iter()
                            .map(|(_, id, label)| Choice::new(*id, *label))
                            .collect(),
                    ),
                ),
                Field::new(TRANSPOSE, "Transpos&e", Kind::Check),
                Field::new(LINK_BUTTON, "Paste Link", Kind::Button),
            ],
        }],
    }
}

fn read_copy(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let stamp = session.stamp().filter(|stamp| stamp.workbook == target.workbook);
    let copy = stamp.ok_or_else(|| "The workbook is unavailable.".into());
    match copy.and_then(|stamp| session.local::<Clipboard>().copy_for(stamp)) {
        Ok(copy) => {
            state.set_text(COPY, copy.to_string());
            state.set_choice(PART, "all");
            state.set_choice(ARITHMETIC, "none");
            Live::Ready(())
        }
        Err(reason) => Live::Refused(Refusal::Invalid { reason }),
    }
}

fn paste_link(session: Session, _: &State, field: FieldId) {
    if field != LINK_BUTTON {
        return;
    }
    dialog::change(session, LINK_REQUESTED, Value::Flag(Some(true)));
    if let Err(message) = dialog::accept(session) {
        dialog::change(session, LINK_REQUESTED, Value::Flag(Some(false)));
        dialog::say(session, message);
    }
}

fn copied_snapshot(state: &State) -> Result<u64, String> {
    state
        .text(COPY)
        .parse()
        .map_err(|_| "Copy worksheet cells before pasting.".into())
}

fn paste_special(state: &State, target: &Target) -> Result<Commit, String> {
    let copy = copied_snapshot(state)?;
    if state.flag(LINK_REQUESTED) == Some(true) {
        return Ok(Commit::Edit(paste_batch(
            target,
            copy,
            "Paste Link",
            PasteContents::Link,
        )));
    }
    let part = state.choice(PART).ok_or("Choose what to paste.")?;
    let (part, _, _) = PARTS
        .iter()
        .find(|(_, id, _)| *id == part)
        .ok_or("Choose what to paste.")?;
    let operation = state
        .choice(ARITHMETIC)
        .ok_or("Choose a paste operation.")?;
    let (arithmetic, _, _) = OPERATIONS
        .iter()
        .find(|(_, id, _)| *id == operation)
        .ok_or("Choose a paste operation.")?;
    let contents = PasteContents::Special {
        part: *part,
        transpose: state.flag(TRANSPOSE) == Some(true),
        skip_blanks: state.flag(SKIP_BLANKS) == Some(true),
        arithmetic: *arithmetic,
    };
    Ok(Commit::Edit(paste_batch(
        target,
        copy,
        FAMILY.label,
        contents,
    )))
}
