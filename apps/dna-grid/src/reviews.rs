//! Next and Previous of the Review tab's comments and notes: they go through the visible worksheets, and on from the
//! last one to the first.

use calc_skin::{Interest, ModelChange, NoteLook, ObjectRect, Refusal, ReviewChange, ReviewedCell, address, grid::{Area, Key, Sheet}, query};
use dna_kit::{Session, ViewCommand, commands::StateBinding, note_display::NoteDisplay};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> [ViewCommand; 4] {
    [
        ("grid.next-comment", "Next Comment", true, true),
        ("grid.previous-comment", "Previous Comment", true, false),
        ("grid.next-note", "Next Note", false, true),
        ("grid.previous-note", "Previous Note", false, false),
    ]
    .map(|(id, label, threaded, forward)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let at = session.active().ok_or("Select a worksheet cell first.")?;
            go(session, at, threaded, forward);
            Ok(())
        })
        .when("mode:ready")
    })
}

/// Show All Notes: every note stands open, on the sheet, on paper and in the file; switched off, none does. In a workbook
/// that cannot be changed only the window shows them.
pub(super) fn show_all(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, "grid.show-all-notes", "Show All Notes", &[], move |_| {
        let all = session.local::<NoteDisplay>().all;
        all.update(|all| *all = !*all);
        if let Some(stamp) = session.stamp().filter(|_| !session.context().read_only) {
            let shown = all.get_untracked();
            session.submit(super::model_batch(stamp, "Show All Notes", ModelChange::ShowAllNotes { shown }));
        }
        Ok(())
    })
    .when("mode:ready")
    .state(StateBinding::AllNotes)
}

/// Show/Hide Note: the note of the active cell stands open, or closes again. The workbook keeps it.
pub(super) fn show_one(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, "grid.show-note", "Show/Hide Note", &[], move |_| {
        let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select a worksheet cell first.")?;
        session.ask_in_turn(query::Cells { interest: Interest::Area(Area(at, at)) }, move |answer| {
            if session.active() != Some(at) {
                return;
            }
            let review = match answer {
                Ok(answer) => answer.body.cells.into_iter().find(|cell| cell.at == at).and_then(|cell| cell.review),
                Err(refusal) => return session.refuse(refusal),
            };
            match review.filter(|review| !review.threaded) {
                Some(review) => {
                    let change = ReviewChange::ShowNote { shown: !review.shown };
                    session.submit(super::model_batch(stamp, "Show/Hide Note", ModelChange::ReviewCell { at, change }));
                }
                None => session.refuse(Refusal::Excel { reason: "The active cell has no note.".into() }),
            }
        });
        Ok(())
    })
    .when("mode:ready && writable")
}

#[derive(Clone)]
struct OpenNote {
    at: Key,
    text: String,
    look: NoteLook,
    place: NotePlace,
}

/// Where the box of an open note stands, in the pixels of whoever draws it.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct NotePlace {
    pub rect: ObjectRect,
    /// The top right corner of the note's cell, where the line to the box begins.
    pub corner: (f64, f64),
    pub scale: f64,
}

/// An open note as the sheet and its printed page show it: a line from the cell to the box, and the text in the box. Text
/// that does not fit is cut at the edge.
pub(super) fn open_note(at: Key, text: &str, look: &NoteLook, place: NotePlace) -> impl IntoView + use<> {
    let cell = format!("{}{}", address::column_letters(at.3), at.2);
    let NotePlace { rect, corner, scale } = place;
    let to = corner.0.clamp(rect.x, rect.x + rect.width.max(0.));
    let (dx, dy) = (to - corner.0, rect.y - corner.1);
    let fill = match look.fill.as_deref() {
        Some("none") => "transparent".to_owned(),
        fill => format!("#{}", fill.unwrap_or("FFFFE1")),
    };
    let pieces = look.pieces(text).into_iter().map(|(text, run)| match run {
        None => text.into_any(),
        Some(run) => {
            let lines = [(run.underline, "underline"), (run.strike, "line-through")];
            let lines: Vec<_> = lines.into_iter().filter_map(|(on, line)| on.then_some(line)).collect();
            view! {
                <span style:font-weight=run.bold.then_some("bold") style:font-style=run.italic.then_some("italic")
                    style:text-decoration=(!lines.is_empty()).then(|| lines.join(" "))
                    style:color=run.color.as_ref().map(|color| format!("#{color}"))
                    style:font-size=run.size.as_ref().map(|size| format!("calc({size}pt * {scale})"))>{text}</span>
            }.into_any()
        }
    }).collect_view();
    view! {
        <span class="dna-open-note-line" aria-hidden="true"
            style:left=format!("{}px", corner.0) style:top=format!("{}px", corner.1)
            style:width=format!("{}px", dx.hypot(dy)) style:transform=format!("rotate({}deg)", dy.atan2(dx).to_degrees())/>
        <div class="dna-open-note" role="note" data-dnacalc="open-note" data-note=cell.clone() aria-label=format!("Note on {cell}")
            style:left=format!("{}px", rect.x) style:top=format!("{}px", rect.y)
            style:width=format!("{}px", rect.width) style:height=format!("{}px", rect.height)
            style:background=fill style:font-size=format!("calc(9pt * {scale})")>{pieces}</div>
    }
}

/// The open notes of the cells that are drawn: all of them under Show All Notes, otherwise those left open.
pub(super) fn layer(
    session: Session,
    content: NodeRef<leptos::html::Div>,
    page: Memo<Option<Area>>,
    worksheet: Memo<Option<super::VisibleWorksheet>>,
) -> impl IntoView {
    let all = session.local::<NoteDisplay>().all;
    let open = RwSignal::new(Vec::<OpenNote>::new());
    Effect::new(move |_| {
        // The rows drawn and the sizes of rows and columns move the notes too.
        page.track();
        let all = all.get();
        session.mounted::<super::rows::Filled>().0.track();
        let noted: Vec<_> = worksheet.with(|shown| {
            shown.iter().flat_map(|shown| &shown.window.cells)
                .filter_map(|cell| Some((cell.at, cell.review.as_deref().filter(|review| !review.threaded && (all || review.shown))?.clone())))
                .collect()
        });
        if noted.is_empty() && open.with_untracked(Vec::is_empty) {
            return;
        }
        let Some((layout, columns)) = worksheet.with(|shown| {
            let geometry = shown.as_ref()?.geometry.as_ref()?;
            Some((super::display_metrics(geometry), super::column_display_scale(geometry.show_formulas)))
        }) else { return };
        request_animation_frame(move || {
            let Some(content) = content.try_get_untracked().flatten() else { return };
            let placed = noted.into_iter().filter_map(|(at, review)| {
                let selector = format!("[data-cell='{}{}']", address::column_letters(at.3), at.2);
                let cell = content.query_selector(&selector).ok().flatten()?.dyn_into::<leptos::web_sys::HtmlElement>().ok()?;
                let width = f64::from(cell.offset_width());
                let (left, top) = super::offset_within(cell, &content)?;
                let (text, look) = (review.messages.into_iter().next()?.text, *review.look?);
                // The cell knows where it is drawn, also in a frozen pane; the box counts from there.
                let held = look.frame().rect(&layout, columns);
                let rect = ObjectRect {
                    x: left + held.x - layout.col_start(at.3) * columns,
                    y: top + held.y - layout.row_start(at.2),
                    ..held
                };
                Some(OpenNote { at, text, look, place: NotePlace { rect, corner: (left + width, top), scale: layout.scale } })
            }).collect();
            let _ = open.try_set(placed);
        });
    });
    view! {
        <div class="dna-open-notes">
            {move || open.with(|open| {
                open.iter().map(|note| open_note(note.at, &note.text, &note.look, note.place)).collect_view()
            })}
        </div>
    }
}

fn go(session: Session, from: Key, threaded: bool, forward: bool) {
    let tabs: Vec<Sheet> = session.summary().into_iter().flat_map(|book| book.sheets).map(|sheet| sheet.sheet).collect();
    let order = move |at: Key| (tabs.iter().position(|&tab| tab == Sheet(at.0, at.1)), at.2, at.3);
    let from_order = order(from);
    session.ask_once(query::AllReviewedCells {}, move |answer| {
        if session.active() != Some(from) {
            return;
        }
        match answer {
            Ok(answer) => match beside(&answer.body.cells, threaded, forward, |at| order(at).cmp(&from_order)) {
                Some(at) => session.navigate_cell(at),
                None => {
                    let kind = if threaded { "comments" } else { "notes" };
                    session.refuse(Refusal::Excel { reason: format!("There are no {kind} in this workbook.") });
                }
            },
            Err(refusal) => session.refuse(refusal),
        }
    });
}

/// The cell to go to: the nearest one of the kind on that side of the active cell, or the first one from the other end.
fn beside(cells: &[ReviewedCell], threaded: bool, forward: bool, side: impl Fn(Key) -> std::cmp::Ordering) -> Option<Key> {
    let mut kind = cells.iter().filter(|cell| cell.threaded == threaded).map(|cell| cell.at);
    if forward {
        kind.clone().find(|&at| side(at).is_gt()).or_else(|| kind.next())
    } else {
        kind.clone().rfind(|&at| side(at).is_lt()).or_else(|| kind.next_back())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn next_and_previous_go_round_the_cells_of_their_kind() {
        let cell = |row, threaded| ReviewedCell { at: Key(0, 1, row, 1), threaded };
        let cells = [cell(2, false), cell(4, true), cell(6, false), cell(9, true)];
        let go = |row: u32, threaded, forward| {
            beside(&cells, threaded, forward, |at| at.2.cmp(&row)).map(|at| at.2)
        };
        assert_eq!([go(1, false, true), go(2, false, true), go(6, false, true)], [Some(2), Some(6), Some(2)]);
        assert_eq!([go(9, true, false), go(4, true, false), go(5, true, true)], [Some(4), Some(9), Some(9)]);
        assert_eq!(beside(&cells[..1], true, true, |_| std::cmp::Ordering::Equal), None);
    }
}
