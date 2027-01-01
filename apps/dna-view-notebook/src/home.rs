//! The worksheet that holds the Notebook's own formulas. It is a sheet like any other, hidden until the person
//! asks for it, and its cells can be read, moved and deleted as any cell can.

use super::*;
use calc_skin::{Batch, Change, DependencyDirection, DependencyGrouping, DependencyKind, DependencyTarget, ModelChange, PresentationChange};
use dna_kit::Seam;

const NAME: &str = "Notebook";

impl Snapshot {
    /// The sheet for the Notebook's formulas, `None` before the first of them and after it was deleted.
    pub(super) fn home(&self) -> Option<Sheet> {
        self.source(self.chain.home?).and_then(first_cell).map(|at| Sheet(at.0, at.1))
    }

    /// The entry showed cells that no longer exist.
    pub(super) fn is_broken(&self, item: &Item) -> bool {
        self.source(item.id).is_none() && match item.kind {
            Kind::Formula => true,
            Kind::Table { .. } | Kind::Control { .. } | Kind::Chart { .. } => self.anchor(item.id).is_some(),
            Kind::CodeSlot { .. } | Kind::Function { .. } | Kind::Prose { .. } => false,
        }
    }
}

/// The name for a new sheet: a person's own sheet named Notebook keeps its name.
pub(super) fn free_name(session: Session) -> String {
    let sheets = session.summary().map(|summary| summary.sheets).unwrap_or_default();
    let taken = |name: &str| sheets.iter().any(|sheet| sheet.name.eq_ignore_ascii_case(name));
    if !taken(NAME) {
        return NAME.into();
    }
    (2_u32..).map(|number| format!("{NAME} ({number})")).find(|name| !taken(name)).expect("a free sheet name")
}

fn sheet(state: State) -> Option<calc_skin::SheetSummary> {
    let home = state.snapshot().ok()?.home()?;
    state.session.summary()?.sheets.into_iter().find(|entry| entry.sheet == home)
}

/// Shows or hides the sheet. The chosen Notebook cell stays chosen.
pub(super) fn show(state: State, shown: Option<bool>) -> Result<(), String> {
    let entry = sheet(state).ok_or("The Notebook has no formulas of its own yet.")?;
    let shown = shown.unwrap_or(!entry.visible);
    if shown == entry.visible {
        return Ok(());
    }
    let snapshot = state.snapshot()?;
    let chosen = state.selected(&snapshot).map(|index| snapshot.chain.cells[index].id);
    state.session.submit_then(change(state, entry.sheet, shown)?, move || {
        if state.session.view().0 == ID
            && let (Ok(snapshot), Some(id)) = (state.snapshot(), chosen)
        {
            state.select(snapshot.part.stamp, id, snapshot.source(id));
        }
    });
    Ok(())
}

fn change(state: State, sheet: Sheet, shown: bool) -> Result<Batch, String> {
    if !matches!(state.session.seam(), Seam::Idle) {
        return Err("Finish the change in progress first.".into());
    }
    let stamp = state.session.stamp().ok_or("Open a workbook first.")?;
    Ok(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some(if shown { "Show Notebook sheet" } else { "Hide Notebook sheet" }.into()),
        changes: vec![Change::Model(ModelChange::SetSheetHidden { sheet, hidden: !shown })],
    })
}

/// Goes to the cells in Classic. A hidden sheet is shown first, since Classic shows no hidden sheet.
pub(super) fn reveal(state: State, source: SourceRef) -> Result<(), String> {
    let session = state.session;
    let on = match &source {
        SourceRef::Object { sheet, .. } | SourceRef::Sheet(sheet) => Some(*sheet),
        source => first_cell(source).map(|at| Sheet(at.0, at.1)),
    };
    let hidden = session.summary().and_then(|summary| {
        summary.sheets.into_iter().find(|entry| Some(entry.sheet) == on && !entry.visible).map(|entry| entry.sheet)
    });
    let go = move || {
        session.request_view(ViewId("classic".into()), dna_kit::session::ViewCause::Person)?;
        session.navigate(Target::Source(source));
        Ok(())
    };
    match hidden {
        Some(sheet) => {
            session.submit_then(change(state, sheet, true)?, move || {
                if let Err(reason) = go() {
                    session.refuse(calc_skin::Refusal::Invalid { reason });
                }
            });
            Ok(())
        }
        None => go(),
    }
}

/// Where the formulas are kept, and whether that sheet is shown among the worksheets.
pub(super) fn flag(state: State) -> impl IntoView {
    let home = Memo::new(move |_| sheet(state).map(|entry| (entry.name, entry.visible)));
    move || home.get().map(|(name, visible)| view! {
        <label class="dna-notebook-hint dna-notebook-home" data-notebook-home=if visible { "shown" } else { "hidden" }>
            <input type="checkbox" data-command="notebook.show-sheet" prop:checked=visible
                on:change=move |event| commands::invoke(state.session, "notebook.show-sheet", event_target_checked(&event))/>
            {format!("Show the worksheet {name}, which holds this Notebook’s formulas")}
        </label>
    })
}

/// Tells the question before a sheet is deleted how many entries use it: those that show its cells, and the
/// Notebook's own formulas that read it.
pub(super) fn tell_uses(state: State) {
    let reads = state.session.following::<query::Deps>();
    dna_kit::dialog::sheet_use(state.session, move |gone| {
        // The question about a Notebook that goes counts what others read.
        if state.leaving.with(Option::is_some) {
            return None;
        }
        let snapshot = state.snapshot().ok()?;
        let at = |item: &Item| snapshot.source(item.id).and_then(first_cell);
        let mut using: std::collections::BTreeSet<AnchorId> = snapshot.chain.cells.iter()
            .filter(|item| snapshot.part.body.anchor_on(item.id, gone)
                || matches!(&item.kind, Kind::Prose { links, .. } if prose_links::Link::on(links, &snapshot, gone))).map(|item| item.id).collect();
        let home = snapshot.home().filter(|home| *home != gone);
        let own: Vec<(AnchorId, Key)> = snapshot.chain.cells.iter()
            .filter_map(|item| Some((item.id, at(item)?)))
            .filter(|(_, at)| Some(Sheet(at.0, at.1)) == home).collect();
        let answer = reads.at(home.filter(|_| !own.is_empty()).map(|sheet| query::Deps {
            of: SourceRef::Cells { sheet, areas: own.iter().map(|(_, at)| Area(*at, *at)).collect() },
            dir: DependencyDirection::Precedents,
            depth: 1,
            group: DependencyGrouping::Reference,
        }));
        if let Live::Ready(answer) = answer
            && let Some(graph) = draft::body(answer.body)
        {
            let area = |node: usize| match graph.nodes.get(node) {
                Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) => areas.first().copied(),
                Some(DependencyTarget::SheetSpan { area, .. }) => Some(*area),
                _ => None,
            };
            let on_gone = |node| area(node).is_some_and(|area| Sheet(area.0.0, area.0.1) == gone);
            for (id, at) in &own {
                let direct = graph.edges.iter().filter(|edge| {
                    edge.kind != DependencyKind::Member && area(edge.from).is_some_and(|from| draft::contains(from, Area(*at, *at)))
                });
                for edge in direct {
                    // A name stands between the formula and the cells it names.
                    let named = area(edge.to).is_none()
                        && graph.edges.iter().any(|next| next.from == edge.to && on_gone(next.to));
                    if on_gone(edge.to) || named {
                        using.insert(*id);
                    }
                }
            }
        }
        match using.len() {
            0 => None,
            1 => Some("1 Notebook entry uses this sheet. Its reference to it will break.".into()),
            count => Some(format!("{count} Notebook entries use this sheet. Their references to it will break.")),
        }
    });
}

/// A Notebook that is to be deleted, and the worksheet with its formulas.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Leaving {
    doc: DocId,
    name: String,
    sheet: calc_skin::SheetSummary,
}

/// What becomes of the worksheet.
#[derive(Clone, Copy, PartialEq)]
enum After {
    Delete,
    Stay,
    Unhide,
}

/// Deletes the Notebook that is open. One with formulas of its own asks about their worksheet first.
pub(super) fn leave(state: State) -> Result<(), String> {
    let doc = untrack(|| state.snapshot())?.doc.ok_or("There is nothing to delete.")?;
    let Some(sheet) = untrack(|| sheet(state)) else {
        return NOTEBOOKS.delete(state.session);
    };
    let name = untrack(|| NOTEBOOKS.all(state.session)).into_iter().find(|own| own.doc == doc).map_or_else(|| NAME.into(), |own| own.name);
    state.leaving.set(Some(Leaving { doc, name, sheet }));
    Ok(())
}

pub(super) fn question(state: State) -> impl IntoView {
    let session = state.session;
    let atlas = session.following::<query::DependencyAtlasOf>();
    let names = session.following::<query::Inventory>();
    let asks = move || state.leaving.with(Option::is_some);
    // How many formulas elsewhere read the worksheet. A formula that uses a name of this Notebook reads it too.
    let readers = Memo::new(move |_| {
        let answer = atlas.at(asks().then_some(query::DependencyAtlasOf));
        let sheet = state.leaving.with(|leaving| leaving.as_ref().map(|leaving| leaving.sheet.sheet))?;
        let Live::Ready(answer) = answer else { return None };
        Some(draft::body(answer.body)?.links.iter().filter(|link| link.precedent == sheet && link.consumer != sheet).map(|link| link.readers).sum::<u64>())
    });
    // The names of its cells mean nothing without them.
    let own = Memo::new(move |_| {
        let answer = names.at(asks().then(|| query::Inventory { kinds: vec![calc_skin::InventoryKind::NamedRanges] }));
        let sheet = state.leaving.with(|leaving| leaving.as_ref().map(|leaving| leaving.sheet.sheet))?;
        let Live::Ready(answer) = answer else { return None };
        Some(answer.body.into_iter().filter_map(|item| match item {
            calc_skin::InventoryItem::Name { scope: calc_skin::NameScope::Workbook, name, source: Some(area), .. } if Sheet(area.0.0, area.0.1) == sheet => Some(name),
            _ => None,
        }).collect::<Vec<_>>())
    });
    move || state.leaving.get().map(|leaving| {
        let sheet = leaving.sheet.clone();
        let texts = move || {
            // Asked for while the question stands, so that they are here with the answer.
            own.track();
            let first = format!("Delete {}? Its formulas are on the worksheet {}{}. What should happen to that worksheet?",
                leaving.name, sheet.name, if sheet.visible { "" } else { ", which is hidden" });
            let read = readers.get().filter(|readers| *readers > 0).map(|readers| if readers == 1 {
                "1 formula elsewhere reads it. Without the worksheet, that formula shows an error.".to_owned()
            } else {
                format!("{readers} formulas elsewhere read it. Without the worksheet, they show an error.")
            });
            [first].into_iter().chain(read).chain(elsewhere(state, sheet.sheet)).chain(dna_kit::dialog::sheet_uses(session, sheet.sheet)).collect()
        };
        let delete = ("delete", "Delete worksheet".to_owned());
        let buttons = if leaving.sheet.visible {
            vec![delete, ("stay", "Keep worksheet".into())]
        } else {
            vec![delete, ("stay", "Leave hidden".into()), ("unhide", "Unhide".into())]
        };
        // Enter takes the answer that loses nothing.
        dna_kit::dialog::choose("notebook-delete", texts, buttons, 1, move |chosen| {
            let after = match chosen {
                Some("delete") => Some(After::Delete),
                Some("stay") => Some(After::Stay),
                Some("unhide") => Some(After::Unhide),
                _ => None,
            };
            let done = after.map_or(Ok(()), |after| delete_with(state, after, own.get_untracked()));
            state.leaving.set(None);
            dna_kit::changes::told(session, done);
        })
    })
}

/// Tells of the formulas on the worksheet that other Notebooks took over by cut and paste: they stay where they were.
fn elsewhere(state: State, sheet: Sheet) -> Option<String> {
    let snapshot = state.snapshot().ok()?;
    let body = &snapshot.part.body;
    let moved = body.documents.iter().filter(|doc| doc.view.0 == ID && Some(doc.id) != snapshot.doc)
        .filter_map(|doc| serde_json::from_value::<Chain>(doc.body.clone()).ok())
        .flat_map(|chain| chain.cells).filter(|item| body.anchor_on(item.id, sheet)).count();
    match moved {
        0 => None,
        1 => Some("1 entry of another Notebook is on this worksheet. Without the worksheet, that entry is lost.".into()),
        count => Some(format!("{count} entries of other Notebooks are on this worksheet. Without the worksheet, they are lost.")),
    }
}

/// The Notebook and its worksheet go in one step of Undo.
fn delete_with(state: State, after: After, names: Option<Vec<String>>) -> Result<(), String> {
    let leaving = state.leaving.get_untracked().ok_or("There is nothing to delete.")?;
    if !untrack(|| matches!(state.session.seam(), Seam::Idle)) {
        return Err("Finish the change in progress first.".into());
    }
    let snapshot = untrack(|| state.snapshot())?;
    if snapshot.doc != Some(leaving.doc) {
        return Err("The Notebook changed. Try again.".into());
    }
    let sheet = leaving.sheet.sheet;
    let ids = snapshot.chain.cells.iter().map(|item| item.id).chain(snapshot.chain.home);
    let mut changes: Vec<Change> = ids.filter(|id| snapshot.anchor(*id).is_some())
        .map(|anchor| Change::Presentation(PresentationChange::RemoveAnchor { anchor })).collect();
    changes.push(Change::Presentation(PresentationChange::RemoveDoc { doc: leaving.doc }));
    match after {
        After::Delete => {
            let names = names.ok_or("The names of the workbook are still being read. Try again.")?;
            changes.extend(names.into_iter().map(|name| super::names::change(calc_skin::NameChange::Remove { name })));
            changes.push(Change::Model(ModelChange::DeleteSheet { sheet, confirmed: true }));
        }
        After::Unhide => changes.push(Change::Model(ModelChange::SetSheetHidden { sheet, hidden: false })),
        After::Stay => {}
    }
    let mut batch = Batch {
        id: String::new(),
        workbook: Some(snapshot.part.stamp.workbook),
        base: Some(snapshot.part.stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some(format!("Delete {}", leaving.name)),
        changes,
    };
    if after != After::Stay {
        super::names::pin_workbook_revision(state.session, &snapshot, &mut batch)?;
    }
    let gone: Vec<Key> = snapshot.chain.cells.iter().filter_map(|item| snapshot.source(item.id).and_then(first_cell))
        .filter(|at| after == After::Delete && Sheet(at.0, at.1) == sheet).collect();
    state.send(batch, move |_| gone.into_iter().for_each(|at| state.session.revert_held(at)));
    Ok(())
}
