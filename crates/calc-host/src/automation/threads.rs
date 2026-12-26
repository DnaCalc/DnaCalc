//! Threaded comments (dc-3zb90): `Range.AddCommentThreaded`, `CommentThreaded` and the collections of a sheet and of a thread.
//! They are the review records the page shows, changed by the same preparations. A thread is known by its cell, a reply by
//! its number in the thread.
use super::report::{report, text_arg};
use super::small_objects::date_of;
use super::*;
use crate::{ReviewAction, ReviewNote};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::ReviewSource;
use calc_object_model::{ReportItem, ThreadPart};

const THREADS: &str = "dc-3zb90";

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// The records of the cell's thread with their places in the sheet's: the comment, then its replies.
fn thread_at(host: &crate::HostState, at: CellKey) -> Vec<(usize, &ReviewNote)> {
    let own = |note: &ReviewNote| match &note.source {
        Some(ReviewSource::Thread { parent, .. }) if note.at == at => Some(parent.is_some()),
        _ => None,
    };
    let notes = host.model().definitions().review_notes(at.sheet());
    let of = |reply: bool| notes.iter().enumerate().filter(move |(_, note)| own(note) == Some(reply));
    of(false).take(1).chain(of(true)).collect()
}

fn thread_cells(host: &crate::HostState, sheet: SheetId) -> Vec<CellKey> {
    let mut cells: Vec<_> = host.model().definitions().review_notes(sheet).iter()
        .filter(|note| matches!(note.source, Some(ReviewSource::Thread { parent: None, .. }))).map(|note| note.at).collect();
    cells.sort_unstable_by_key(|at| (at.row(), at.column()));
    cells.dedup();
    cells
}

/// `2024-01-02T10:11:12.34` of a day and time as cells hold them.
fn iso(serial: f64) -> String {
    let seconds = (serial * 86_400.0).round() as i64;
    // Days since 1 March of the year 0, whose years end with February.
    let (day, second) = (seconds.div_euclid(86_400) + 693_899, seconds.rem_euclid(86_400));
    let era = day.div_euclid(146_097);
    let rest = day.rem_euclid(146_097);
    let year = (rest - rest / 1_460 + rest / 36_524 - rest / 146_096) / 365;
    let of_year = rest - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{date:02}T{:02}:{:02}:{:02}.00", second / 3600, second / 60 % 60, second % 60)
}

impl WorkbookAutomation {
    pub(super) fn register_threads(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "CommentThreaded", Get, |m, t, c| {
            no_args(c)?;
            let workbook = m.workbook_identity()?;
            m.with_range(t, |access, _, range, _| {
                let at = range.areas()[0].first();
                let held = !thread_at(Self::session_of(access, c)?.host(), at).is_empty();
                Ok(if held { Self::thread(workbook, at, ThreadPart::Comment) } else { AutoValue::Empty })
            })
        });
        handlers.on("Range", "AddCommentThreaded", Method, |m, t, c| {
            let [text] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let text = text_arg(text)?;
            let workbook = m.workbook_identity()?;
            let mut cell = None;
            m.with_range(t, |access, _, range, _| {
                let at = range.areas()[0].first();
                let notes = Self::session_of(access, c)?.host().model().definitions().review_notes(at.sheet());
                if range.area_count() != 1 || range.areas()[0].cell_count() != 1 || notes.iter().any(|note| note.at == at) {
                    return Err(refused());
                }
                cell = Some(at);
                Ok(AutoValue::Empty)
            })?;
            let at = cell.ok_or_else(refused)?;
            m.write_thread(t, c, at, &text, None)?;
            Ok(Self::thread(workbook, at, ThreadPart::Comment))
        });
        for (member, kind) in [
            ("Text", Method), ("Date", Get), ("Resolved", Get), ("Resolved", Put), ("Replies", Get), ("AddReply", Method), ("Next", Method),
            ("Previous", Method), ("Delete", Method),
        ] {
            handlers.on("CommentThreaded", member, kind, |m, t, c| m.thread_member(t, c).unwrap_or_else(|| Err(geometry::type_mismatch())));
        }
        handlers.on("Worksheet", "CommentsThreaded", Get, |m, t, c| m.sheet_part(t, c, "CommentsThreaded", ReportItem::Threads));
        handlers.on("CommentsThreaded", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.threads_of(t)?.len() as i32))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("CommentsThreaded", member, kind, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let held = m.threads_of(t)?;
                let at = usize::try_from(geometry::integer(index)? - 1).ok().filter(|at| *at < held.len());
                Ok(held[at.ok_or_else(|| AutoError::excel(9, "Subscript out of range"))?].clone())
            });
        }
    }

    fn thread(workbook: u64, at: CellKey, part: ThreadPart) -> AutoValue {
        let class = if part == ThreadPart::Replies { "CommentsThreaded" } else { "CommentThreaded" };
        report(workbook, at.sheet(), class, ReportItem::Thread(at, part))
    }

    /// The comments of a sheet, or the replies of a comment.
    fn threads_of(&self, target: &ObjectRef) -> Result<Vec<AutoValue>, AutoError> {
        let (workbook, _, item) = Self::report_key(target)?;
        self.read_host(target, |session, sheet, _| Ok(match item {
            ReportItem::Threads => {
                thread_cells(session.host(), sheet).into_iter().map(|at| Self::thread(workbook, at, ThreadPart::Comment)).collect()
            }
            ReportItem::Thread(at, ThreadPart::Replies) => (1..thread_at(session.host(), at).len() as u32)
                .map(|number| Self::thread(workbook, at, ThreadPart::Reply(number))).collect(),
            _ => return Err(geometry::type_mismatch()),
        }))
    }

    /// Starts a thread, or replies to the one whose first record has that place.
    fn write_thread(&self, target: &ObjectRef, call: &Call<'_>, at: CellKey, text: &str, parent: Option<u32>) -> Reply {
        let author = self.runtime().app.user_name.borrow().clone();
        let author = if author.trim().is_empty() { "Author".to_owned() } else { author };
        let now = self.runtime().local_time().or_else(|| self.host.local_time())
            .ok_or_else(|| AutoError::not_modelled("A threaded comment without a clock", THREADS))?;
        self.review(target, call, at, &ReviewAction::Create { parent, threaded: true, author, text: text.to_owned(), timestamp: iso(now) })
    }

    fn review(&self, target: &ObjectRef, call: &Call<'_>, at: CellKey, action: &ReviewAction) -> Reply {
        let cell = match self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::cell(at), RangeAxis::Cells))? {
            AutoValue::Object(cell) => cell,
            _ => return Err(geometry::type_mismatch()),
        };
        self.edit_range(&cell, call, |model, session, _| {
            model.guard_edit_as(session, at.sheet(), crate::ProtectedEdit::Objects, refused)?;
            crate::review::prepare(session.host(), at, session.host().revision().get(), action.clone())
                .map_err(|why| AutoError::not_modelled(format!("{}: {why}", call.label()), THREADS))
        })
    }

    /// The members of a comment or reply.
    fn thread_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item: ReportItem::Thread(at, part), .. } = target.key else { return None };
        Some(match part {
            ThreadPart::Comment => self.thread_reply(target, call, at, 0),
            ThreadPart::Reply(number) => self.thread_reply(target, call, at, number),
            ThreadPart::Replies => return None,
        })
    }

    fn thread_reply(&self, target: &ObjectRef, call: &Call<'_>, at: CellKey, number: u32) -> Reply {
        let workbook = Self::report_key(target)?.0;
        let (place, note) = self.read_host(target, |session, _, _| {
            thread_at(session.host(), at).get(number as usize).map(|(place, note)| (*place as u32, (*note).clone()))
                .ok_or_else(|| AutoError::excel(424, "Object required"))
        })?;
        let Some(ReviewSource::Thread { timestamp, resolved, .. }) = &note.source else { return Err(refused()) };
        match (call.member.name.as_str(), call.member.invoke) {
            ("Text", Method) => {
                if call.args.len() > 3 {
                    return Err(geometry::bad_count());
                }
                if call.arg(0).is_missing() {
                    return Ok(AutoValue::text(&note.text));
                }
                let mut text = text_arg(call.arg(0))?;
                if !call.arg(1).is_missing() {
                    let held: Vec<char> = note.text.chars().collect();
                    let start = usize::try_from(geometry::integer(call.arg(1))?.max(1) - 1).unwrap_or(0).min(held.len());
                    let overwrite = call.arg(2).is_missing() || geometry::boolean(call.arg(2))?;
                    let rest: String = if overwrite { String::new() } else { held[start..].iter().collect() };
                    text = format!("{}{text}{rest}", held[..start].iter().collect::<String>());
                }
                self.review(target, call, at, &ReviewAction::Edit { index: place, text: text.clone() })?;
                Ok(AutoValue::text(&text))
            }
            ("Date", Get) => {
                no_args(call)?;
                timestamp.as_deref().and_then(date_of).map(AutoValue::Date).ok_or_else(refused)
            }
            ("Resolved", Get) => no_args(call).map(|()| AutoValue::Bool(*resolved)),
            ("Resolved", Put) if number == 0 => {
                let resolved = geometry::boolean(super::chart_parts::one(call)?)?;
                self.review(target, call, at, &ReviewAction::Resolve { index: place, resolved })
            }
            ("Replies", Get) if number == 0 => no_args(call).map(|()| Self::thread(workbook, at, ThreadPart::Replies)),
            ("AddReply", Method) if number == 0 => {
                let [text] = call.args.as_slice() else { return Err(geometry::bad_count()) };
                // A resolved thread takes no reply, without an error (Excel 16.0.20729).
                if matches!(self.invoke_named(target, "Resolved", Get, &[])?, AutoValue::Bool(true)) {
                    return Ok(AutoValue::Empty);
                }
                self.write_thread(target, call, at, &text_arg(text)?, Some(place))?;
                let count = self.read_host(target, |session, _, _| Ok(thread_at(session.host(), at).len() as u32))?;
                Ok(Self::thread(workbook, at, ThreadPart::Reply(count - 1)))
            }
            ("Delete", Method) => {
                no_args(call)?;
                self.review(target, call, at, &ReviewAction::Remove { index: place })
            }
            ("Next" | "Previous", Method) => {
                no_args(call)?;
                let step = if call.member.name == "Next" { 1 } else { -1 };
                self.read_host(target, |session, sheet, _| Ok(if number == 0 {
                    let cells = thread_cells(session.host(), sheet);
                    cells.iter().position(|cell| *cell == at).and_then(|own| cells.get(own.checked_add_signed(step)?))
                        .map_or(AutoValue::Empty, |at| Self::thread(workbook, *at, ThreadPart::Comment))
                } else {
                    let next = number.checked_add_signed(step as i32).filter(|next| *next > 0 && (*next as usize) < thread_at(session.host(), at).len());
                    next.map_or(AutoValue::Empty, |next| Self::thread(workbook, at, ThreadPart::Reply(next)))
                }))
            }
            _ => Err(AutoError::not_modelled(call.label(), THREADS)),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_time_is_read_as_it_is_written() {
        for (serial, iso) in [(1.0, "1899-12-31T00:00:00.00"), (45_351.25, "2024-02-29T06:00:00.00"), (45_352.0, "2024-03-01T00:00:00.00"), (46_016.75, "2025-12-25T18:00:00.00")] {
            assert_eq!(super::iso(serial), iso);
            assert_eq!(super::date_of(iso), Some(serial));
        }
    }
}
