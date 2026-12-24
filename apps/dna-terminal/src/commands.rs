//! What each command does in this window. Its name, its condition and its keys are the installation's: a command that
//! is not here is known all the same, and says that the terminal cannot do it yet.

use crate::clipboard::special;
use crate::window::{TabRun, Window};
use calc_skin::address::address;
use calc_skin::grid::{Area, Direction, Key, Sheet, expand_for_merges};
use calc_skin::{
    BorderSide, BorderStroke, CalculationMode, CellFormatting, ClearWhat, DeleteShift, FillDirection, FindLookIn, FindOptions,
    FindOrder, FindScope, FindWithin, FreezeBand, InsertShift, Interest, LimitedKey, ModelChange, NumberFormatShortcut,
    Operation, PastePart, Provenance, RawValue, RowSort, Selection, SheetBoundary, SourceRef, SpecialCells, Stamp, Target,
    UnderlineStyle, ValueKinds, query,
};
use dna_skin_runtime::client::{Changes, Client, Seam};
use dna_skin_runtime::commands::{About, CommandId, CommandSpec, CommandTable, Keymap, Layer, When};
use dna_skin_runtime::movement::{
    LAST_COLUMN, LAST_ROW, Walk, column_selection_rows, merge_at, next_cell, rectangle, row_selection_columns, shift_corner,
};
use dna_skin_runtime::view::Installed;
use std::collections::BTreeMap;

/// The command that opens the palette.
pub(crate) const PALETTE: &str = "shell.search";

type Run = Box<dyn Fn(&Window) -> Result<(), String>>;
type Done = Result<(), String>;

/// Every command and key of the installation, with what this window does for them.
pub(crate) fn installed(window: &Window, installed: &Installed) -> (CommandTable, Keymap) {
    let (mut commands, mut keymap) = (CommandTable::default(), Keymap::default());
    let mut handlers = handlers();
    for (id, about) in &installed.about {
        let spec = CommandSpec {
            id: CommandId::from(id.as_str()),
            label: about.label.clone().into(),
            enabled: When::parse(&about.enabled_when).expect("an exported condition parses"),
            state: None,
            about: About { args: installed.commands[id].clone(), ..About::default() },
        };
        match handlers.remove(id.as_str()) {
            Some(run) => {
                // Not a clone of the window: the window owns the table.
                let window = window.downgrade();
                commands.register(spec, move |_| window.upgrade().map_or(Ok(()), |window| run(&window)));
            }
            None => commands.declare(spec),
        }
        // The keys of a component, such as an open list, belong to parts of the page that are not here.
        for key in about.chords.iter().filter(|key| key.layer != Layer::Component.key()) {
            let layer = [Layer::Safety, Layer::Editor, Layer::Skin, Layer::View, Layer::Shell]
                .into_iter().find(|layer| layer.key() == key.layer).expect("an exported key has a layer");
            keymap.bind(layer, When::parse(&key.when).expect("an exported condition parses"), &key.chord, CommandId::from(id.as_str()));
        }
    }
    debug_assert!(handlers.is_empty(), "no such command: {:?}", handlers.keys());
    // Terminals keep Ctrl+W for closing a tab of their own more often than Ctrl+Q.
    keymap.bind(Layer::Shell, When::parse("!editing").expect("a condition"), "Ctrl+Q", CommandId::from("file.close"));
    // Without a ribbon the keys to its commands lead to the list of them: F10 and Excel's own "/" of the days of Lotus.
    for chord in ["F10", "/"] {
        keymap.bind(Layer::View, When::parse("mode:ready").expect("a condition"), chord, CommandId::from(PALETTE));
    }
    (commands, keymap)
}

fn handlers() -> BTreeMap<&'static str, Run> {
    let mut all: BTreeMap<&'static str, Run> = BTreeMap::new();
    let mut add = |id: &'static str, run: Run| assert!(all.insert(id, run).is_none(), "{id} twice");
    moving(&mut add);
    editing(&mut add);
    formatting(&mut add);
    workbook(&mut add);
    all
}

fn moving(add: &mut dyn FnMut(&'static str, Run)) {
    use Direction::{Down, Left, Right, Up};
    for (moved, extended, edge, extended_edge, direction) in [
        ("grid.move-up", "grid.extend-up", "grid.data-edge-up", "grid.extend-edge-up", Up),
        ("grid.move-down", "grid.extend-down", "grid.data-edge-down", "grid.extend-edge-down", Down),
        ("grid.move-left", "grid.extend-left", "grid.data-edge-left", "grid.extend-edge-left", Left),
        ("grid.move-right", "grid.extend-right", "grid.data-edge-right", "grid.extend-edge-right", Right),
    ] {
        add(moved, Box::new(move |window| window.navigate(direction, false, false)));
        add(extended, Box::new(move |window| window.navigate(direction, true, false)));
        add(edge, Box::new(move |window| window.navigate(direction, false, true)));
        add(extended_edge, Box::new(move |window| window.navigate(direction, true, true)));
    }
    for (id, boundary, extend) in [
        ("grid.row-start", SheetBoundary::RowStart, false),
        ("grid.sheet-start", SheetBoundary::SheetStart, false),
        ("grid.used-end", SheetBoundary::UsedEnd, false),
        ("grid.extend-to-row-start", SheetBoundary::RowStart, true),
        ("grid.extend-to-sheet-start", SheetBoundary::SheetStart, true),
        ("grid.extend-to-used-end", SheetBoundary::UsedEnd, true),
    ] {
        add(id, Box::new(move |window| {
            let end = window.end_mode();
            let boundary = if end && boundary == SheetBoundary::RowStart { SheetBoundary::UsedEnd } else { boundary };
            let extend = extend || window.peek(Client::extending_selection);
            window.go(if extend { Target::ExtendToBoundary(boundary) } else { Target::Boundary(boundary) }, extend);
            Ok(())
        }));
    }
    for (id, rows, forward, extend) in [
        ("grid.page-down", true, true, false),
        ("grid.page-up", true, false, false),
        ("grid.page-right", false, true, false),
        ("grid.page-left", false, false, false),
        ("grid.extend-page-down", true, true, true),
        ("grid.extend-page-up", true, false, true),
        ("grid.extend-page-right", false, true, true),
        ("grid.extend-page-left", false, false, true),
    ] {
        add(id, Box::new(move |window| window.page(rows, forward, extend)));
    }
    for (id, walk) in [
        ("grid.walk-down", Walk::Down),
        ("grid.walk-up", Walk::Up),
        ("grid.walk-right", Walk::Right),
        ("grid.walk-left", Walk::Left),
    ] {
        add(id, Box::new(move |window| window.walk(walk)));
    }
    add("grid.select-rows", Box::new(|window| window.select_bands(true)));
    add("grid.select-columns", Box::new(|window| window.select_bands(false)));
    add("grid.select-active-cell", Box::new(|window| {
        window.select_whole(window.active().ok_or(NO_CELL)?);
        Ok(())
    }));
    add("grid.extend-selection", Box::new(|window| told(window.update(Client::toggle_extend_selection))));
    add("grid.end-mode", Box::new(|window| told(window.update(Client::toggle_end_mode))));
    add("grid.reveal-active", Box::new(|window| told(window.show_active())));
    for (id, forward) in [("grid.next-area", true), ("grid.previous-area", false)] {
        add(id, Box::new(move |window| {
            let Some(mut selection) = window.selection() else { return Ok(()) };
            let (areas, Some(active)) = (window.areas(), selection.active) else { return Ok(()) };
            let Some(current) = areas.iter().position(|area| holds(area, active)).filter(|_| areas.len() > 1) else { return Ok(()) };
            let on = if forward { 1 } else { areas.len() - 1 };
            selection.active = Some(areas[(current + on) % areas.len()].0);
            told(window.update(|client| client.select(selection)))
        }));
    }
    add("grid.cycle-corner", Box::new(|window| {
        let (areas, active) = (window.areas(), window.active().ok_or(NO_CELL)?);
        let [Area(first, last)] = areas[..] else { return Err("Select one range of cells first.".into()) };
        let corners = [first, Key(first.0, first.1, first.2, last.3), last, Key(first.0, first.1, last.2, first.3)];
        let at = corners.iter().position(|corner| *corner == active).unwrap_or(3);
        let next = corners.into_iter().cycle().skip(at + 1).take(4).find(|corner| *corner != active);
        told(window.select(next.unwrap_or(active), areas))
    }));
    const ALL: ValueKinds = ValueKinds { numbers: true, text: true, logicals: true, errors: true };
    for (id, kind) in [
        ("grid.select-all", SpecialCells::CurrentRegionOrSheet),
        ("grid.select-current-region", SpecialCells::CurrentRegion),
        ("grid.select-visible", SpecialCells::VisibleCellsOnly),
        ("grid.select-formulas", SpecialCells::Formulas(ALL)),
        ("grid.select-constants", SpecialCells::Constants(ALL)),
        ("grid.select-notes", SpecialCells::Notes),
        ("grid.select-direct-precedents", SpecialCells::Precedents { all_levels: false }),
        ("grid.select-all-precedents", SpecialCells::Precedents { all_levels: true }),
        ("grid.select-direct-dependents", SpecialCells::Dependents { all_levels: false }),
        ("grid.select-all-dependents", SpecialCells::Dependents { all_levels: true }),
    ] {
        add(id, Box::new(move |window| {
            let active = window.active().ok_or(NO_CELL)?;
            window.ask(query::SpecialCellsOf { areas: window.areas(), active, kind }, |window, found| {
                window.select(found.body.active, found.body.areas);
            });
            Ok(())
        }));
    }
    add("sheet.next", Box::new(|window| window.step_sheet(true)));
    add("sheet.previous", Box::new(|window| window.step_sheet(false)));
    add("classic.go-to", Box::new(|window| {
        window.ask_line("Go to", String::new(), |window, address| {
            if !address.trim().is_empty() {
                window.update(|client| {
                    client.go_to_typed(address);
                    Changes::default()
                });
            }
            Ok(())
        });
        Ok(())
    }));
    add("classic.find", Box::new(|window| {
        let last = window.view(|view| view.find.clone()).unwrap_or_default();
        window.ask_line("Find", last, |window, text| {
            window.view(|view| view.find = Some(text).filter(|text| !text.is_empty()));
            window.find_next()
        });
        Ok(())
    }));
    add("classic.find-next", Box::new(Window::find_next));
}

fn editing(add: &mut dyn FnMut(&'static str, Run)) {
    add("edit.undo", Box::new(|window| told(window.operate(Operation::Undo))));
    add("edit.redo", Box::new(|window| told(window.operate(Operation::Redo))));
    add("edit.cancel", Box::new(|window| {
        if !window.mode().editing() && window.peek(|client| client.copy_mark().is_some()) {
            window.forget_copy();
        }
        told(window.update(Client::cancel))
    }));
    add("edit.commit", Box::new(|window| window.walk(Walk::Down)));
    add("edit.apply-review", Box::new(|window| told(window.update(Client::apply_review))));
    add("grid.edit-cell", Box::new(|window| told(window.begin(None))));
    add("grid.clear-and-edit", Box::new(|window| told(window.begin(Some(String::new())))));
    add("grid.commit-selection", Box::new(|window| told(window.update(Client::commit_edit_selection))));
    add("grid.commit-legacy-array", Box::new(|window| told(window.update(Client::commit_legacy_array))));
    add("grid.toggle-point-mode", Box::new(|window| told(window.update(Client::toggle_point_mode))));
    add("grid.toggle-overtype", Box::new(|window| told(window.update(Client::toggle_overtype))));
    add("grid.insert-line-break", Box::new(|window| told(window.line_break())));
    add("grid.delete-line-end", Box::new(|window| told(window.delete_to_line_end())));
    add("grid.anchor-reference", Box::new(|window| told(window.cycle_reference())));
    add("grid.copy-formula-above", Box::new(|window| window.copy_from_above(false)));
    add("grid.copy-value-above", Box::new(|window| window.copy_from_above(true)));
    add("grid.clear-contents", Box::new(|window| {
        window.submit("Clear Contents", vec![ModelChange::ClearContents { areas: window.some_areas()? }])
    }));
    for (id, label, what) in [
        ("grid.clear-all", "Clear All", ClearWhat::All),
        ("grid.clear-formats", "Clear Formats", ClearWhat::Formats),
    ] {
        add(id, Box::new(move |window| window.submit(label, vec![ModelChange::Clear { areas: window.some_areas()?, what }])));
    }
    for (id, label, direction) in [
        ("grid.fill-down", "Fill Down", FillDirection::Down),
        ("grid.fill-right", "Fill Right", FillDirection::Right),
        ("grid.fill-up", "Fill Up", FillDirection::Up),
        ("grid.fill-left", "Fill Left", FillDirection::Left),
    ] {
        add(id, Box::new(move |window| window.submit(label, vec![ModelChange::FillRange { selected: window.one_area()?, direction }])));
    }
    add("grid.flash-fill", Box::new(|window| {
        let batch = window.batch("Flash Fill", vec![ModelChange::FlashFill { selected: window.one_area()? }])?;
        told(window.update(|client| client.submit_for_review(batch)))
    }));
    for (id, function) in [
        ("grid.auto-sum", "SUM"),
        ("grid.auto-average", "AVERAGE"),
        ("grid.auto-count", "COUNT"),
        ("grid.auto-max", "MAX"),
        ("grid.auto-min", "MIN"),
    ] {
        add(id, Box::new(move |window| window.total(function)));
    }
    add("classic.copy-cells", Box::new(Window::copy));
    add("classic.cut-cells", Box::new(Window::cut));
    for (id, label, part, transpose) in [
        ("classic.paste-all", "Paste", PastePart::All, false),
        ("classic.paste-values", "Paste Values", PastePart::Values, false),
        ("classic.paste-formulas", "Paste Formulas", PastePart::Formulas, false),
        ("classic.paste-formatting", "Paste Formatting", PastePart::Formats, false),
        ("classic.paste-transpose", "Paste Transpose", PastePart::All, true),
    ] {
        add(id, Box::new(move |window| {
            if window.paste_cells(label, special(part, transpose))? { Ok(()) } else { Err("Copy worksheet cells before pasting.".into()) }
        }));
    }
    add("classic.paste-special", Box::new(|window| {
        const CHOICES: [(&str, PastePart, bool); 6] = [
            ("All", PastePart::All, false),
            ("Values", PastePart::Values, false),
            ("Formulas", PastePart::Formulas, false),
            ("Number formats and values", PastePart::ValuesAndNumberFormats, false),
            ("Look: the formats only", PastePart::Formats, false),
            ("Transpose", PastePart::All, true),
        ];
        window.ask_choice("Paste Special", &CHOICES.map(|(label, ..)| label), 1, |window, chosen| {
            let (_, part, transpose) = CHOICES[chosen];
            if window.paste_cells("Paste Special", special(part, transpose))? { Ok(()) } else { Err("Copy worksheet cells before pasting.".into()) }
        });
        Ok(())
    }));
}

fn formatting(add: &mut dyn FnMut(&'static str, Run)) {
    for (id, label, code, number_shortcut) in [
        ("grid.format-general", "Apply General Format", "General", None),
        ("grid.format-number", "Apply Number Format", "#,##0.00", None),
        ("grid.format-percentage", "Apply Percentage Format", "0%", None),
        ("grid.format-scientific", "Apply Scientific Format", "0.00E+00", None),
        ("grid.format-currency", "Apply Currency Format", "$#,##0.00_);($#,##0.00)", Some(NumberFormatShortcut::Currency)),
        ("grid.format-date", "Apply Date Format", "d-mmm-yy", Some(NumberFormatShortcut::Date)),
        ("grid.format-time", "Apply Time Format", "h:mm AM/PM", Some(NumberFormatShortcut::Time)),
    ] {
        add(id, Box::new(move |window| {
            window.format(label, CellFormatting { number_format: Some(code.into()), number_shortcut, ..Default::default() })
        }));
    }
    type Toggle = fn(&CellFormatting) -> Option<CellFormatting>;
    let toggles: [(&'static str, &'static str, Toggle); 5] = [
        ("grid.bold", "Bold", |now| Some(CellFormatting { bold: Some(!now.bold?), ..Default::default() })),
        ("grid.italic", "Italic", |now| Some(CellFormatting { italic: Some(!now.italic?), ..Default::default() })),
        ("grid.underline", "Underline", |now| {
            let line = if now.underline? == UnderlineStyle::None { UnderlineStyle::Single } else { UnderlineStyle::None };
            Some(CellFormatting { underline: Some(line), ..Default::default() })
        }),
        ("grid.strikethrough", "Strikethrough", |now| {
            Some(CellFormatting { strikethrough: Some(!now.strikethrough?), ..Default::default() })
        }),
        ("grid.wrap-text", "Wrap Text", |now| Some(CellFormatting { wrap: Some(!now.wrap?), ..Default::default() })),
    ];
    for (id, label, toggle) in toggles {
        add(id, Box::new(move |window| {
            let (areas, active) = (window.some_areas()?, window.active().ok_or(NO_CELL)?);
            window.ask(query::CellFormatFor { areas, active }, move |window, answer| {
                // Where the cells differ, all of them get the opposite of the active one, as in Excel.
                let facts = answer.body;
                let next = toggle(&facts.common).or_else(|| facts.active_format.as_deref().and_then(toggle));
                if let Some(Err(reason)) = next.map(|format| window.format(label, format)) {
                    window.say(reason);
                }
            });
            Ok(())
        }));
    }
    type Border = fn(Area) -> ModelChange;
    let borders: [(&'static str, &'static str, Border); 8] = [
        ("grid.all-borders", "All Borders", |selected| ModelChange::SetAllBorders { selected }),
        ("grid.outline-border", "Outline Border", |selected| ModelChange::SetOutlineBorder { selected }),
        ("grid.no-border", "No Border", |selected| ModelChange::ClearBorders { selected }),
        ("grid.top-border", "Top Border", |selected| ModelChange::SetSideBorder { selected, side: BorderSide::Top }),
        ("grid.bottom-border", "Bottom Border", |selected| ModelChange::SetSideBorder { selected, side: BorderSide::Bottom }),
        ("grid.left-border", "Left Border", |selected| ModelChange::SetSideBorder { selected, side: BorderSide::Left }),
        ("grid.right-border", "Right Border", |selected| ModelChange::SetSideBorder { selected, side: BorderSide::Right }),
        ("grid.top-double-bottom-border", "Top and Double Bottom Border", |selected| {
            ModelChange::SetHorizontalBorders { selected, top: true, bottom: BorderStroke::Double }
        }),
    ];
    for (id, label, border) in borders {
        add(id, Box::new(move |window| window.submit(label, vec![border(window.one_area()?)])));
    }
    for (id, label, rows, hidden) in [
        ("grid.hide-rows", "Hide Rows", true, true),
        ("grid.unhide-rows", "Unhide Rows", true, false),
        ("grid.hide-columns", "Hide Columns", false, true),
        ("grid.unhide-columns", "Unhide Columns", false, false),
    ] {
        add(id, Box::new(move |window| {
            let sheet = window.active_sheet().ok_or(NO_CELL)?;
            let bands = window.bands(rows)?;
            window.submit(label, vec![if rows {
                ModelChange::SetRowsHidden { sheet, bands, hidden }
            } else {
                ModelChange::SetColumnsHidden { sheet, bands, hidden }
            }])
        }));
    }
    add("classic.column-width", Box::new(|window| {
        let (layout, at) = (window.layout().ok_or(LOADING)?, window.active().ok_or(NO_CELL)?);
        window.ask_line("Column width in characters", layout.width(at.3).saturating_sub(1).to_string(), |window, text| {
            let size: f64 = text.trim().parse().ok().filter(|size| (0. ..=255.).contains(size)).ok_or("A width is a number from 0 to 255.")?;
            let (sheet, bands) = (window.active_sheet().ok_or(NO_CELL)?, window.bands(false)?);
            window.submit("Column Width", vec![ModelChange::SetAxisSize { sheet, rows: false, bands, size }])
        });
        Ok(())
    }));
    for (id, band) in [
        ("grid.freeze-panes", None),
        ("grid.freeze-top-row", Some(FreezeBand::TopRow)),
        ("grid.freeze-first-column", Some(FreezeBand::FirstColumn)),
    ] {
        add(id, Box::new(move |window| {
            let (at, stamp) = window.here()?;
            let off_origin = window.layout().ok_or(LOADING)?.first != (1, 1);
            let workbook = stamp.workbook;
            told(window.operate(match band {
                Some(band) => Operation::FreezeLeadingBand { workbook, at, band, off_origin },
                None => Operation::ToggleFreezePanes { workbook, at, off_origin },
            }))
        }));
    }
    add("grid.toggle-formulas", Box::new(|window| {
        let (at, stamp) = window.here()?;
        told(window.operate(Operation::ToggleFormulas { workbook: stamp.workbook, sheet: Sheet(at.0, at.1) }))
    }));
    add("grid.toggle-filter", Box::new(|window| {
        window.submit("Toggle Filter", vec![ModelChange::ToggleAutoFilter { selected: window.one_area()? }])
    }));
}

fn workbook(add: &mut dyn FnMut(&'static str, Run)) {
    add("calc.calculate", Box::new(|window| told(window.operate(Operation::Calculate { scope: SourceRef::Workbook }))));
    add("calc.calculate-sheet", Box::new(|window| {
        let scope = SourceRef::Sheet(window.active_sheet().ok_or(NO_CELL)?);
        told(window.operate(Operation::Calculate { scope }))
    }));
    add("calc.calculate-full", Box::new(|window| told(window.operate(Operation::CalculateFull))));
    add("calc.calculate-rebuild", Box::new(|window| told(window.operate(Operation::CalculateRebuild))));
    for (id, mode) in [
        ("calc.automatic", CalculationMode::Automatic),
        ("calc.partial", CalculationMode::ExceptTables),
        ("calc.manual", CalculationMode::Manual),
    ] {
        add(id, Box::new(move |window| told(window.operate(Operation::SetCalculation(mode)))));
    }
    add("grid.insert-worksheet", Box::new(|window| {
        window.submit("Insert Worksheet", vec![ModelChange::InsertWorksheetBefore { before: window.active_sheet().ok_or(NO_CELL)? }])
    }));
    add("grid.new-worksheet", Box::new(|window| {
        window.submit("Insert Worksheet", vec![ModelChange::InsertWorksheetAfter { after: window.active_sheet().ok_or(NO_CELL)? }])
    }));
    add("sheet.rename", Box::new(|window| {
        let sheet = window.active_sheet().ok_or(NO_CELL)?;
        let name = window.summary().and_then(|book| book.sheets.into_iter().find(|each| each.sheet == sheet)).map(|each| each.name);
        window.ask_line("Rename sheet to", name.unwrap_or_default(), move |window, name| {
            window.submit("Rename Sheet", vec![ModelChange::RenameSheet { sheet, name }])
        });
        Ok(())
    }));
    add("classic.delete-sheet", Box::new(|window| {
        let sheet = window.active_sheet().ok_or(NO_CELL)?;
        window.ask_choice("Delete this sheet and its cells?", &["Cancel", "Delete"], 0, move |window, chosen| {
            if chosen == 1 { window.submit("Delete Sheet", vec![ModelChange::DeleteSheet { sheet, confirmed: true }]) } else { Ok(()) }
        });
        Ok(())
    }));
    for (id, shift) in [("classic.insert-rows", InsertShift::EntireRow), ("classic.insert-columns", InsertShift::EntireColumn)] {
        add(id, Box::new(move |window| window.submit("Insert", vec![ModelChange::InsertCells { selected: window.one_area()?, shift }])));
    }
    for (id, shift) in [("classic.delete-rows", DeleteShift::EntireRow), ("classic.delete-columns", DeleteShift::EntireColumn)] {
        add(id, Box::new(move |window| window.submit("Delete", vec![ModelChange::DeleteCells { selected: window.one_area()?, shift }])));
    }
    add("classic.insert", Box::new(|window| {
        const SHIFTS: [InsertShift; 4] = [InsertShift::Right, InsertShift::Down, InsertShift::EntireRow, InsertShift::EntireColumn];
        window.shift_cells("Insert", ["Shift cells right", "Shift cells down", "Entire row", "Entire column"], |selected, chosen| {
            ModelChange::InsertCells { selected, shift: SHIFTS[chosen] }
        })
    }));
    add("classic.delete", Box::new(|window| {
        const SHIFTS: [DeleteShift; 4] = [DeleteShift::Left, DeleteShift::Up, DeleteShift::EntireRow, DeleteShift::EntireColumn];
        window.shift_cells("Delete", ["Shift cells left", "Shift cells up", "Entire row", "Entire column"], |selected, chosen| {
            ModelChange::DeleteCells { selected, shift: SHIFTS[chosen] }
        })
    }));
    for (id, label, descending) in [("classic.sort-ascending", "Sort Ascending", false), ("classic.sort-descending", "Sort Descending", true)] {
        add(id, Box::new(move |window| window.sort(label, descending)));
    }
    add(PALETTE, Box::new(|window| told(window.open(crate::ask::Ask::Palette { text: String::new(), selected: 0 }))));
    add("shell.help", Box::new(|window| told(window.open(crate::ask::Ask::Help { from: 0 }))));
    add("file.save", Box::new(|window| match window.host(|host| host.location()) {
        Some(path) => window.save_to(&path),
        None => window.command_result("file.save-as"),
    }));
    add("file.save-as", Box::new(|window| {
        let now = window.host(|host| host.location()).or_else(|| window.view(|view| view.offered_path.clone()));
        let offered = now.or_else(|| window.summary().map(|book| format!("{}.xlsx", book.name.trim_end_matches(".xlsx"))));
        window.ask_line("Save as", offered.unwrap_or_default(), Window::save_as);
        Ok(())
    }));
    add("file.open", Box::new(|window| told(window.leaving(|window| {
        window.ask_line("Open file", String::new(), |window, path| window.open_file(path.trim()));
    }))));
    add("file.new", Box::new(|window| told(window.leaving(|window| {
        let after = window.clone();
        window.update(|client| {
            client.blank_workbook(move |result| match result {
                Ok((name, bytes)) => {
                    after.view(|view| view.offered_path = None);
                    after.update(|client| client.open(name, bytes));
                }
                Err(reason) => after.refuse(reason),
            });
            Changes::default()
        });
    }))));
    add("file.close", Box::new(|window| told(window.leaving(|window| window.view(|view| view.quit = true)))));
}

const NO_CELL: &str = "No worksheet cell is selected.";
const LOADING: &str = "The worksheet is still loading.";

/// A command that has nothing to refuse.
#[allow(clippy::unnecessary_wraps, reason = "it ends the many commands that only do something")]
fn told((): ()) -> Done {
    Ok(())
}

fn holds(area: &Area, at: Key) -> bool {
    (area.0.2..=area.1.2).contains(&at.2) && (area.0.3..=area.1.3).contains(&at.3)
}

impl Window {
    fn command_result(&self, id: &str) -> Done {
        self.command(id);
        Ok(())
    }

    fn here(&self) -> Result<(Key, Stamp), String> {
        Ok((self.active().ok_or(NO_CELL)?, self.stamp().ok_or("The workbook is unavailable.")?))
    }

    fn some_areas(&self) -> Result<Vec<Area>, String> {
        Some(self.areas()).filter(|areas| !areas.is_empty()).ok_or_else(|| "Select worksheet cells first.".into())
    }

    fn one_area(&self) -> Result<Area, String> {
        match self.areas()[..] {
            [area] => Ok(area),
            _ => Err("Select one range of cells first.".into()),
        }
    }

    /// The rows, or columns, that the selection covers.
    fn bands(&self, rows: bool) -> Result<Vec<(u32, u32)>, String> {
        Ok(self.some_areas()?.iter().map(|area| if rows { (area.0.2, area.1.2) } else { (area.0.3, area.1.3) }).collect())
    }

    fn format(&self, label: &str, format: CellFormatting) -> Done {
        self.submit(label, vec![ModelChange::FormatCells { areas: self.some_areas()?, format: Box::new(format) }])
    }

    fn end_mode(&self) -> bool {
        let end = self.peek(Client::end_mode);
        if end {
            self.update(Client::consume_end_mode);
        }
        end
    }

    /// Selects the cell `at`, or the merged cells it is in.
    pub(crate) fn select_whole(&self, at: Key) {
        let merged = self.layout().and_then(|layout| merge_at(&layout.merges, at));
        self.select(merged.map_or(at, |area| area.0), vec![merged.unwrap_or(Area(at, at))]);
    }

    /// Selects from `anchor` to `to`, with the whole of every merged cell on the way.
    pub(crate) fn select_to(&self, anchor: Key, to: Key) {
        let mut area = rectangle(anchor, to);
        if let (Some(target), Some(layout)) = (area.area(), self.layout()) {
            area = Area::of(expand_for_merges(target, layout.merges.iter().filter_map(|merge| merge.area())));
        }
        self.follow_corner();
        self.select(anchor, vec![area]);
    }

    fn go(&self, target: Target, extend: bool) {
        if extend {
            self.follow_corner();
        }
        self.update(|client| {
            client.navigate(target);
            Changes::default()
        });
    }

    /// Whether the sheet's protection limits which cells can be selected: then the workbook says where a key leads.
    fn limited(&self) -> bool {
        let sheet = self.active_sheet();
        self.summary().is_some_and(|book| book.sheets.iter().any(|each| {
            Some(each.sheet) == sheet && each.protection.as_ref()
                .is_some_and(|protection| !protection.allowed.select_locked || !protection.allowed.select_unlocked)
        }))
    }

    fn navigate(&self, direction: Direction, extend: bool, edge: bool) -> Done {
        let anchor = self.active().ok_or(NO_CELL)?;
        let edge = self.end_mode() || edge;
        let extend = extend || self.peek(Client::extending_selection);
        if edge {
            self.go(Target::DataEdge { direction, extend }, extend);
        } else if extend {
            let layout = self.layout().ok_or(LOADING)?;
            let to = match self.areas()[..] {
                [selected] => shift_corner(selected, anchor, direction, &layout.metrics, &layout.merges),
                _ => next_cell(anchor, direction, &layout.metrics, &layout.merges),
            };
            self.select_to(anchor, to);
        } else {
            self.move_by(direction);
        }
        Ok(())
    }

    pub(crate) fn move_by(&self, direction: Direction) {
        let (Some(at), Some(layout)) = (self.active(), self.layout()) else { return };
        if self.limited() {
            return self.go(Target::LimitedKey(match direction {
                Direction::Up => LimitedKey::Up,
                Direction::Down => LimitedKey::Down,
                Direction::Left => LimitedKey::Left,
                Direction::Right => LimitedKey::Right,
            }), false);
        }
        self.select_whole(next_cell(at, direction, &layout.metrics, &layout.merges));
    }

    /// Enter and Tab: they end an entry, and move inside a selection of several cells.
    fn walk(&self, walk: Walk) -> Done {
        if self.mode().editing() {
            let before = self.selection();
            let window = self.clone();
            self.commit_then(move |_| {
                let same = |now: Selection, before: Selection| (now.target, now.active) == (before.target, before.active);
                if window.selection().zip(before).is_some_and(|(now, before)| same(now, before)) {
                    window.walk_on(walk);
                }
            });
            return Ok(());
        }
        if self.peek(|client| matches!(client.seam(), Seam::Review(_))) {
            self.update(Client::apply_review);
        } else if matches!(walk, Walk::Down) && self.end_mode() {
            self.go(Target::Boundary(SheetBoundary::RowEnd), false);
        } else if !matches!(walk, Walk::Down) || !self.paste_once()? {
            self.walk_on(walk);
        }
        Ok(())
    }

    fn walk_on(&self, walk: Walk) {
        let (Some(mut selection), Some(layout)) = (self.selection(), self.layout()) else { return };
        if walk.in_selection(&mut selection, &layout.merges) {
            return self.update(|client| client.select(selection));
        }
        if self.limited() {
            return self.go(Target::LimitedKey(match walk {
                Walk::Down => LimitedKey::Enter,
                Walk::Up => LimitedKey::BackEnter,
                Walk::Right => LimitedKey::Tab,
                Walk::Left => LimitedKey::BackTab,
            }), false);
        }
        let Some(at) = selection.active else { return };
        let start_column = self.view(|view| view.tab_run).map_or(at.3, |run| run.start_column);
        let across = matches!(walk, Walk::Right | Walk::Left);
        let from = if across { at } else { Key(at.0, at.1, at.2, start_column) };
        self.select_whole(next_cell(from, walk.direction(), &layout.metrics, &layout.merges));
        let run = self.active().filter(|_| across).map(|current| TabRun { current, start_column });
        self.view(|view| view.tab_run = run);
    }

    fn page(&self, rows: bool, forward: bool, extend: bool) -> Done {
        let (layout, at) = (self.layout().ok_or(LOADING)?, self.active().ok_or(NO_CELL)?);
        let extend = extend || self.peek(Client::extending_selection);
        let (first, steps) = layout.page(rows, forward);
        self.scroll_to(if rows { (first, layout.first.1) } else { (layout.first.0, first) });
        let mut to = match self.areas()[..] {
            [selected] if extend => selected.opposite(at),
            _ => at,
        };
        if rows {
            to.2 = layout.along(true, to.2, forward, steps);
        } else {
            to.3 = layout.along(false, to.3, forward, steps);
        }
        if extend { self.select_to(at, to) } else { self.select_whole(to) }
        Ok(())
    }

    fn select_bands(&self, rows: bool) -> Done {
        let (geometry, active) = (self.geometry().ok_or(LOADING)?, self.active().ok_or(NO_CELL)?);
        let mut areas = self.some_areas()?;
        for area in &mut areas {
            if rows {
                (area.0.3, area.1.3) = row_selection_columns(*area, &geometry);
            } else {
                (area.0.2, area.1.2) = column_selection_rows(*area, &geometry);
            }
        }
        let active = if holds(&areas[0], active) || areas.len() > 1 { active } else { areas[0].0 };
        self.select(active, areas);
        Ok(())
    }

    fn step_sheet(&self, forward: bool) -> Done {
        let book = self.summary().ok_or("The workbook is unavailable.")?;
        let now = self.active_sheet().ok_or("Select a sheet.")?;
        let sheets: Vec<Sheet> = book.sheets.iter().filter(|sheet| (sheet.visible && sheet.worksheet) || sheet.sheet == now)
            .map(|sheet| sheet.sheet).collect();
        let at = sheets.iter().position(|sheet| *sheet == now).ok_or("Select a sheet.")?;
        let next = if forward { sheets.get(at + 1) } else { at.checked_sub(1).map(|at| &sheets[at]) };
        if let Some(next) = next {
            self.go(Target::Sheet(*next), false);
        }
        Ok(())
    }

    pub(crate) fn go_to_sheet(&self, sheet: Sheet) {
        self.go(Target::Sheet(sheet), false);
    }

    fn find_next(&self) -> Done {
        let Some(text) = self.view(|view| view.find.clone()) else { return self.command_result("classic.find") };
        let active = self.active().ok_or(NO_CELL)?;
        let areas = self.areas().into_iter().filter(|area| area.0 != area.1).collect();
        let options = FindOptions {
            text: text.clone(),
            within: FindWithin::Sheet,
            order: FindOrder::ByRows,
            look_in: FindLookIn::Formulas,
            match_case: false,
            entire_cell: false,
        };
        let scope = FindScope { sheet: Sheet(active.0, active.1), areas };
        self.ask(query::FindNext { scope, options, active }, move |window, step| match step.body.next {
            Some(at) => {
                window.select(at, if window.areas().iter().any(|area| area.0 != area.1) { window.areas() } else { vec![Area(at, at)] });
            }
            None => window.say(format!("\"{text}\" is not on this sheet.")),
        });
        Ok(())
    }

    fn copy_from_above(&self, value: bool) -> Done {
        let at = self.active().ok_or(NO_CELL)?;
        if at.2 == 1 {
            return Ok(());
        }
        let above = Key(at.0, at.1, at.2 - 1, at.3);
        let current = self.entry().unwrap_or_default();
        let write = move |window: &Self, text: String, value: Option<RawValue>| {
            window.update(|client| client.copy_into_edit(at, text, value, &current));
            let end = window.draft().map_or(0, |draft| crate::entry::units(&draft));
            window.view(|view| view.caret = end);
        };
        if value {
            self.ask(query::Cells { interest: Interest::Area(Area(above, above)) }, move |window, answer| {
                let Some(cell) = answer.body.cells.into_iter().find(|cell| cell.at == above) else { return };
                match cell.shown.provenance {
                    Provenance::Literal | Provenance::Calculated { .. } if cell.shown.value != RawValue::Blank => {
                        write(window, cell.shown.value.display(), Some(cell.shown.value));
                    }
                    Provenance::Empty | Provenance::Literal | Provenance::Calculated { .. } => {}
                    _ => window.say("Calculate the cell above before copying its value."),
                }
            });
        } else {
            self.ask(query::Formula { at: above }, move |window, answer| {
                if !answer.body.input.is_empty() {
                    write(window, answer.body.input, None);
                }
            });
        }
        Ok(())
    }

    /// AutoSum on one cell: a total of the numbers above it, or else of those to its left, to look at and enter.
    fn total(&self, function: &'static str) -> Done {
        const FARTHEST: u32 = 512;
        let at = self.active().ok_or(NO_CELL)?;
        if self.areas().iter().any(|area| area.0 != area.1) {
            return Err("AutoSum in the terminal takes one cell: select the one for the total.".into());
        }
        let back = move |vertical: bool, by: u32| if vertical { Key(at.0, at.1, at.2 - by, at.3) } else { Key(at.0, at.1, at.2, at.3 - by) };
        let (above, left) = ((at.2 - 1).min(FARTHEST), (at.3 - 1).min(FARTHEST));
        let areas: Vec<Area> = [(true, above), (false, left)].into_iter().filter(|(_, most)| *most > 0)
            .map(|(vertical, most)| Area(back(vertical, most), back(vertical, 1))).collect();
        if areas.is_empty() {
            self.begin(Some(format!("={function}()")));
            return Ok(());
        }
        self.ask(query::Cells { interest: Interest::Areas(areas) }, move |window, answer| {
            let number = |key: Key| answer.body.cells.iter().any(|cell| {
                cell.at == key && matches!(cell.shown.value, RawValue::Number { .. })
                    && matches!(cell.shown.provenance, Provenance::Literal | Provenance::Calculated { .. })
            });
            let run = |vertical: bool, most: u32| (1..=most).take_while(|by| number(back(vertical, *by))).last();
            let range = run(true, above).map(|count| (true, count)).or_else(|| run(false, left).map(|count| (false, count)));
            let range = range.map_or_else(String::new, |(vertical, count)| {
                let (first, last) = (back(vertical, count), back(vertical, 1));
                format!("{}:{}", address(first.2, first.3), address(last.2, last.3))
            });
            window.begin(Some(format!("={function}({range})")));
        });
        Ok(())
    }

    /// Insert and Delete ask which way the cells shift, except for whole rows and columns.
    fn shift_cells(&self, label: &'static str, choices: [&str; 4], change: impl Fn(Area, usize) -> ModelChange + 'static) -> Done {
        let selected = self.one_area()?;
        let whole = if (selected.0.3, selected.1.3) == (1, LAST_COLUMN) {
            Some(2)
        } else if (selected.0.2, selected.1.2) == (1, LAST_ROW) {
            Some(3)
        } else {
            None
        };
        if let Some(whole) = whole {
            return self.submit(label, vec![change(selected, whole)]);
        }
        self.ask_choice(label, &choices, 1, move |window, chosen| window.submit(label, vec![change(selected, chosen)]));
        Ok(())
    }

    /// Sorts the block around the active cell by its column. The workbook finds the block.
    fn sort(&self, label: &'static str, descending: bool) -> Done {
        let active = self.active().ok_or(NO_CELL)?;
        let areas = self.areas();
        let by = move |window: &Self, selected: Area, header: bool| {
            let keys = vec![RowSort { column: active.3 - selected.0.3, descending }];
            window.submit(label, vec![ModelChange::SortRows { selected, keys, header, case_sensitive: false, orders: Vec::new() }])
        };
        let ask = move |window: &Self, selected: Area| {
            window.ask_choice("Does the first row hold headings?", &["Yes", "No"], 0, move |window, chosen| by(window, selected, chosen == 0));
        };
        if let [selected] = areas[..] && selected.0 != selected.1 {
            ask(self, selected);
        } else {
            self.ask(query::SpecialCellsOf { areas, active, kind: SpecialCells::CurrentRegion }, move |window, found| {
                if let [selected] = found.body.areas[..] {
                    window.select(active, vec![selected]);
                    ask(window, selected);
                }
            });
        }
        Ok(())
    }

    // Files

    fn save_as(&self, path: String) -> Done {
        let mut path = path.trim().to_owned();
        if path.is_empty() {
            return Ok(());
        }
        if !path.rsplit(['/', '\\']).next().is_some_and(|name| name.contains('.')) {
            path.push_str(".xlsx");
        }
        let its_own = self.host(|host| host.location()).as_deref() == Some(path.as_str());
        if its_own || !self.host(|host| host.exists(&path)) {
            return self.save_to(&path);
        }
        self.ask_choice(&format!("{path} exists. Replace it?"), &["Cancel", "Replace"], 0, move |window, chosen| {
            if chosen == 1 { window.save_to(&path) } else { Ok(()) }
        });
        Ok(())
    }

    fn save_to(&self, path: &str) -> Done {
        if self.host(|host| host.save(path))? {
            let place = self.host(|host| host.location()).unwrap_or_else(|| path.to_owned());
            self.tick(std::time::Duration::ZERO);
            self.say(format!("Saved {place}"));
        }
        Ok(())
    }

    /// Opens the file at `path` in place of the workbook on show.
    pub fn open_file(&self, path: &str) -> Result<(), String> {
        let (name, bytes) = self.host(|host| host.read(path))?;
        self.open_bytes(path.to_owned(), name, bytes, None);
        Ok(())
    }

    fn open_bytes(&self, path: String, name: String, bytes: Vec<u8>, password: Option<String>) {
        let (window, place) = (self.clone(), path.clone());
        let before = self.stamp().map(|stamp| stamp.workbook);
        self.update(|client| client.open_with(name, bytes, password, move |name, bytes| {
            let then = move |window: &Self, password: String| {
                window.open_bytes(place.clone(), name.clone(), bytes.clone(), Some(password));
                Ok(())
            };
            window.ask_line("Password", String::new(), then);
            window.view(|view| if let Some(crate::ask::Ask::Line { secret, .. }) = &mut view.ask { *secret = true });
        }));
        if self.stamp().map(|stamp| stamp.workbook) != before {
            self.view(|view| {
                view.scroll.clear();
                view.offered_path = None;
            });
            self.host(|host| host.opened(&path));
            self.tick(std::time::Duration::ZERO);
            self.show_active();
        }
    }

    /// The name a new workbook is offered to be saved under.
    pub fn offer_path(&self, path: &str) {
        self.view(|view| view.offered_path = Some(path.to_owned()));
        self.say(format!("New file {path}"));
    }

    /// Does `then` once the workbook on show may go: at once when nothing changed, or when the person says so.
    fn leaving(&self, then: impl Fn(&Self) + 'static) {
        if !self.summary().is_some_and(|book| book.edited || book.layout_edited) {
            return then(self);
        }
        self.ask_choice("Save the changes to this workbook?", &["Save", "Don't save", "Cancel"], 0, move |window, chosen| {
            match (chosen, window.host(|host| host.location())) {
                (0, Some(path)) => {
                    window.save_to(&path)?;
                    then(window);
                    Ok(())
                }
                (0, None) => window.command_result("file.save-as"),
                (1, _) => {
                    then(window);
                    Ok(())
                }
                _ => Ok(()),
            }
        });
    }
}
