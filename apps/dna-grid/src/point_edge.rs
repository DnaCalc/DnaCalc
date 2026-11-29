//! Worksheet data-edge movement for either editor's open formula draft.

use calc_skin::{
    Coverage, Revision, WorkbookId,
    grid::{Direction, Key, Sheet},
    query::DataEdgeFrom,
};
use dna_formula_ui::formula_field::{FormulaAssist, point_arrow_direction};
use dna_kit::{KeyInput, Live, Session, formula_bar::FormulaBar};
use leptos::prelude::*;
use std::collections::VecDeque;

#[derive(Clone, Copy)]
struct Gesture {
    direction: Direction,
    extend: bool,
}

struct Pending {
    editor: FormulaAssist,
    draft_revision: u64,
    workbook: WorkbookId,
    model: Revision,
    sheet: Sheet,
    caret: (usize, usize),
    intent: Gesture,
    queued: VecDeque<Gesture>,
}

#[derive(Clone, Copy)]
pub(crate) struct PointEdge {
    session: Session,
    bar: FormulaBar,
    request: RwSignal<Option<DataEdgeFrom>>,
    pending: StoredValue<Option<Pending>, LocalStorage>,
}

impl PointEdge {
    pub(crate) fn new(session: Session, bar: FormulaBar) -> Self {
        let state = Self {
            session,
            bar,
            request: RwSignal::new(None),
            pending: StoredValue::new_local(None),
        };
        let watch = session.following::<DataEdgeFrom>();
        Effect::new(move |_| {
            let Some(request) = state.request.get() else {
                watch.at(None);
                return;
            };
            if !state
                .pending
                .with_value(|pending| pending.as_ref().is_some_and(|p| state.current(p)))
            {
                state.pending.set_value(None);
                state.request.set(None);
                return;
            }
            let answer = match watch.at(Some(request.clone())) {
                answer @ (Live::Ready(_) | Live::Refused(_)) => answer,
                _ => return,
            };
            watch.at(None);
            state.request.set(None);
            let Some(mut pending) = state.pending.try_update_value(Option::take).flatten() else {
                return;
            };
            match answer {
                Live::Ready(answer)
                    if answer.coverage == Coverage::Complete
                        && (answer.stamp.workbook, answer.stamp.model)
                            == (pending.workbook, pending.model) =>
                {
                    let Key(_, _, row, column) = answer.body;
                    let Key(_, _, from_row, from_column) = request.at;
                    let moved = pending.editor.point_edge(
                        pending.intent.direction,
                        pending.intent.extend,
                        (from_row, from_column),
                        (row, column),
                    );
                    if moved && let Some(next) = pending.queued.pop_front() {
                        state.start(pending.editor, next, pending.queued);
                    }
                }
                Live::Refused(reason) => session.refuse(reason),
                _ => {}
            }
        });
        state
    }

    pub(crate) fn key(self, editor: FormulaAssist, input: &KeyInput) -> bool {
        let Some(direction) = point_arrow_direction(&input.key) else {
            return false;
        };
        let gesture = Gesture {
            direction,
            extend: input.shift,
        };
        let queued = self
            .pending
            .try_update_value(|pending| {
                if let Some(pending) = pending.as_mut().filter(|p| {
                    self.current(p)
                        && editor
                            .point_edge_origin(direction, gesture.extend)
                            .is_some()
                }) {
                    pending.queued.push_back(gesture);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        queued || self.start(editor, gesture, VecDeque::new())
    }

    fn sheet(self) -> Option<Sheet> {
        self.bar.point_sheet().or_else(|| {
            self.session
                .edit()
                .map(|draft| Sheet(draft.at.0, draft.at.1))
        })
    }

    fn current(self, pending: &Pending) -> bool {
        self.session.draft_revision() == pending.draft_revision
            && self.sheet() == Some(pending.sheet)
            && pending.editor.has_focus()
            && pending.editor.selection() == pending.caret
    }

    fn start(self, editor: FormulaAssist, intent: Gesture, queued: VecDeque<Gesture>) -> bool {
        let Some((row, column)) = editor.point_edge_origin(intent.direction, intent.extend) else {
            return false;
        };
        let Some(sheet) = self.sheet() else {
            return false;
        };
        let Some(stamp) = self.session.stamp() else {
            return false;
        };
        self.pending.set_value(Some(Pending {
            editor,
            draft_revision: self.session.draft_revision(),
            workbook: stamp.workbook,
            model: stamp.model,
            sheet,
            caret: editor.selection(),
            intent,
            queued,
        }));
        self.request.set(Some(DataEdgeFrom {
            at: Key(sheet.0, sheet.1, row, column),
            direction: intent.direction,
        }));
        true
    }
}
