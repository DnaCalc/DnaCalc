//! U0.26 (dc-ellhu): the Retro view, started from the window and used against the real workbook service.
#![cfg(not(target_arch = "wasm32"))]
#![allow(non_snake_case)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::Area;
use calc_skin::nodes::{CommandNode, NodeKind};
use calc_skin::{CellFormatting, FormatColor, HorizontalAlignment, Selection, SourceRef, ViewId};
use dna_kit::commands::{CommandId, CommandState, Invocation, NOT_IN_THIS_WINDOW, Reading, StateValue};
use dna_kit::files::{self, Carrier};
use dna_kit::{Focus, KeyInput, Session, Slot};
use leptos::prelude::*;
use serde_json::{Value, json};
use std::rc::Rc;
use std::sync::Arc;

#[allow(dead_code)]
mod page;
use page::Page;

const RETRO: &str = "custom.retro";

fn blank() -> HostSession {
    let options = HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..HostOptions::default() };
    HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), options).unwrap()
}

/// A window whose person asked for a new view, tried it on and kept it.
fn retro() -> Page {
    let page = Page::with_registry(blank(), |registry| {
        dna_view_classic::install(registry);
        dna_view_custom::install(registry);
    });
    for command in ["studio.new-view", "studio.try-on", "arrange.keep-suggestion-for-me"] {
        page.session.command(command).unwrap_or_else(|refused| panic!("{command}: {refused:?}"));
    }
    page.settle();
    assert_eq!(page.session.view(), ViewId(RETRO.into()));
    page
}

fn run(page: &Page, command: &str, args: Value) -> Result<(), String> {
    let done = page.session.run(&Invocation { command: command.into(), args }).map_err(|refused| format!("{refused:?}"));
    page.settle();
    done
}

fn state(page: &Page, command: &str) -> CommandState {
    page.session.command_state(&CommandId::from(command));
    page.settle();
    page.session.command_state(&CommandId::from(command)).unwrap_or_else(|| panic!("no command {command}"))
}

fn select(page: &Page, from: (u32, u32), to: (u32, u32)) {
    let first = page.at(from.0, from.1);
    page.session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: page.sheet, areas: vec![Area(first, page.at(to.0, to.1))] },
        active: Some(first), grouped: Vec::new(), item: None,
    });
    page.settle();
}

fn format(page: &Page, at: (u32, u32)) -> CellFormatting {
    let at = page.at(at.0, at.1);
    page::format_of(page, Area(at, at)).common
}

fn leaves<'a>(nodes: &'a [CommandNode], found: &mut Vec<&'a CommandNode>) {
    for node in nodes {
        if !matches!(node.kind, NodeKind::Menu | NodeKind::Separator) {
            found.push(node);
        }
        leaves(&node.children, found);
    }
}

fn alt(session: Session, key: &str) -> bool {
    session.key(&KeyInput {
        key: key.into(), ctrl: false, alt: true, shift: false, meta: false, alt_graph: false, composing: false,
    }, Focus::Stage)
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_ellhu__retro_has_excel_2003s_nine_menus_and_every_entry_runs_or_says_why_not() {
    let page = retro();
    let document = page.session.document().unwrap();
    let chrome = &document.manifest.chrome;
    let menus: Vec<_> = chrome.menus.iter().map(|menu| (menu.label.as_str(), menu.mnemonic.unwrap())).collect();
    assert_eq!(menus, [
        ("File", 'F'), ("Edit", 'E'), ("View", 'V'), ("Insert", 'I'), ("Format", 'O'), ("Tools", 'T'), ("Data", 'D'),
        ("Window", 'W'), ("Help", 'H'),
    ]);
    assert_eq!(chrome.toolbars.iter().map(|bar| bar.id.as_str()).collect::<Vec<_>>(), ["standard", "formatting"]);

    let mut all = Vec::new();
    leaves(&chrome.menus, &mut all);
    chrome.toolbars.iter().for_each(|bar| leaves(&bar.items, &mut all));
    for node in all {
        match &node.unavailable {
            Some(gap) => assert!(gap.owner.starts_with("dc-") && !gap.reason.is_empty(), "{}", node.id),
            None => {
                let command = node.command.as_deref().unwrap();
                let state = state(&page, command);
                // The program around the window opens and saves files, and there is none here.
                let files = ["file.open", "file.save", "file.save-as"].contains(&command);
                assert_eq!(files, state.reason.as_deref() == Some(NOT_IN_THIS_WINDOW), "{command}: {state:?}");
                // A new workbook has nothing to undo.
                assert!(files || command.starts_with("edit.") || state.enabled, "{command}: {state:?}");
            }
        }
    }
    // Every entry of a menu has a letter, but for the palettes and splits of the toolbars.
    fn lettered(nodes: &[CommandNode]) {
        for node in nodes.iter().filter(|node| node.kind != NodeKind::Separator) {
            assert!(node.mnemonic.is_some(), "{}", node.id);
            lettered(&node.children);
        }
    }
    lettered(&chrome.menus);
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_ellhu__alt_and_f10_go_to_the_menus_of_the_view_with_the_keys() {
    let page = retro();
    let session = page.session;
    let calls = || session.menu_call();
    for (count, letter) in "feviotdwh".chars().enumerate() {
        assert!(alt(session, &letter.to_string()), "Alt+{letter}");
        assert_eq!(calls(), (count as u64 + 1, Some(letter)));
    }
    // A letter of no menu is left for whoever has it, and Shift makes it another key.
    assert!(!alt(session, "x"));
    assert!(alt(session, "O"));
    assert_eq!(calls(), (10, Some('o')));
    assert!(page.press("F10", Focus::Stage));
    assert_eq!(calls(), (11, None));
    // Alt alone goes there when it is let go, and not after a key that used it.
    let bare = KeyInput { key: "Alt".into(), ctrl: false, alt: true, shift: false, meta: false, alt_graph: false, composing: false };
    assert!(session.key(&bare, Focus::Stage));
    session.key_released(&bare);
    assert_eq!(calls(), (12, None));
    session.key(&bare, Focus::Stage);
    alt(session, "x");
    session.key_released(&bare);
    assert_eq!(calls().0, 12);
    // A dialog field and a cell being typed keep their keys.
    session.key(&bare, Focus::Field);
    session.begin_edit(page.at(1, 1), Some("x".into()));
    assert!(!alt(session, "f"));
    session.cancel();
    assert_eq!(calls().0, 12);

    // Beside Retro, Classic has its own answer to the same keys.
    session.open_companion(ViewId("classic".into())).unwrap();
    assert_eq!(session.focused_slot(), Slot::Companion);
    assert!(page.press("F10", Focus::Stage));
    assert_eq!((calls().0, session.key_tip_path().as_deref()), (12, Some("")));
    session.dismiss_key_tips();
    session.focus_slot(Slot::Stage);
    assert!(page.press("F10", Focus::Stage));
    assert_eq!((calls().0, session.key_tip_path()), (13, None));
}

/// Native-only: edits through the real workbook service.
#[test]
fn dc_ellhu__enter_keeps_the_entry_and_moves_down_in_a_view_document() {
    let page = retro();
    select(&page, (2, 2), (2, 2));
    for (row, digit) in [(2, "1"), (3, "2")] {
        assert_eq!(page.session.active(), Some(page.at(row, 2)));
        assert!(page.press(digit, Focus::Stage));
        assert!(page.press("Enter", Focus::Editor));
    }
    assert_eq!(page.session.active(), Some(page.at(4, 2)));
    assert_eq!([page.shown(page.at(2, 2)), page.shown(page.at(3, 2))], ["1", "2"]);
}

/// Native-only: edits through the real workbook service.
#[test]
fn dc_ellhu__the_formatting_bar_sets_shows_and_undoes_every_property() {
    let page = retro();
    let text = |command: &str| match state(&page, command).value {
        Reading::Known(StateValue::Text(text)) => Some(text),
        Reading::Known(StateValue::Number(number)) => Some(number.to_string()),
        _ => None,
    };
    let checked = |command: &str| state(&page, command).checked;
    run(&page, "grid.font-name", json!("Verdana")).unwrap();
    run(&page, "grid.font-size", json!("14")).unwrap();
    assert_eq!((text("grid.font-name"), text("grid.font-size")), (Some("Verdana".into()), Some("14".into())));
    // Two fonts selected together have no one name, and one value makes them the same.
    select(&page, (1, 1), (2, 2));
    assert_eq!(state(&page, "grid.font-name").value, Reading::Mixed);
    let before = format(&page, (2, 2)).font_name;
    run(&page, "grid.font-name", json!("Georgia")).unwrap();
    assert_eq!(text("grid.font-name"), Some("Georgia".into()));
    page.session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!((format(&page, (1, 1)).font_name, format(&page, (2, 2)).font_name), (Some("Verdana".into()), before));

    select(&page, (3, 1), (3, 1));
    run(&page, "grid.align-center", Value::Null).unwrap();
    assert_eq!((checked("grid.align-center"), checked("grid.align-left")), (Reading::Known(true), Reading::Known(false)));
    run(&page, "grid.align-center", Value::Null).unwrap();
    assert_eq!(format(&page, (3, 1)).horizontal, Some(HorizontalAlignment::General));
    for (command, indent) in [("grid.increase-indent", 1), ("grid.increase-indent", 2), ("grid.decrease-indent", 1)] {
        run(&page, command, Value::Null).unwrap();
        let now = format(&page, (3, 1));
        assert_eq!((now.horizontal, now.indent), (Some(HorizontalAlignment::Left), Some(indent)));
    }

    run(&page, "grid.fill-color", json!("#FFFF00")).unwrap();
    run(&page, "grid.font-color", json!("#FF0000")).unwrap();
    let now = format(&page, (3, 1));
    assert_eq!((now.fill_color, now.font_color), (Some(FormatColor::Rgb([255, 255, 0])), Some(FormatColor::Rgb([255, 0, 0]))));
    run(&page, "grid.fill-color", json!("automatic")).unwrap();
    assert_eq!(format(&page, (3, 1)).fill_color, Some(FormatColor::Automatic));

    // Decimals start from what General shows, and step in the code that is there.
    let at = page.at(4, 1);
    page.session.begin_edit(at, Some("=1234+1/2".into()));
    page.press("Enter", Focus::Editor);
    select(&page, (4, 1), (4, 1));
    let mut seen = Vec::new();
    for command in ["grid.increase-decimal", "grid.comma-style", "grid.decrease-decimal", "grid.currency-style", "grid.format-percentage"] {
        run(&page, command, Value::Null).unwrap();
        seen.push(page::format_of(&page, Area(at, at)).sample_text.trim().to_owned());
    }
    assert_eq!(seen, ["1234.50", "1,234.50", "1,234.5", "$1,234.50", "123450%"].map(|text| text.to_owned()).to_vec());

    run(&page, "grid.zoom", json!("75%")).unwrap();
    assert_eq!(text("grid.zoom"), Some("75".into()));
    for (command, args) in [("grid.zoom", json!("5%")), ("grid.font-size", json!("0")), ("grid.font-name", json!(12)), ("grid.fill-color", json!("red"))] {
        assert!(run(&page, command, args).is_err(), "{command}");
    }
}

/// Native-only: edits through the real workbook service.
#[test]
fn dc_coi23__the_buttons_of_home_change_the_cells_and_a_second_press_takes_it_back() {
    use calc_skin::{TextOrientation, UnderlineStyle, VerticalAlignment};
    let page = retro();
    let none = || Value::Null;
    select(&page, (3, 1), (3, 1));
    let size = |page: &page::Page| format(page, (3, 1)).font_size;
    run(&page, "grid.font-size", json!("11")).unwrap();
    run(&page, "grid.increase-font-size", none()).unwrap();
    assert_eq!(size(&page).as_deref(), Some("12"));
    run(&page, "grid.decrease-font-size", none()).unwrap();
    assert_eq!(size(&page).as_deref(), Some("11"));
    run(&page, "grid.double-underline", none()).unwrap();
    assert_eq!(format(&page, (3, 1)).underline, Some(UnderlineStyle::Double));
    run(&page, "grid.double-underline", none()).unwrap();
    assert_eq!(format(&page, (3, 1)).underline, Some(UnderlineStyle::None));

    for (command, to) in [("grid.align-top", VerticalAlignment::Top), ("grid.align-middle", VerticalAlignment::Center)] {
        run(&page, command, none()).unwrap();
        assert_eq!((format(&page, (3, 1)).vertical, state(&page, command).checked), (Some(to), Reading::Known(true)));
        run(&page, command, none()).unwrap();
        assert_eq!((format(&page, (3, 1)).vertical, state(&page, command).checked), (Some(VerticalAlignment::Bottom), Reading::Known(false)));
    }
    for (command, to) in [
        ("grid.angle-counterclockwise", TextOrientation::Degrees(45)), ("grid.angle-clockwise", TextOrientation::Degrees(-45)),
        ("grid.vertical-text", TextOrientation::Stacked), ("grid.rotate-text-up", TextOrientation::Degrees(90)),
        ("grid.rotate-text-down", TextOrientation::Degrees(-90)),
    ] {
        run(&page, command, none()).unwrap();
        assert_eq!((format(&page, (3, 1)).orientation, state(&page, command).checked), (Some(to), Reading::Known(true)), "{command}");
    }
    run(&page, "grid.rotate-text-down", none()).unwrap();
    assert_eq!(format(&page, (3, 1)).orientation, Some(TextOrientation::Degrees(0)));
    run(&page, "grid.center-across-selection", none()).unwrap();
    assert_eq!(format(&page, (3, 1)).horizontal, Some(HorizontalAlignment::CenterAcrossSelection));
    assert_eq!(state(&page, "grid.lock-cell").checked, Reading::Known(true));
    run(&page, "grid.lock-cell", none()).unwrap();
    assert_eq!((format(&page, (3, 1)).locked, state(&page, "grid.lock-cell").checked), (Some(false), Reading::Known(false)));

    run(&page, "grid.number-format", json!("0.00%")).unwrap();
    assert_eq!(state(&page, "grid.number-format").value, Reading::Known(StateValue::Text("0.00%".into())));
    assert!(run(&page, "grid.number-format", json!("Custom")).is_err());
}

/// Native-only: edits through the real workbook service. The cases are Excel 16.0.20625's own (dc-ellhu).
#[test]
fn dc_ellhu__indent_steps_each_cell_and_decimals_follow_the_active_one() {
    use HorizontalAlignment::{Center, Distributed, General, Left, Right};
    let page = retro();
    let set = |row: u32, format: CellFormatting| {
        select(&page, (row, 1), (row, 1));
        page.session.submit(calc_skin::Batch {
            id: String::new(), workbook: page.session.stamp().map(|stamp| stamp.workbook), base: page.session.stamp().map(|stamp| stamp.model),
            expects: Vec::new(), selection_seq: None, label: None,
            changes: vec![calc_skin::Change::Model(calc_skin::ModelChange::FormatCells {
                areas: vec![Area(page.at(row, 1), page.at(row, 1))], format: Box::new(format),
            })],
        });
        page.settle();
    };
    let indents = |cells: &[(HorizontalAlignment, u16)], command: &str| {
        for (row, (horizontal, indent)) in (1..).zip(cells) {
            set(row, CellFormatting { horizontal: Some(*horizontal), indent: Some(*indent), ..Default::default() });
        }
        select(&page, (1, 1), (cells.len() as u32, 1));
        run(&page, command, Value::Null).unwrap();
        (1..=cells.len() as u32).map(|row| format(&page, (row, 1))).map(|now| (now.horizontal.unwrap(), now.indent.unwrap())).collect::<Vec<_>>()
    };
    let (more, less) = ("grid.increase-indent", "grid.decrease-indent");
    let left = |levels: &[u16]| levels.iter().map(|level| (Left, *level)).collect::<Vec<_>>();
    assert_eq!(indents(&left(&[1, 3, 0, 5]), more), left(&[2, 4, 1, 6]));
    assert_eq!(indents(&left(&[1, 3, 5]), less), left(&[0, 2, 4]));
    assert_eq!(indents(&left(&[1, 3, 0, 5]), less), left(&[1, 3, 0, 5]));
    assert_eq!(indents(&[(Left, 3), (Center, 0)], less), [(Left, 3), (Center, 0)]);
    assert_eq!(indents(&[(General, 0), (Center, 0)], more), left(&[1, 1]));
    assert_eq!(indents(&[(Left, 2), (Right, 4)], less), left(&[1, 3]));
    assert_eq!(indents(&[(Right, 1), (Right, 2)], more), [(Right, 2), (Right, 3)]);
    assert_eq!(indents(&[(Distributed, 1), (Distributed, 2)], less), [(Distributed, 0), (Distributed, 1)]);
    assert_eq!(indents(&left(&[250, 1]), more), left(&[250, 2]));
    // One step back undoes all of them.
    page.session.command("edit.undo").unwrap();
    page.settle();
    assert_eq!((format(&page, (1, 1)).indent, format(&page, (2, 1)).indent), (Some(250), Some(1)));

    let decimals = |codes: &[&str], command: &str| {
        for (row, code) in (1..).zip(codes) {
            set(row, CellFormatting { number_format: Some((*code).into()), ..Default::default() });
        }
        select(&page, (1, 1), (codes.len() as u32, 1));
        run(&page, command, Value::Null).unwrap();
        (1..=codes.len() as u32).map(|row| format(&page, (row, 1)).number_format.unwrap()).collect::<Vec<_>>()
    };
    let (more, less) = ("grid.increase-decimal", "grid.decrease-decimal");
    assert_eq!(decimals(&["0.0", "0.000", "0", "#,##0.00", "0.0%"], more), ["0.00"; 5]);
    assert_eq!(decimals(&["0.0%", "#,##0.00"], more), ["0.00%"; 2]);
    assert_eq!(decimals(&["0.00", "@", "d-mmm-yy"], less), ["0.0"; 3]);
    for still in [&["d-mmm-yy", "0.00"][..], &["@", "0.00"], &["0", "0.00"]] {
        assert_eq!(decimals(still, less), still);
    }
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_ellhu__each_bar_hides_and_comes_back_in_this_view_alone() {
    let page = retro();
    let session = page.session;
    let shown = |bar: &str| dna_shell::workbook::bar_shown(session, bar);
    for bar in ["standard", "formatting", "formula-bar", "status-bar"] {
        assert_eq!(shown(bar), Some(true), "{bar}");
        run(&page, "shell.toggle-bar", json!(bar)).unwrap();
        assert_eq!(shown(bar), Some(false), "{bar}");
    }
    run(&page, "shell.toggle-bar", json!("standard")).unwrap();
    assert_eq!((shown("standard"), shown("formatting"), shown("picture")), (Some(true), Some(false), None));
    assert!(run(&page, "shell.toggle-bar", json!("picture")).is_err());
    // Classic keeps its bars, and another view its own.
    session.show(ViewId("classic".into()));
    assert_eq!(shown("formula-bar"), None);
    assert!(run(&page, "shell.toggle-bar", json!("formula-bar")).is_err());
    session.command("studio.new-view").unwrap();
    session.command("studio.try-on").unwrap();
    assert_eq!(session.view(), ViewId("custom.retro-2".into()));
    assert_eq!((shown("formatting"), shown("status-bar")), (Some(true), Some(true)));
}

/// Native-only: mounts the shell on the real workbook service.
#[test]
fn dc_ellhu__a_file_command_works_once_the_program_around_the_window_has_it() {
    let page = retro();
    assert!(run(&page, "file.save", Value::Null).unwrap_err().contains(NOT_IN_THIS_WINDOW));
    let saved = RwSignal::new(0);
    files::serve(page.session, Carrier {
        program: Some(Rc::new(move |command| {
            assert_eq!(command, "file.save");
            saved.update(|count| *count += 1);
            Ok(())
        })),
        read: Rc::new(|_, done| done(Ok(Vec::new()))),
        choose: Rc::new(|| Ok(())),
        download: Rc::new(|_, _| Ok(())),
    });
    assert!(state(&page, "file.save").enabled);
    run(&page, "file.save", Value::Null).unwrap();
    assert_eq!(saved.get_untracked(), 1);
}
