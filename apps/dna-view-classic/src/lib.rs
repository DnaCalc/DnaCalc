//! Classic: the workbook as Excel shows it, on the shared worksheet grid.

use calc_skin::ViewId;
use dna_kit::{MountedView, Registry, Session, View, ViewCommand, ViewSpec};

mod excel_key_tips;

pub const ID: &str = "classic";

struct Classic;

impl View for Classic {
    fn spec(&self) -> ViewSpec {
        ViewSpec {
            id: ViewId(ID.into()),
            title: "Classic",
            profile: "excel-365-win-en-us",
        }
    }

    fn commands(&self, session: Session) -> Vec<ViewCommand> {
        let view = self.spec().id;
        session.set_key_tips(view.clone(), excel_key_tips::EXCEL_KEY_TIPS);
        let mut commands = dna_grid::commands(&view, session);
        commands.extend(dna_grid::printing::commands(&view, session));
        commands.extend(dna_kit::paste_special::commands(&view, session));
        commands.extend(dna_kit::dialogs::commands(&view, session));
        commands.push(
            ViewCommand::new(&view, "classic.key-tips", "Key tips", &["F10"], move |_| {
                session.toggle_key_tips();
                Ok(())
            })
            .when("!editing"),
        );
        commands
    }

    fn deck_buttons(&self) -> &'static [dna_kit::view::DeckButton] {
        use dna_kit::{dialogs::merge, view::DeckButton};
        &[
            DeckButton { command: dna_kit::paste_special::FORMAT_PAINTER, label: "Format Painter" },
            DeckButton { command: merge::CENTER, label: "Merge & Center" },
            DeckButton { command: merge::ACROSS, label: "Merge Across" },
            DeckButton { command: merge::CELLS, label: "Merge Cells" },
            DeckButton { command: merge::UNMERGE, label: "Unmerge Cells" },
            DeckButton { command: dna_kit::dialogs::page_setup::SET_AREA, label: "Set Print Area" },
            DeckButton { command: dna_kit::dialogs::page_setup::ADD_AREA, label: "Add to Print Area" },
            DeckButton { command: dna_kit::dialogs::page_setup::CLEAR_AREA, label: "Clear Print Area" },
            DeckButton { command: dna_kit::dialogs::page_setup::INSERT_BREAK, label: "Insert Page Break" },
            DeckButton { command: dna_kit::dialogs::page_setup::REMOVE_BREAK, label: "Remove Page Break" },
            DeckButton { command: dna_kit::dialogs::page_setup::RESET_BREAKS, label: "Reset All Page Breaks" },
            DeckButton { command: dna_kit::dialogs::page_setup::PRINT_TITLES, label: "Print Titles…" },
            DeckButton { command: dna_kit::dialogs::page_setup::OPEN, label: "Page Setup…" },
            DeckButton { command: dna_grid::printing::OPEN, label: "Print…" },
            DeckButton { command: dna_grid::printing::SELECTION, label: "Print Selection…" },
        ]
    }

    fn dock(&self) -> Option<dna_kit::view::DockSpec> {
        Some(dna_grid::selection_dock())
    }

    fn mount(&self, session: Session) -> MountedView {
        use leptos::prelude::*;
        let chart = Signal::derive(move || session.summary().and_then(|summary| summary.chart_sheet));
        // A column: a docked dialog (Find and Replace) takes a strip above the grid.
        MountedView::exact(leptos::view! {
            <div class="dna-classic-stage">
                {dna_kit::dialog::mount_docked(session)}
                <Show when=move || chart.get().is_some() fallback=move || {
                    dna_grid::mount_with_tints(session, move || {
                        session.view_setting(ID, "provenance_tints")
                            .and_then(|setting| setting.as_bool())
                            .unwrap_or(false)
                    })
                }>
                    {chart_stage(session, chart)}
                </Show>
                {dna_kit::dialog::mount(session)}
                {dna_grid::printing::mount(session)}
            </div>
        })
    }

    fn cancel_interaction(&self, session: Session) -> bool {
        dna_grid::printing::cancel(session) || dna_kit::dialog::close(session) || dna_grid::cancel_interaction(session)
    }
}

fn chart_stage(session: Session, chart: leptos::prelude::Signal<Option<calc_skin::grid::Sheet>>) -> impl leptos::IntoView {
    use calc_skin::query::Objects;
    use dna_kit::Live;
    use leptos::prelude::*;

    // A chart sheet renders all series together. Give it room for a full chart's points.
    let objects = session.following_with_budget::<Objects>(calc_skin::Budget {
        cells: 16_384,
        millis: 500,
        ..dna_kit::PAGE_BUDGET
    });
    view! {
        <section class="dna-classic-chart-sheet" data-dnacalc="chart-sheet" aria-label="Chart sheet">
            {move || match objects.at(chart.get().map(|sheet| Objects { sheet })) {
                Live::Ready(answer) if session.stamp().is_some_and(|stamp| stamp.workbook == answer.stamp.workbook) => {
                    if answer.body.charts.is_empty() {
                        let label = if answer.body.unread_charts == 0 { "This chart sheet is empty." }
                            else { "This chart sheet could not be displayed." };
                        view! { <p role="status">{label}</p> }.into_any()
                    } else {
                        answer.body.charts.into_iter().map(|object| dna_kit::page::render_chart(object.image))
                            .collect_view().into_any()
                    }
                }
                Live::Refused(_) => view! { <p role="alert">"This chart sheet could not be displayed."</p> }.into_any(),
                _ => view! { <p role="status">"Loading chart sheet…"</p> }.into_any(),
            }}
        </section>
    }
}

pub fn install(registry: &mut Registry) {
    registry.view(Classic);
}
