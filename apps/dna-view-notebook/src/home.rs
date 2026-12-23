//! The worksheet that holds the Notebook's own formulas. It is a sheet like any other, hidden until the person
//! asks for it, and its cells can be read, moved and deleted as any cell can.

use super::*;
use calc_skin::{Batch, Change, DependencyDirection, DependencyGrouping, DependencyKind, DependencyTarget, ModelChange};
use dna_kit::Seam;

const NAME: &str = "Notebook";

impl Snapshot {
    /// The sheet for the Notebook's formulas, `None` before the first of them and after it was deleted.
    /// A Notebook from before the sheet was marked has it where its last own formula is.
    pub(super) fn home(&self) -> Option<Sheet> {
        let on = |id| self.source(id).and_then(first_cell).map(|at| Sheet(at.0, at.1));
        self.chain.home.and_then(on).or_else(|| {
            self.chain.cells.iter().rev().filter(|item| item.owns_cell()).find_map(|item| on(item.id))
        })
    }

    /// The entry showed cells that no longer exist.
    pub(super) fn is_broken(&self, item: &Item) -> bool {
        self.source(item.id).is_none() && match item.kind {
            Kind::Formula => true,
            Kind::Table { .. } | Kind::Control { .. } | Kind::Chart { .. } => self.anchor(item.id).is_some(),
            Kind::CodeSlot | Kind::Function { .. } | Kind::Prose { .. } => false,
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
        let snapshot = state.snapshot().ok()?;
        let at = |item: &Item| snapshot.source(item.id).and_then(first_cell);
        let mut using: std::collections::BTreeSet<AnchorId> = snapshot.chain.cells.iter()
            .filter(|item| snapshot.part.body.anchor_on(item.id, gone)).map(|item| item.id).collect();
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
