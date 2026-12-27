//! Custom views (dc-yw6b7): how every sheet of the workbook looks now, kept under a name, and shown again.
//! Excel 16.0.20729 answered on 27 Dec 2026 (SmallAreaQuestions, ViewQuestions).
use std::collections::BTreeMap;

use calc_doc::{CustomView, SheetLook, SheetView, SheetViewMode};
use calc_doc_model::{Axis, DefinedName, NameScope, PageSetup, SheetEdit, SheetVisibility};

use crate::page_setup::{print_name, references};
use crate::value::{CellKey, GridArea, Selection, SheetId};
use crate::{CellEdit, HostSession, HostState, SessionCommand};

/// Attributes by their names.
pub type Attributes = BTreeMap<String, String>;

/// What Excel says where a workbook with a table is to have or show a custom view.
pub const REFUSED: &str = "Application-defined or object-defined error";

/// Excel keeps no custom views in a workbook with a table.
pub fn refused(host: &HostState) -> bool {
    !host.model().definitions().tables().is_empty()
}

fn letters(mut column: u32) -> String {
    let mut out = String::new();
    while column > 0 {
        column -= 1;
        out.insert(0, (b'A' + (column % 26) as u8) as char);
        column /= 26;
    }
    out
}

fn address((row, column): (u32, u32)) -> String {
    format!("{}{row}", letters(column))
}

fn area_text(area: &GridArea) -> String {
    let (first, last) = (area.first(), area.last());
    let corner = address((first.row(), first.column()));
    if first == last { corner } else { format!("{corner}:{}", address((last.row(), last.column()))) }
}

/// The numbers as runs of neighbours, first and last.
fn runs(numbers: impl IntoIterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut found: Vec<(u32, u32)> = Vec::new();
    for number in numbers {
        match found.last_mut() {
            Some((_, last)) if *last + 1 == number => *last = number,
            _ => found.push((number, number)),
        }
    }
    found
}

/// The rows or columns that somebody hid, without those that the AutoFilter hides.
fn hidden(host: &HostState, sheet: SheetId, axis: Axis) -> Vec<(u32, u32)> {
    let definitions = host.model().definitions();
    let layouts = definitions.visible_axis_layouts_for(sheet);
    let filtered = definitions.auto_filter(sheet).filter(|_| axis == Axis::Rows).map(|filter| &filter.filtered_rows);
    runs(layouts.bands(sheet, axis)
        .filter(|(band, format)| format.hidden() && !filtered.is_some_and(|rows| rows.contains(band)))
        .map(|(band, _)| band))
}

/// The names that a view has on its sheets, all hidden.
fn names(host: &HostState, view: &CustomView, sheet: SheetId) -> Vec<CellEdit> {
    let Some(entry) = host.model().sheet_by_id(sheet) else { return Vec::new() };
    let qualifier = calc_fml::reference::format_sheet_qualifier(&entry.name().text().to_string_lossy());
    let joined = |parts: Vec<String>| (!parts.is_empty()).then(|| parts.iter().map(|part| format!("{qualifier}!{part}")).collect::<Vec<_>>().join(","));
    let mut found = Vec::new();
    if view.rows_and_columns {
        let columns = hidden(host, sheet, Axis::Columns).into_iter().map(|(first, last)| format!("${}:${}", letters(first), letters(last)));
        found.push(("Cols", joined(columns.collect())));
        found.push(("Rows", joined(hidden(host, sheet, Axis::Rows).into_iter().map(|(first, last)| format!("${first}:${last}")).collect())));
        let filter = host.model().definitions().auto_filter(sheet).map(|filter| {
            let (first, last) = (filter.area.first(), filter.area.last());
            format!("${}${}:${}${}", letters(first.column()), first.row(), letters(last.column()), last.row())
        });
        found.push(("FilterData", joined(filter.into_iter().collect())));
    }
    if view.print {
        found.push(("PrintArea", print_name(host, sheet, "_xlnm.Print_Area")));
        found.push(("PrintTitles", print_name(host, sheet, "_xlnm.Print_Titles")));
    }
    found.into_iter().filter_map(|(what, formula)| {
        let scope = NameScope::Sheet(sheet);
        let name = DefinedName {
            name: format!("{}{what}", view.name_stem()),
            scope,
            formula: String::new(),
            hidden: true,
            comment: None,
            function: false,
            vb_procedure: false,
            xlm: false,
        };
        Some(crate::sheet_copy::kept_name(&name, formula?, scope))
    }).collect()
}

fn look(session: &HostSession, view: &CustomView, sheet: SheetId, visibility: SheetVisibility) -> SheetLook {
    let host = session.host();
    let definitions = host.model().definitions();
    let shown = host.sheet_view(sheet).unwrap_or_default();
    let mut attributes = Attributes::from([("showPageBreaks".into(), "1".into())]);
    let mut flag = |name: &str, on: Option<bool>, default: bool| {
        if on.is_some_and(|on| on != default) {
            attributes.insert(name.into(), if default { "0" } else { "1" }.into());
        }
    };
    flag("showGridLines", shown.show_grid_lines, true);
    flag("showRowCol", shown.show_row_col_headers, true);
    flag("showFormulas", shown.show_formulas, false);
    flag("zeroValues", shown.show_zeros, true);
    flag("outlineSymbols", shown.show_outline_symbols, true);
    if view.print {
        let page = definitions.page_setup(sheet);
        flag("fitToPage", page.get("pageSetUpPr", "fitToPage").map(|value| matches!(value, "1" | "true")), false);
        flag("printArea", Some(print_name(host, sheet, "_xlnm.Print_Area").is_some()), false);
    }
    let filter = definitions.auto_filter(sheet).filter(|_| view.rows_and_columns).cloned();
    if view.rows_and_columns {
        flag("showAutoFilter", Some(filter.is_some()), false);
        flag("filter", Some(filter.as_ref().is_some_and(|filter| !filter.columns.is_empty())), false);
        flag("hiddenRows", Some(!hidden(host, sheet, Axis::Rows).is_empty()), false);
        flag("hiddenColumns", Some(!hidden(host, sheet, Axis::Columns).is_empty()), false);
    }
    let mut set = |name: &str, value: String| attributes.insert(name.into(), value);
    if shown.display_zoom() != 100 {
        set("scale", shown.display_zoom().to_string());
    }
    if let Some(color) = shown.grid_color {
        set("colorId", color.to_string());
    }
    match visibility {
        SheetVisibility::Visible => {}
        SheetVisibility::Hidden => { set("state", "hidden".into()); }
        SheetVisibility::VeryHidden => { set("state", "veryHidden".into()); }
    }
    match shown.active_mode() {
        SheetViewMode::Normal => {}
        SheetViewMode::PageBreakPreview => { set("view", "pageBreakPreview".into()); }
        SheetViewMode::PageLayout => { set("view", "pageLayout".into()); }
    }
    let mut pane = None;
    if let Some(panes) = shown.frozen {
        let (rows, columns) = (panes.rows(), panes.columns());
        let mut held = Attributes::from([("state".into(), "frozen".into())]);
        for (name, count) in [("xSplit", columns), ("ySplit", rows)] {
            if count > 0 {
                held.insert(name.into(), count.to_string());
            }
        }
        held.insert("topLeftCell".into(), address(shown.pane_top_left.unwrap_or((rows + 1, columns + 1))));
        let active = match (rows > 0, columns > 0) { (true, true) => "bottomRight", (true, false) => "bottomLeft", _ => "topRight" };
        held.insert("activePane".into(), active.into());
        pane = Some(held);
    } else if let Some(corner) = shown.top_left.filter(|corner| *corner != (1, 1)) {
        set("topLeftCell", address(corner));
    }
    let selected = if session.selected_sheet() == Some(sheet) { session.selection() } else { session.selection_on(sheet) };
    let mut selections = Vec::new();
    if let Some(active) = selected.active.filter(|_| !selected.areas.is_empty()) {
        let mut held = Attributes::from([
            ("activeCell".into(), address((active.row(), active.column()))),
            ("sqref".into(), selected.areas.iter().map(area_text).collect::<Vec<_>>().join(" ")),
        ]);
        if let Some(place) = pane.as_ref().and_then(|pane| pane.get("activePane")) {
            held.insert("pane".into(), place.clone());
        }
        selections.push(held);
    }
    let mut page = PageSetup::default();
    if view.print {
        page = definitions.page_setup(sheet);
        page.sections.remove("pageSetUpPr");
        page.pictures.clear();
    }
    SheetLook::new(attributes, pane, selections, page, filter)
}

/// An identity that no other view has.
fn new_guid(held: &[CustomView]) -> String {
    use std::hash::{BuildHasher, Hasher};
    loop {
        let half = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        let digits = format!("{:016X}{:016X}", half(), half());
        let guid = format!("{{{}-{}-4{}-8{}-{}}}", &digits[..8], &digits[8..12], &digits[13..16], &digits[17..20], &digits[20..]);
        if !held.iter().any(|view| view.guid.eq_ignore_ascii_case(&guid)) {
            return guid;
        }
    }
}

fn run(session: &mut HostSession, edits: Vec<CellEdit>) -> Result<(), String> {
    if edits.is_empty() {
        return Ok(());
    }
    session.execute(SessionCommand::Edit { edits }).error.map_or(Ok(()), |error| Err(error.to_string()))
}

/// The edits that take the names of a view away.
fn forget(host: &HostState, view: &CustomView) -> Vec<CellEdit> {
    let stem = view.name_stem();
    host.model().definitions().names().iter()
        .filter(|name| name.name.get(..stem.len()).is_some_and(|start| start.eq_ignore_ascii_case(&stem)))
        .map(|name| CellEdit::SetName { name: name.name.clone(), scope: name.scope, formula: None })
        .collect()
}

/// Keeps how the workbook looks now as the view `name`, in the place of one that has the name already. `attributes`
/// says what the window shows around the sheets. Gives the view's identity.
///
/// # Errors
/// Why the workbook takes no view.
pub fn add(session: &mut HostSession, name: &str, print: bool, rows_and_columns: bool, attributes: Attributes) -> Result<String, String> {
    let mut views = session.host().custom_views().map_err(|error| error.to_string())?;
    let mut view = CustomView {
        name: name.to_owned(),
        guid: new_guid(&views),
        print,
        rows_and_columns,
        attributes,
        active: session.active_chart().or(session.selected_sheet()),
        ..CustomView::default()
    };
    let mut edits = Vec::new();
    if let Some(at) = views.iter().position(|held| calc_value::workbook_names_equal(&held.name, name)) {
        edits = forget(session.host(), &views.remove(at));
    }
    let sheets: Vec<_> = session.host().sheets().iter().map(|sheet| (sheet.id(), sheet.visibility())).collect();
    for (sheet, visibility) in sheets {
        edits.extend(names(session.host(), &view, sheet));
        let look = look(session, &view, sheet, visibility);
        view.sheets.insert(sheet, look);
    }
    run(session, edits)?;
    let guid = view.guid.clone();
    views.push(view);
    session.change_book_settings(|settings| settings.custom_views = Some(views));
    Ok(guid)
}

/// Takes the view with that identity away.
///
/// # Errors
/// Why it can't be.
pub fn delete(session: &mut HostSession, guid: &str) -> Result<(), String> {
    let mut views = session.host().custom_views().map_err(|error| error.to_string())?;
    let at = views.iter().position(|view| view.guid == guid).ok_or(REFUSED)?;
    let edits = forget(session.host(), &views.remove(at));
    run(session, edits)?;
    session.change_book_settings(|settings| settings.custom_views = Some(views));
    Ok(())
}

fn is_true(attributes: &Attributes, name: &str, default: bool) -> bool {
    attributes.get(name).map_or(default, |value| matches!(value.as_str(), "1" | "true"))
}

fn cell(host: &HostState, sheet: SheetId, text: &str) -> Option<GridArea> {
    references(host, sheet, text, 1).ok()?.pop()
}

/// The rows and columns, the filter and the print settings of one sheet as the view has them.
fn sheet_edits(host: &HostState, view: &CustomView, sheet: SheetId, look: &SheetLook, protected: bool) -> Vec<CellEdit> {
    let definitions = host.model().definitions();
    let mut edits = Vec::new();
    let named = |what: &str| {
        let formula = print_name(host, sheet, &format!("{}{what}", view.name_stem()))?;
        references(host, sheet, &formula, usize::MAX).ok()
    };
    if view.rows_and_columns && !protected {
        for (axis, what) in [(Axis::Rows, "Rows"), (Axis::Columns, "Cols")] {
            let rows = axis == Axis::Rows;
            let mut set = |first: u32, last: u32, hidden: bool| {
                if first <= last {
                    edits.extend(crate::actions::axis_format_edits(host, sheet, rows, first, last - first + 1, None, Some(hidden)).unwrap_or_default());
                }
            };
            let layouts = definitions.axis_layouts();
            let any = layouts.bands(sheet, axis).any(|(_, format)| format.hidden()) || rows && layouts.rows_hidden_by_default(sheet);
            let mut kept: Vec<(u32, u32)> = named(what).into_iter().flatten()
                .map(|area| if rows { (area.first().row(), area.last().row()) } else { (area.first().column(), area.last().column()) }).collect();
            kept.sort_unstable();
            let mut next = 1;
            for (first, last) in kept {
                if any {
                    set(next, first - 1, false);
                }
                set(first, last, true);
                next = next.max(last + 1);
            }
            if any {
                set(next, axis.size(), false);
            }
        }
        let filter = look.filter.clone().map(|mut filter| {
            // The cells may have moved since; their name went with them.
            if let Some(area) = named("FilterData").and_then(|areas| areas.first().copied()) {
                let (old, new) = (filter.area.first().column(), area.first().column());
                filter.columns = filter.columns.into_iter().filter_map(|(column, own)| Some(((column + new).checked_sub(old)?, own)))
                    .filter(|(column, _)| (new..=area.last().column()).contains(column)).collect();
                filter.area = area;
            }
            filter.filtered_rows.clear();
            filter
        });
        if filter.is_some() || definitions.auto_filter(sheet).is_some() {
            edits.push(CellEdit::AutoFilter { sheet, filter });
        }
    }
    if view.print {
        let held = definitions.page_setup(sheet);
        let mut setup = look.page.clone();
        setup.pictures = held.pictures.clone();
        if let Some(own) = held.sections.get("pageSetUpPr") {
            setup.sections.insert("pageSetUpPr".into(), own.clone());
        }
        let fits = is_true(&look.attributes, "fitToPage", false);
        if fits != held.get("pageSetUpPr", "fitToPage").is_some_and(|value| matches!(value, "1" | "true")) {
            setup.sections.entry("pageSetUpPr".into()).or_default().insert("fitToPage".into(), if fits { "1" } else { "0" }.into());
        }
        if setup != held {
            edits.push(CellEdit::PageSetup { sheet, setup });
        }
        for (own, kept) in [("_xlnm.Print_Area", "PrintArea"), ("_xlnm.Print_Titles", "PrintTitles")] {
            let formula = print_name(host, sheet, &format!("{}{kept}", view.name_stem()));
            if formula != print_name(host, sheet, own) {
                edits.push(CellEdit::SetName { name: own.into(), scope: NameScope::Sheet(sheet), formula });
            }
        }
    }
    let frozen = look.pane.as_ref().filter(|pane| pane.get("state").is_some_and(|state| state.starts_with("frozen"))).and_then(|pane| {
        let count = |name: &str| pane.get(name).and_then(|text| text.parse::<f64>().ok()).unwrap_or(0.) as u32;
        calc_doc_model::FrozenPanes::new(count("ySplit"), count("xSplit"))
    });
    let held = host.sheet_view(sheet).and_then(|view| view.frozen);
    if frozen != held {
        edits.push(CellEdit::FrozenPanes { sheet, panes: frozen });
    }
    edits
}

/// How the window shows the sheet.
fn window(host: &HostState, sheet: SheetId, look: &SheetLook) -> SheetView {
    let mut view = SheetView::default();
    let attributes = &look.attributes;
    view.mode = Some(match attributes.get("view").map(String::as_str) {
        Some("pageBreakPreview") => SheetViewMode::PageBreakPreview,
        Some("pageLayout") => SheetViewMode::PageLayout,
        _ => SheetViewMode::Normal,
    });
    view.zoom = Some(attributes.get("scale").and_then(|text| text.parse().ok()).filter(|zoom| (10..=400).contains(zoom)).unwrap_or(100));
    let corner = |text: Option<&String>| Some(cell(host, sheet, text?)?.first()).map(|at| (at.row(), at.column()));
    view.top_left = Some(corner(attributes.get("topLeftCell")).unwrap_or((1, 1)));
    view.pane_top_left = corner(look.pane.as_ref().and_then(|pane| pane.get("topLeftCell")));
    view.show_grid_lines = Some(is_true(attributes, "showGridLines", true));
    view.show_row_col_headers = Some(is_true(attributes, "showRowCol", true));
    view.show_formulas = Some(is_true(attributes, "showFormulas", false));
    view.show_zeros = Some(is_true(attributes, "zeroValues", true));
    view.show_outline_symbols = Some(is_true(attributes, "outlineSymbols", true));
    view.grid_color = Some(attributes.get("colorId").and_then(|text| text.parse().ok()).unwrap_or(64));
    view
}

fn selection(host: &HostState, sheet: SheetId, look: &SheetLook) -> Option<Selection> {
    let place = look.pane.as_ref().and_then(|pane| pane.get("activePane"));
    let held = look.selections.iter().find(|held| held.get("pane") == place).or(look.selections.last())?;
    let areas = held.get("sqref").map_or("A1", String::as_str).split_whitespace().filter_map(|text| cell(host, sheet, text)).collect::<Vec<_>>();
    let active = held.get("activeCell").and_then(|text| cell(host, sheet, text)).map(|area| area.first());
    let active = active.filter(|at| areas.iter().any(|area| area.contains(*at))).or_else(|| Some(areas.first()?.first()));
    active.map(|active| Selection { active: Some(active), areas })
}

/// What is left to do once a view is shown.
pub struct Shown {
    /// The sheet that is to be active.
    pub active: Option<SheetId>,
    /// What is selected on each sheet.
    pub selections: Vec<(SheetId, Selection)>,
}

/// Shows the workbook as the view with that identity has it, but for the active sheet and the selections.
///
/// # Errors
/// Why it can't be.
pub fn show(session: &mut HostSession, guid: &str) -> Result<Shown, String> {
    let views = session.host().custom_views().map_err(|error| error.to_string())?;
    let view = views.iter().find(|view| view.guid == guid).ok_or(REFUSED)?;
    let sheets: Vec<_> = session.host().sheets().iter().map(|sheet| (sheet.id(), sheet.visibility())).collect();
    let kept = |sheet: SheetId| view.sheets.get(&sheet).map(|look| match look.attributes.get("state").map(String::as_str) {
        Some("hidden") => SheetVisibility::Hidden,
        Some("veryHidden") => SheetVisibility::VeryHidden,
        _ => SheetVisibility::Visible,
    });
    // The sheets that come back come first, since a workbook always shows one.
    let mut edits = Vec::new();
    for visible in [true, false] {
        for (sheet, now) in &sheets {
            if let Some(visibility) = kept(*sheet).filter(|kept| kept != now && (*kept == SheetVisibility::Visible) == visible) {
                edits.push(CellEdit::Sheet(SheetEdit::SetVisibility { sheet: *sheet, visibility }));
            }
        }
    }
    for edit in edits {
        run(session, vec![edit])?;
    }
    let mut selections = Vec::new();
    for (sheet, _) in &sheets {
        let Some(look) = view.sheets.get(sheet) else { continue };
        // On a protected sheet rows, columns and filters stay; where a filter is to change, Excel shows no sheet after it.
        let protected = view.rows_and_columns && session.host().held_protection(*sheet).is_some();
        let definitions = session.host().model().definitions();
        if protected && (look.filter.is_some() || definitions.auto_filter(*sheet).is_some()) {
            break;
        }
        let edits = sheet_edits(session.host(), view, *sheet, look, protected);
        run(session, edits)?;
        if let Some(filter) = session.host().model().definitions().auto_filter(*sheet).filter(|filter| view.rows_and_columns && !protected && !filter.columns.is_empty()) {
            let at: CellKey = filter.area.first();
            let again = crate::filter::prepare_filter_reapply(session.host(), at)?;
            run(session, again)?;
        }
        let shown = window(session.host(), *sheet, look);
        session.host.set_copied_view(Some(shown), *sheet);
        if let Some(selection) = selection(session.host(), *sheet, look) {
            selections.push((*sheet, selection));
        }
    }
    let active = view.active.filter(|sheet| session.host().sheets().iter().any(|own| own.id() == *sheet));
    Ok(Shown { active, selections })
}
