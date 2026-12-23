//! U0.29 (dc-bvceo): a view is a composition of what the catalogue publishes, and the window checks it.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::ViewId;
use dna_kit::{Composition, Contribution, StripContents, ViewLayout};
use dna_skin_runtime::view::{Installed, composed_faults};
use std::sync::Arc;

#[allow(dead_code)]
mod page;
use page::Page;

const RETRO: &str = "custom.retro";

fn window(install: impl FnOnce(&mut dna_kit::Registry)) -> Page {
    let workbook =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default()).unwrap();
    Page::with_registry(workbook, install)
}

fn faults(page: &Page, view: &str) -> Vec<String> {
    page.session.composition_faults(&ViewId(view.into())).iter().map(ToString::to_string).collect()
}

/// A worksheet view like Classic, under another name.
const LEDGER: Composition = Composition {
    id: "custom.ledger",
    title: "Ledger",
    profile: "excel-365-win-en-us",
    layout: ViewLayout {
        stage: &["grid", "chart-sheet", "print-preview"],
        strip: StripContents::Excel,
        contributions: &[Contribution { command: "sheet.rename", label: "Rename Sheet" }],
        ribbon: true,
    },
    key_tips: None,
    panel: None,
};

/// Native-only: it runs the views against a real host session.
#[test]
fn dc_bvceo__classic_and_retro_pass_the_same_layout_check_in_one_window() {
    let page = window(|registry| {
        dna_view_classic::install(registry);
        dna_view_explorer::install_docked(registry);
        dna_view_custom::install(registry);
    });
    for command in ["studio.new-view", "studio.try-on", "arrange.keep-suggestion-for-me"] {
        page.session.command(command).unwrap_or_else(|refused| panic!("{command}: {refused:?}"));
    }
    page.settle();
    let session = page.session;
    assert_eq!(session.view(), ViewId(RETRO.into()));

    let classic = session.composed(&ViewId("classic".into()));
    assert_eq!(classic.profile, "excel-365-win-en-us");
    assert_eq!(classic.stage, ["grid", "chart-sheet", "print-preview"]);
    assert!(classic.ribbon);
    assert_eq!(classic.panel.as_deref(), Some("selection-pane"));
    // Classic's two contributions and the nine commands the shell's Deck stands for.
    let deck = dna_shell::workbook::deck_commands();
    assert_eq!((classic.commands.len(), deck.len()), (11, 9));
    assert_eq!(classic.commands[0], ("contributions[0].command".to_owned(), "classic.print-preview".to_owned()));
    assert_eq!(classic.commands[2], ("shell.deck[0]".to_owned(), "file.page".to_owned()));

    // Retro came from a document. The window holds the same kind of layout for it and checks it the same way.
    let retro = session.composed(&ViewId(RETRO.into()));
    assert_eq!(retro.profile, "excel-365-win-en-us");
    assert_eq!(retro.stage, ["grid", "chart-sheet", "print-preview"]);
    assert_eq!((retro.panel, retro.commands.len()), (None, 9));

    assert_eq!(faults(&page, "classic"), Vec::<String>::new());
    assert_eq!(faults(&page, RETRO), Vec::<String>::new());
}

/// Native-only: it reads the exported installation beside the command line.
#[test]
fn dc_bvceo__classic_is_made_of_the_published_catalogue_alone() {
    let installed = Installed::from_json(include_str!("../../dnacalc/data/installation.json")).expect("the exported installation");
    let mut classic = dna_view_classic::COMPOSITION.composed();
    classic.commands.extend(dna_view_classic::COMPOSITION.key_tips.map(|command| ("key_tips".to_owned(), command.to_owned())));
    classic.commands.extend(
        dna_shell::workbook::deck_commands().into_iter().enumerate().map(|(index, command)| (format!("shell.deck[{index}]"), command.to_owned())),
    );
    assert_eq!(classic.commands.len(), 12);
    let found: Vec<String> = composed_faults(&classic, installed.known()).iter().map(ToString::to_string).collect();
    assert_eq!(found, Vec::<String>::new());

    // The same check refuses what the catalogue does not hold, each at its place.
    let mut wrong = classic.clone();
    wrong.profile = "lotus-123".into();
    wrong.stage = vec!["grid".into(), "sheet-tabs".into(), "ledger".into()];
    wrong.commands = vec![("contributions[0].command".into(), "classic.mail-merge".into()), ("shell.deck[0]".into(), "shell.secret".into())];
    wrong.panel = Some("inspector-of-everything".into());
    let found: Vec<String> = composed_faults(&wrong, installed.known()).iter().map(ToString::to_string).collect();
    assert_eq!(found, [
        "profile · Unknown keymap profile lotus-123",
        "stage[1] · sheet-tabs cannot be placed here",
        "stage[2] · There is no ledger block here",
        "contributions[0].command · command classic.mail-merge is not available",
        "shell.deck[0] · command shell.secret is not available",
        "panel · There is no panel called inspector-of-everything",
    ]);
    // With the profile known, what its ribbon runs is looked up too.
    let mut poorer = installed.clone();
    poorer.commands.remove("grid.bold");
    let found: Vec<String> = composed_faults(&classic, poorer.known()).iter().map(ToString::to_string).collect();
    assert_eq!(found, ["ribbon.tabs[1].items[11].command · Node h-1 · command grid.bold is not available"]);
}

/// Native-only: it runs the views against a real host session.
#[test]
fn dc_bvceo__an_unknown_command_and_a_hidden_shell_button_are_found_in_a_window() {
    const WRONG: Composition = Composition {
        id: "custom.wrong",
        layout: ViewLayout {
            contributions: &[
                Contribution { command: "sheet.rename", label: "Rename Sheet" },
                Contribution { command: "classic.mail-merge", label: "Mail Merge" },
            ],
            ..LEDGER.layout
        },
        ..LEDGER
    };
    let page = window(|registry| {
        dna_view_classic::install(registry);
        dna_view_explorer::install_docked(registry);
        registry.compose(LEDGER);
        registry.compose(WRONG);
    });
    assert_eq!(faults(&page, "custom.ledger"), Vec::<String>::new());
    assert_eq!(faults(&page, "custom.wrong"), ["contributions[1].command · command classic.mail-merge is not available"]);

    // A button the shell draws for a command the catalogue does not hold fails every view's check.
    let mut deck = dna_shell::workbook::deck_commands();
    deck.push("shell.secret");
    page.session.install_shell_controls("shell.deck", &deck);
    for view in ["classic", "custom.ledger"] {
        assert_eq!(faults(&page, view), ["shell.deck[9] · command shell.secret is not available"], "{view}");
    }
}

/// Native-only: it installs a registry into a real session.
#[test]
#[should_panic(expected = "view custom.wrong declares [\"grid\", \"chart-sheet\"] on its stage, and grid brings [\"grid\", \"chart-sheet\", \"print-preview\"]")]
fn dc_bvceo__a_composition_declares_exactly_what_its_work_area_brings() {
    window(|registry| {
        registry.compose(Composition {
            id: "custom.wrong",
            layout: ViewLayout { stage: &["grid", "chart-sheet"], ..LEDGER.layout },
            ..LEDGER
        });
    });
}

/// Native-only: it installs a registry into a real session.
#[test]
#[should_panic(expected = "view custom.wrong names the panel explorer, which none of its blocks offers")]
fn dc_bvceo__a_composition_takes_only_a_panel_that_one_of_its_blocks_offers() {
    window(|registry| {
        registry.compose(Composition { id: "custom.wrong", panel: Some("explorer"), ..LEDGER });
    });
}

/// dc-1vsn6.6 item 2. Native-only: it runs the views against a real host session.
#[test]
fn dc_1vsn6_6__a_window_checks_its_views_when_it_starts() {
    // A full window: Classic declares its stage and is checked; the views that place their own content are not.
    let page = Page::open();
    let probe = dna_shell::workbook::probe(page.session);
    assert_eq!(probe["composition"], serde_json::json!({ "views": ["classic"], "faults": [] }));

    // A composition that contributes a command nobody registered is found at start, by view and place.
    const WRONG: Composition = Composition {
        id: "custom.wrong",
        layout: ViewLayout { contributions: &[Contribution { command: "classic.mail-merge", label: "Mail Merge" }], ..LEDGER.layout },
        ..LEDGER
    };
    let page = window(|registry| {
        dna_view_classic::install(registry);
        dna_view_explorer::install_docked(registry);
        registry.compose(WRONG);
    });
    let probe = dna_shell::workbook::probe(page.session);
    assert_eq!(probe["composition"]["views"], serde_json::json!(["classic", "custom.wrong"]));
    assert_eq!(
        probe["composition"]["faults"],
        serde_json::json!(["custom.wrong · contributions[0].command · command classic.mail-merge is not available"])
    );
    // The view still opens: the check reports and stops nothing.
    page.session.show(ViewId("custom.wrong".into()));
    page.settle();
    assert_eq!(page.session.view(), ViewId("custom.wrong".into()));
}
