//! What each command does in this window. One that is an edit of the selection does what `dna_skin_runtime::edits` says;
//! the others are here. Its name, its condition and its keys are the installation's: a command that has no handler is
//! known all the same, and says that the terminal cannot do it yet.

use crate::window::{TabRun, Window};
use calc_skin::address::address;
use calc_skin::grid::{Area, Direction, Key, Sheet, expand_for_merges};
use calc_skin::{
    CellFormatting, CheckboxChange, Coverage, DeleteShift, FindLookIn, FindOptions, FindOrder, FindScope, FindWithin,
    InsertShift, Interest, LimitedKey, ModelChange, Operation, PasteArithmetic, PasteContents, PastePart, Provenance, RawValue, RowSort, Selection,
    SheetBoundary, SpecialCells, Target, ValueKinds, query,
};
use dna_skin_runtime::client::{Changes, Client, Seam};
use dna_skin_runtime::commands::{About, CommandId, CommandSpec, CommandTable, Keymap, Layer, When};
use dna_skin_runtime::edits::{self, Edit, Given, Merge, Plan, Rule};
use dna_skin_runtime::movement::{
    Walk, column_selection_rows, merge_at, next_cell, rectangle, row_selection_columns, shift_corner,
};
use dna_skin_runtime::totals::{self, Place};
use dna_skin_runtime::view::Installed;
use serde_json::Value;
use std::collections::BTreeMap;

/// The command that opens the palette.
pub(crate) const PALETTE: &str = "shell.search";

type Run = Box<dyn Fn(&Window) -> Result<(), String>>;
/// The same for a command with an argument.
type Edits = Box<dyn Fn(&Window, &Value) -> Done>;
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
        let label = about.label.clone();
        let handler = handlers.remove(id.as_str()).map(|run| Box::new(move |window: &Window, _: &Value| run(window)) as Edits)
            .or_else(|| shared(id, label));
        match handler {
            Some(run) => {
                // Not a clone of the window: the window owns the table.
                let window = window.downgrade();
                commands.register(spec, move |invocation| {
                    window.upgrade().map_or(Ok(()), |window| run(&window, &invocation.args))
                });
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

/// What the tables of all windows say of a command.
fn shared(id: &str, label: String) -> Option<Edits> {
    if let Some(rule) = edits::rule(id) {
        let step = edits::step_name(id, &label).to_owned();
        let after = unseen(id).map(|when| format!("{label}: done. {when}"));
        return Some(Box::new(move |window, args| {
            window.edit(&step, &rule, args)?;
            if let Some(after) = &after {
                window.say(after);
            }
            Ok(())
        }));
    }
    let run: Run = if let Some(kind) = edits::special_cells(id) {
        Box::new(move |window| window.select_special(kind.clone()))
    } else if let Some(function) = totals::function(id) {
        Box::new(move |window| window.total(function))
    } else if let Some(contents) = edits::pasted(id) {
        Box::new(move |window| window.paste_part(&label, contents))
    } else if let Some(merge) = edits::merge(id) {
        Box::new(move |window| window.merge(merge))
    } else {
        return None;
    };
    Some(Box::new(move |window, _| run(window)))
}

/// Where a change shows that a terminal does not draw.
fn unseen(id: &str) -> Option<&'static str> {
    match id {
        "grid.zoom" | "grid.zoom-in" | "grid.zoom-out" | "grid.toggle-gridlines" | "grid.toggle-headings" | "grid.toggle-outline-symbols"
        | "grid.view-normal" | "grid.view-page-layout" | "grid.view-page-break-preview" => Some("It shows in a window, not in the terminal."),
        "classic.page-portrait" | "classic.page-landscape" | "classic.margins-normal" | "classic.margins-wide" | "classic.margins-narrow"
        | "classic.paper-size" | "classic.fit-width" | "classic.fit-height" | "classic.print-scale" | "classic.print-gridlines"
        | "classic.print-headings" | "classic.set-print-area" | "classic.add-print-area" | "classic.clear-print-area" => {
            Some("It shows when the sheet is printed.")
        }
        _ => None,
    }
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
    add("sheet.next", Box::new(|window| window.step_sheet(true)));
    add("sheet.previous", Box::new(|window| window.step_sheet(false)));
    add("classic.go-to", Box::new(|window| {
        window.ask_line("Go to", String::new(), |window, address| {
            if !address.trim().is_empty() {
                window.update(|client| {
                    client.go_to_typed(address);
                    Changes::default()
                });
                window.tell_hidden();
            }
            Ok(())
        });
        Ok(())
    }));
    add("classic.go-to-special", Box::new(|window| {
        const ALL: ValueKinds = ValueKinds { numbers: true, text: true, logicals: true, errors: true };
        let errors = ValueKinds { numbers: false, text: false, logicals: false, errors: true };
        let kinds = [
            ("Blanks", SpecialCells::Blanks),
            ("Constants", SpecialCells::Constants(ALL)),
            ("Formulas", SpecialCells::Formulas(ALL)),
            ("Formulas with errors", SpecialCells::Formulas(errors)),
            ("Notes", SpecialCells::Notes),
            ("Current region", SpecialCells::CurrentRegion),
            ("Current array", SpecialCells::CurrentArray),
            ("Row differences", SpecialCells::RowDifferences),
            ("Column differences", SpecialCells::ColumnDifferences),
            ("Precedents", SpecialCells::Precedents { all_levels: false }),
            ("Dependents", SpecialCells::Dependents { all_levels: false }),
            ("Last cell", SpecialCells::LastCell),
            ("Visible cells only", SpecialCells::VisibleCellsOnly),
            ("Conditional formats", SpecialCells::ConditionalFormats { same: false }),
            ("Data validation", SpecialCells::DataValidation { same: false }),
        ];
        let labels = kinds.each_ref().map(|(label, _)| *label);
        window.ask_item("Go To Special: Enter selects", &labels, 0, None, move |window, chosen| window.select_special(kinds[chosen].1.clone()));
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
    add("grid.toggle-checkboxes", Box::new(Window::tick_checkboxes));
    add("grid.copy-formula-above", Box::new(|window| window.copy_from_above(false)));
    add("grid.copy-value-above", Box::new(|window| window.copy_from_above(true)));
    add("classic.copy-cells", Box::new(Window::copy));
    add("classic.cut-cells", Box::new(Window::cut));
    add("classic.paste-special", Box::new(|window| {
        // The parts by the commands that paste them.
        const CHOICES: [(&str, &str); 8] = [
            ("All", "classic.paste-all"),
            ("Values", "classic.paste-values"),
            ("Formulas", "classic.paste-formulas"),
            ("Values and number formats", "classic.paste-values-number-formats"),
            ("Formulas and number formats", "classic.paste-formulas-number-formats"),
            ("Look: the formats only", "classic.paste-formatting"),
            ("All except borders", "classic.paste-no-borders"),
            ("Transpose", "classic.paste-transpose"),
        ];
        /// The values of the dialog's other boxes, each for the values alone.
        const MORE: [(&str, bool, Option<PasteArithmetic>); 5] = [
            ("Values, but nothing where the copied cell is blank", true, None),
            ("Add the values to what is there", false, Some(PasteArithmetic::Add)),
            ("Subtract the values from what is there", false, Some(PasteArithmetic::Subtract)),
            ("Multiply what is there by the values", false, Some(PasteArithmetic::Multiply)),
            ("Divide what is there by the values", false, Some(PasteArithmetic::Divide)),
        ];
        let labels: Vec<&str> = CHOICES.iter().map(|(label, _)| *label).chain(MORE.iter().map(|(label, ..)| *label)).collect();
        window.ask_choice("Paste Special", &labels, 1, |window, chosen| {
            let contents = match CHOICES.get(chosen) {
                Some((_, command)) => edits::pasted(command).expect("a command that pastes"),
                None => {
                    let (_, skip_blanks, arithmetic) = MORE[chosen - CHOICES.len()];
                    PasteContents::Special { part: PastePart::Values, transpose: false, skip_blanks, arithmetic }
                }
            };
            window.paste_part("Paste Special", contents)
        });
        Ok(())
    }));
}

fn formatting(add: &mut dyn FnMut(&'static str, Run)) {
    add("classic.column-width", Box::new(|window| {
        let (layout, at) = (window.layout().ok_or(LOADING)?, window.active().ok_or(NO_CELL)?);
        window.ask_line("Column width in characters", layout.width(at.3).saturating_sub(1).to_string(), |window, text| {
            let size: f64 = text.trim().parse().ok().filter(|size| (0. ..=255.).contains(size)).ok_or("A width is a number from 0 to 255.")?;
            let (sheet, bands) = (window.active_sheet().ok_or(NO_CELL)?, window.bands(false)?);
            window.submit("Column Width", vec![ModelChange::SetAxisSize { sheet, rows: false, bands, size }])
        });
        Ok(())
    }));
    for (id, label) in [
        ("classic.group-cells", "Group"),
        ("classic.ungroup-cells", "Ungroup"),
        ("classic.show-detail-cells", "Show Detail"),
        ("classic.hide-detail-cells", "Hide Detail"),
    ] {
        add(id, Box::new(move |window| {
            let area = window.one_area()?;
            window.ask_choice(label, &["Rows", "Columns"], 0, move |window, chosen| {
                window.submit(label, vec![edits::outlined(id, area, chosen == 0).expect("a question about rows or columns")])
            });
            Ok(())
        }));
    }
}

fn workbook(add: &mut dyn FnMut(&'static str, Run)) {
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
    add("classic.insert-cells", Box::new(|window| {
        const SHIFTS: [InsertShift; 4] = [InsertShift::Right, InsertShift::Down, InsertShift::EntireRow, InsertShift::EntireColumn];
        window.shift_cells("Insert", ["Shift cells right", "Shift cells down", "Entire row", "Entire column"], |selected, chosen| {
            ModelChange::InsertCells { selected, shift: SHIFTS[chosen] }
        })
    }));
    add("classic.delete-cells", Box::new(|window| {
        const SHIFTS: [DeleteShift; 4] = [DeleteShift::Left, DeleteShift::Up, DeleteShift::EntireRow, DeleteShift::EntireColumn];
        window.shift_cells("Delete", ["Shift cells left", "Shift cells up", "Entire row", "Entire column"], |selected, chosen| {
            ModelChange::DeleteCells { selected, shift: SHIFTS[chosen] }
        })
    }));
    for (id, label, descending) in [("classic.sort-ascending", "Sort Ascending", false), ("classic.sort-descending", "Sort Descending", true)] {
        add(id, Box::new(move |window| window.sort(label, descending)));
    }
    add("view.app", Box::new(|window| if window.in_app() { Ok(()) } else { window.open_app(false) }));
    for id in ["view.classic", "view.back-to-grid"] {
        add(id, Box::new(|window| told(window.close_app())));
    }
    add("app.apply-inputs", Box::new(Window::apply_app));
    add("app.discard-inputs", Box::new(|window| told(window.discard_app())));
    add(PALETTE, Box::new(|window| told(window.open(crate::ask::Ask::Palette { text: String::new(), selected: 0 }))));
    add("shell.help", Box::new(|window| told(window.open(crate::ask::Ask::Help { from: 0 }))));
    add("file.save", Box::new(|window| match window.host(|host| host.location()) {
        Some(path) => window.save_in_place(&path, |_| {}),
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

/// How long a save waits for the calculation.
const CALCULATES_FIRST: std::time::Duration = std::time::Duration::from_secs(30);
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

    /// Makes an edit of the table that all windows share.
    fn edit(&self, label: &str, rule: &Rule, args: &Value) -> Done {
        let make = match rule {
            Rule::Make(make) => make,
            Rule::Format(format) => return self.format(label, format.clone()),
            Rule::Step(step) => return self.step_format(label, *step),
            Rule::Operate(operation) => return told(self.operate(operation.clone())),
        };
        let given = Given {
            workbook: self.stamp().ok_or("The workbook is unavailable.")?.workbook,
            sheet: self.active_sheet(),
            at: self.active(),
            selected: &self.areas(),
            args,
            geometry: &|| self.geometry(),
            off_origin: self.layout().map(|layout| layout.first != (1, 1)),
        };
        match make(&given)? {
            Edit::Nothing => Ok(()),
            Edit::Ask(command) => self.command_result(command),
            Edit::Change(change) => self.submit(label, vec![change]),
            Edit::Operate(operation) => told(self.operate(operation)),
        }
    }

    fn paste_part(&self, label: &str, contents: PasteContents) -> Done {
        if self.paste_cells(label, contents)? { Ok(()) } else { Err("Copy worksheet cells before pasting.".into()) }
    }

    /// Merges or splits the selected cells. A merge that loses values asks first.
    fn merge(&self, merge: Merge) -> Done {
        let (areas, active) = (self.some_areas()?, self.active().ok_or(NO_CELL)?);
        let done = |window: &Self, merge: Merge, areas: &[Area]| window.submit(merge.label(), vec![merge.change(areas.to_vec())]);
        self.ask(query::CellFormatFor { areas: areas.clone(), active }, move |window, answer| match edits::plan(merge, &answer.body) {
            Plan::Nothing => {}
            Plan::Apply(merge) => {
                if let Err(reason) = done(window, merge, &areas) {
                    window.say(reason);
                }
            }
            Plan::Ask(merge) => {
                window.say(edits::MERGE_WARNING);
                window.ask_choice("Discard the other values?", &["Cancel", merge.label()], 0, move |window, chosen| {
                    if chosen == 1 { done(window, merge, &areas) } else { Ok(()) }
                });
            }
        });
        Ok(())
    }

    fn format(&self, label: &str, format: CellFormatting) -> Done {
        let areas = Some(self.areas()).filter(|areas| !areas.is_empty()).ok_or(edits::TO_FORMAT)?;
        self.submit(label, vec![ModelChange::FormatCells { areas, format: Box::new(format) }])
    }

    fn step_format(&self, label: &str, step: edits::Step) -> Done {
        let (areas, active) = (self.some_areas()?, self.active().ok_or(NO_CELL)?);
        let label = label.to_owned();
        self.ask(query::CellFormatFor { areas, active }, move |window, answer| {
            // A step that finds nothing to change makes no step in the undo list.
            let done = match edits::next_format(step, &answer.body) {
                Some(format) if format == CellFormatting::default() => Ok(()),
                Some(format) => window.format(&label, format),
                None => Err(format!("{label} cannot tell what these cells have, because they differ.")),
            };
            if let Err(reason) = done {
                window.say(reason);
            }
        });
        Ok(())
    }

    /// Selects the cells of one kind: in the selection, or on the sheet when one cell is selected.
    fn select_special(&self, kind: SpecialCells) -> Done {
        let active = self.active().ok_or(NO_CELL)?;
        self.ask(query::SpecialCellsOf { areas: self.areas(), active, kind }, |window, found| {
            window.select(found.body.active, found.body.areas);
        });
        Ok(())
    }

    /// Ticks the checkboxes of the selection, or clears them: the opposite of what the active cell has.
    fn tick_checkboxes(&self) -> Done {
        let (at, areas) = (self.active().ok_or(NO_CELL)?, self.some_areas()?);
        self.ask(query::Cells { interest: Interest::Area(Area(at, at)) }, move |window, answer| {
            let ticked = answer.body.cells.iter().find(|cell| cell.at == at).and_then(|cell| cell.mark.as_ref()?.checkbox);
            let done = match ticked {
                Some(ticked) => window.submit("Checkbox", vec![ModelChange::Checkboxes {
                    areas, change: if ticked { CheckboxChange::Untick } else { CheckboxChange::Tick },
                }]),
                None => Err("Select a cell with a checkbox.".into()),
            };
            if let Err(reason) = done {
                window.say(reason);
            }
        });
        Ok(())
    }

    /// Says where the active cell is when the screen can't show it: in a hidden row or column, or on a hidden sheet.
    pub(crate) fn tell_hidden(&self) {
        let (Some(at), Some(layout), Some(book)) = (self.active(), self.layout(), self.summary()) else { return };
        let sheet = Sheet(at.0, at.1);
        let hidden = book.sheets.iter().find(|each| each.sheet == sheet && !each.visible);
        let place = address(at.2, at.3);
        if let Some(hidden) = hidden {
            self.say(format!("{place} is on the hidden sheet {}.", hidden.name));
        } else if layout.sheet == sheet && layout.metrics.height(at.2) <= 0. {
            self.say(format!("{place} is in a hidden row."));
        } else if layout.sheet == sheet && layout.metrics.width(at.3) <= 0. {
            self.say(format!("{place} is in a hidden column."));
        }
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
        if walk.in_selection(&mut selection, &layout.metrics, &layout.merges) {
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
                window.tell_hidden();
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

    /// AutoSum and its relatives: drafts the total for one cell, and enters those of a selected line of blank cells.
    fn total(&self, function: &'static str) -> Done {
        let undone = |what: &str| format!("{what} cannot be done yet.");
        match Place::of(self.active().ok_or(NO_CELL)?, &self.areas()).map_err(undone)? {
            Place::Cell(at) => {
                let areas: Vec<Area> = [true, false].into_iter().filter_map(|vertical| totals::before(at, vertical)).collect();
                if areas.is_empty() {
                    return told(self.begin(Some(totals::formula(function, at, 0, 0))));
                }
                self.ask(query::Cells { interest: Interest::Areas(areas) }, move |window, answer| {
                    let count = |vertical| totals::count(at, vertical, &answer.body.cells);
                    let above = count(true);
                    let function = if above > 0 { totals::below_filter(function, at, window.geometry().as_ref()) } else { function };
                    window.begin(Some(totals::formula(function, at, above, count(false))));
                });
            }
            Place::Line(line) => {
                self.ask(query::Cells { interest: Interest::Area(line.reads()) }, move |window, answer| {
                    let totals = if answer.coverage == Coverage::Complete {
                        line.totals(function, window.geometry().as_ref(), &answer.body.cells)
                    } else {
                        Err("AutoSum over so many cells")
                    };
                    if let Err(reason) = totals.map_err(undone).and_then(|changes| window.submit("AutoSum", changes)) {
                        window.say(reason);
                    }
                });
            }
        }
        Ok(())
    }

    /// Asks which way the cells shift.
    fn shift_cells(&self, label: &'static str, choices: [&str; 4], change: impl Fn(Area, usize) -> ModelChange + 'static) -> Done {
        let selected = self.one_area()?;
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
        if areas.len() > 1 {
            return Err("A sort takes one range. Select it as one block.".into());
        }
        // One cell of a list with a filter: the filter's range, and no row under or beside it.
        let listed = self.geometry().and_then(|shown| {
            shown.auto_filter_areas.into_iter().find(|Area(first, last)| {
                (first.2..=last.2).contains(&active.2) && (first.3..=last.3).contains(&active.3)
            })
        });
        if let [selected] = areas[..] && selected.0 != selected.1 {
            ask(self, selected);
        } else if let Some(selected) = listed {
            self.select(active, vec![selected]);
            by(self, selected, true)?;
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
        if self.host(|host| host.location()).as_deref() == Some(path.as_str()) {
            return self.save_in_place(&path, |_| {});
        }
        if !self.host(|host| host.exists(&path)) {
            return self.save_to(&path).map(drop);
        }
        // The name alone: a whole path is often longer than the line.
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        self.ask_choice(&format!("{name} exists. Replace it?"), &["Cancel", "Replace"], 0, move |window, chosen| {
            if chosen == 1 { window.save_to(&path).map(drop) } else { Ok(()) }
        });
        Ok(())
    }

    /// Saves to the workbook's own file and then does `then`. When another window or program saved there since, the
    /// person decides, because what that one saved would be lost.
    fn save_in_place(&self, path: &str, then: impl Fn(&Self) + 'static) -> Done {
        if !self.host(|host| host.changed_elsewhere(path)) {
            if self.save_to(path)? {
                then(self);
            }
            return Ok(());
        }
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let place = path.to_owned();
        let choices = ["Cancel", "Save as another file", "Replace what was saved there"];
        self.ask_choice(&format!("{name} was changed by another program since it was opened here."), &choices, 0, move |window, chosen| match chosen {
            0 => Ok(()),
            1 => window.command_result("file.save-as"),
            _ => {
                if window.save_to(&place)? {
                    then(window);
                }
                Ok(())
            }
        });
        Ok(())
    }

    /// Whether the workbook is saved now. It is not while the person is asked about its macros.
    fn save_to(&self, path: &str) -> Result<bool, String> {
        if !self.host(|host| host.loses_macros(path)) {
            return self.write_to(path, false);
        }
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let place = path.to_owned();
        self.ask_choice(&format!("{name} can't hold the macros. Save without them?"), &["Go back", "Save without macros"], 0, move |window, chosen| {
            if chosen == 1 { window.write_to(&place, true).map(drop) } else { window.command_result("file.save-as") }
        });
        Ok(false)
    }

    fn write_to(&self, path: &str, drop_macros: bool) -> Result<bool, String> {
        // The file is to hold the results of what was entered, so the calculation finishes first.
        let begun = std::time::Instant::now();
        while self.calculating() && begun.elapsed() < CALCULATES_FIRST {
            let step = std::time::Instant::now();
            if !self.tick(std::time::Duration::from_millis(5)) {
                // It waits for something outside, not for the processor.
                std::thread::sleep(std::time::Duration::from_millis(5).saturating_sub(step.elapsed()));
            }
        }
        let unfinished = self.calculating();
        let saved = self.host(|host| host.save(path, drop_macros))?;
        if saved {
            let place = self.host(|host| host.location()).unwrap_or_else(|| path.to_owned());
            self.tick(std::time::Duration::ZERO);
            self.say(if unfinished {
                format!("Saved before the calculation ended, so some results are missing in {place}. Save again when it is done.")
            } else if self.app_waits() {
                format!("Saved, without what you typed in the App: that waits for Apply. {place}")
            } else {
                format!("Saved {place}")
            });
        }
        Ok(saved)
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
            self.view(|view| view.app = None);
            self.tick(std::time::Duration::ZERO);
            self.show_active();
            // The author asked for the App to open first.
            if self.view_part().and_then(|part| part.preferred).is_some_and(|view| view.0 == crate::app::VIEW) {
                let _ = self.open_app(false);
            }
        }
    }

    /// The name a new workbook is offered to be saved under.
    pub fn offer_path(&self, path: &str) {
        self.view(|view| view.offered_path = Some(path.to_owned()));
        self.say(format!("New file {path}"));
    }

    /// Does `then` once the workbook on show may go: at once when nothing changed, or when the person says so.
    fn leaving(&self, then: impl Fn(&Self) + 'static) {
        self.leave(std::rc::Rc::new(then));
    }

    fn leave(&self, then: std::rc::Rc<dyn Fn(&Self)>) {
        if self.app_waits() {
            self.ask_choice("What you typed in the App waits for Apply.", &["Apply it", "Leave it out", "Cancel"], 0, move |window, chosen| {
                match chosen {
                    0 => window.open_app(false).and_then(|()| window.apply_app())?,
                    1 => window.discard_app(),
                    _ => return Ok(()),
                }
                if !window.app_waits() {
                    window.leave(then.clone());
                }
                Ok(())
            });
            return;
        }
        if !self.summary().is_some_and(|book| book.edited || book.layout_edited) {
            return then(self);
        }
        self.ask_choice("Save the changes to this workbook?", &["Save", "Don't save", "Cancel"], 0, move |window, chosen| {
            match (chosen, window.host(|host| host.location())) {
                (0, Some(path)) => {
                    let then = then.clone();
                    window.save_in_place(&path, move |window| then(window))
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
