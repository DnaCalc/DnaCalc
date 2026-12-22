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

    fn layout(&self) -> dna_kit::ViewLayout {
        use dna_kit::{Contribution, dialogs::merge};
        const CONTRIBUTIONS: &[Contribution] = &[
            Contribution { command: dna_kit::paste_special::FORMAT_PAINTER, label: "Format Painter" },
            Contribution { command: merge::CENTER, label: "Merge & Center" },
            Contribution { command: merge::ACROSS, label: "Merge Across" },
            Contribution { command: merge::CELLS, label: "Merge Cells" },
            Contribution { command: merge::UNMERGE, label: "Unmerge Cells" },
            Contribution { command: dna_kit::dialogs::page_setup::SET_AREA, label: "Set Print Area" },
            Contribution { command: dna_kit::dialogs::page_setup::ADD_AREA, label: "Add to Print Area" },
            Contribution { command: dna_kit::dialogs::page_setup::CLEAR_AREA, label: "Clear Print Area" },
            Contribution { command: dna_kit::dialogs::page_setup::INSERT_BREAK, label: "Insert Page Break" },
            Contribution { command: dna_kit::dialogs::page_setup::REMOVE_BREAK, label: "Remove Page Break" },
            Contribution { command: dna_kit::dialogs::page_setup::RESET_BREAKS, label: "Reset All Page Breaks" },
            Contribution { command: dna_kit::dialogs::page_setup::PRINT_TITLES, label: "Print Titles…" },
            Contribution { command: dna_kit::dialogs::page_setup::OPEN, label: "Page Setup…" },
            Contribution { command: dna_grid::printing::OPEN, label: "Print…" },
            Contribution { command: dna_grid::printing::SELECTION, label: "Print Selection…" },
        ];
        dna_kit::ViewLayout {
            stage: &["grid", "chart-sheet", "print-preview"],
            strip: dna_kit::StripContents::Excel,
            contributions: CONTRIBUTIONS,
        }
    }

    fn dock(&self) -> Option<dna_kit::view::DockSpec> {
        Some(dna_grid::selection_dock())
    }

    fn mount(&self, session: Session) -> MountedView {
        use leptos::prelude::*;
        let tints = Signal::derive(move || {
            session.view_setting(ID, "provenance_tints")
                .and_then(|setting| setting.as_bool())
                .unwrap_or(false)
        });
        // A column: a docked dialog (Find and Replace) takes a strip above the grid.
        MountedView::exact(leptos::view! {
            <div class="dna-classic-stage">
                {dna_kit::dialog::mount_docked(session)}
                {dna_grid::stage::mount(session, dna_grid::stage::SheetStage::active(tints))}
                {dna_grid::printing::mount(session)}
            </div>
        })
    }

    fn cancel_interaction(&self, session: Session) -> bool {
        dna_grid::printing::cancel(session) || dna_kit::dialog::close(session) || dna_grid::cancel_interaction(session)
    }
}

pub fn install(registry: &mut Registry) {
    registry.view(Classic);
    dna_grid::stage::install_blocks(registry);
}
