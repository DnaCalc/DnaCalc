//! The worksheet's Sparklines tools (dc-zjsg.7): insert a sparkline in the active cell over a data range, and for a
//! sparkline in the active cell, its group's type, the points it shows apart and the colour of each part, or delete it. Each is one undoable
//! edit through the host's sparkline command; the save writes the worksheet's sparkline extension.

use dna_calc_model::Target;
use crate::workbook_command::{WorkbookCommand, cell_target, projected_cell};
use crate::{controller::Controller, wire};
use leptos::prelude::*;

const KINDS: &[(&str, &str)] = &[("Line", "line"), ("Column", "column"), ("Win/Loss", "stacked")];
/// The parts of a group that take a colour, as Excel's Sparkline Color and Marker Color menus list them.
const PARTS: &[(&str, &str)] = &[
    ("Sparkline", "series"),
    ("Negative points", "negative"),
    ("Markers", "markers"),
    ("High point", "high"),
    ("Low point", "low"),
    ("First point", "first"),
    ("Last point", "last"),
    ("Axis", "axis"),
];
/// The group's options on Excel's Sparkline tab (Hidden & Empty Cells, Axis, Weight), each a choice the host takes.
const OPTIONS: &[(&str, &str, &[(&str, &str)])] = &[
    ("Show empty cells as ", "empty", &[("Gaps", "gap"), ("Zero", "zero"), ("Connect data points with line", "span")]),
    ("Data in hidden rows and columns ", "hidden", &[("Left out", "off"), ("Shown", "on")]),
    ("Axis ", "axis", &[("Hidden", "off"), ("Shown", "on")]),
    ("Plot data ", "rightToLeft", &[("Left to right", "off"), ("Right to left", "on")]),
    (
        "Weight ",
        "weight",
        &[("1/4 pt", "0.25"), ("1/2 pt", "0.5"), ("3/4 pt", "0.75"), ("1 pt", "1"), ("1 1/2 pt", "1.5"), ("2 1/4 pt", "2.25"), ("3 pt", "3"), ("4 1/2 pt", "4.5"), ("6 pt", "6")],
    ),
    ("Vertical axis minimum ", "min", &[("Automatic for each sparkline", "individual"), ("Same for all sparklines", "group")]),
    ("Vertical axis maximum ", "max", &[("Automatic for each sparkline", "individual"), ("Same for all sparklines", "group")]),
];
const POINTS: &[(&str, &str)] = &[
    ("Markers", "markers"),
    ("High point", "high"),
    ("Low point", "low"),
    ("First point", "first"),
    ("Last point", "last"),
    ("Negative points", "negative"),
];

pub fn controls(controller: Controller, sparklines: RwSignal<Vec<wire::sparklines::DrawnSparkline>>) -> AnyView {
    let data = RwSignal::new(String::new());
    let kind = RwSignal::new("line".to_owned());
    let part = RwSignal::new("series".to_owned());
    let colour = RwSignal::new(String::new());
    let custom = RwSignal::new(String::new());
    let edited = RwSignal::new(String::new());
    let dates = RwSignal::new(String::new());
    let key = move || controller.active_key();
    let here = move || {
        let at = wire::Key::of(key()?);
        sparklines.get().into_iter().find(|s| s.cell == at)
    };
    let revision = move || controller.summary.get_untracked().revision;
    let sheet = move || controller.sheet.get_untracked();
    let send = move |intent: WorkbookCommand| controller.dispatch(intent, |_| {});
    let insert = move |_| {
        let (Some(sheet), Some(at)) = (sheet(), key()) else { return };
        send(WorkbookCommand::SparklineAdd { sheet: Target::Sheet(sheet), revision: revision(), at: cell_target(at), data: data.get_untracked(), kind: kind.get_untracked() });
    };
    let selected = move || {
        let s = here()?;
        let at = s.cell;
        let shown = [s.markers.is_some(), s.high.is_some(), s.low.is_some(), s.first.is_some(), s.last.is_some(), s.negative.is_some()];
        Some(view! {
            <fieldset data-dnacalc="sparkline-selected">
                <legend>"The sparkline in the active cell"</legend>
                <label>"Type "
                    <select data-dnacalc="sparkline-kind" on:change=move |ev| {
                        let Some(sheet) = sheet() else { return };
                        send(WorkbookCommand::SparklineKind { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), kind: event_target_value(&ev) });
                    }>
                        {KINDS.iter().map(|(label, value)| view! { <option value=*value selected=s.kind == *value>{*label}</option> }).collect_view()}
                    </select>
                </label>
                <div class="dc-command-row">
                    {POINTS
                        .iter()
                        .zip(shown)
                        .map(|((label, point), on)| view! {
                            <label>
                                <input type="checkbox" data-dnacalc="sparkline-show" data-point=*point prop:checked=on on:change=move |ev| {
                                    let Some(sheet) = sheet() else { return };
                                    send(WorkbookCommand::SparklineShow { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), point: (*point).to_owned(), on: event_target_checked(&ev) });
                                }/>
                                {*label}
                            </label>
                        })
                        .collect_view()}
                </div>
                <div class="dc-command-row">
                    <label>"Colour of "
                        <select data-dnacalc="sparkline-colour-part" on:change=move |ev| part.set(event_target_value(&ev))>
                            {PARTS.iter().map(|(label, value)| view! { <option value=*value selected=part.get_untracked() == *value>{*label}</option> }).collect_view()}
                        </select>
                    </label>
                    <input data-dnacalc="sparkline-colour" size="8" placeholder="#RRGGBB" prop:value=move || colour.get() on:input=move |ev| colour.set(event_target_value(&ev))/>
                    <button type="button" data-dnacalc="sparkline-colour-apply" on:click=move |_| {
                        let Some(sheet) = sheet() else { return };
                        send(WorkbookCommand::SparklineColour { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), part: part.get_untracked(), rgb: colour.get_untracked() });
                    }>"Apply colour"</button>
                </div>
                <div class="dc-command-row">
                    {OPTIONS
                        .iter()
                        .map(|(label, name, choices)| view! {
                            <label>{*label}
                                <select data-dnacalc="sparkline-option" data-option=*name on:change=move |ev| {
                                    let value = event_target_value(&ev);
                                    let Some(sheet) = sheet() else { return };
                                    if value.is_empty() { return }
                                    send(WorkbookCommand::SparklineOption { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), name: (*name).to_owned(), value });
                                }>
                                    <option value="" selected=true>"-"</option>
                                    {choices.iter().map(|(text, value)| view! { <option value=*value>{*text}</option> }).collect_view()}
                                </select>
                            </label>
                        })
                        .collect_view()}
                    <label>"Custom axis value "
                        <input type="number" step="any" data-dnacalc="sparkline-axis-value" size="6" prop:value=move || custom.get() on:input=move |ev| custom.set(event_target_value(&ev))/>
                    </label>
                    {[("min", "Set as minimum"), ("max", "Set as maximum")]
                        .into_iter()
                        .map(|(name, text)| view! {
                            <button type="button" data-dnacalc="sparkline-axis-custom" data-option=name on:click=move |_| {
                                let Some(sheet) = sheet() else { return };
                                send(WorkbookCommand::SparklineOption { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), name: name.to_owned(), value: custom.get_untracked() });
                            }>{text}</button>
                        })
                        .collect_view()}
                </div>
                <div class="dc-command-row">
                    <label>"This sparkline's data "
                        <input data-dnacalc="sparkline-edit-data" size="10" placeholder="A2:E2" prop:value=move || edited.get() on:input=move |ev| edited.set(event_target_value(&ev))/>
                    </label>
                    <button type="button" data-dnacalc="sparkline-edit-data-apply" on:click=move |_| {
                        let Some(sheet) = sheet() else { return };
                        send(WorkbookCommand::SparklineData { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), data: edited.get_untracked() });
                    }>"Edit data"</button>
                    <label>"Date range "
                        <input data-dnacalc="sparkline-dates" size="10" placeholder="A9:E9" prop:value=move || dates.get() on:input=move |ev| dates.set(event_target_value(&ev))/>
                    </label>
                    <button type="button" data-dnacalc="sparkline-dates-apply" on:click=move |_| {
                        let Some(sheet) = sheet() else { return };
                        send(WorkbookCommand::SparklineOption { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at), name: "dates".to_owned(), value: dates.get_untracked() });
                    }>"Date axis"</button>
                    <button type="button" data-dnacalc="sparkline-ungroup" on:click=move |_| {
                        let Some(sheet) = sheet() else { return };
                        send(WorkbookCommand::SparklineUngroup { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at) });
                    }>"Ungroup"</button>
                </div>
                <button type="button" data-dnacalc="sparkline-delete" on:click=move |_| {
                    let Some(sheet) = sheet() else { return };
                    send(WorkbookCommand::SparklineDelete { sheet: Target::Sheet(sheet), revision: revision(), at: projected_cell(at) });
                }>"Delete sparkline"</button>
            </fieldset>
        })
    };
    view! {
        <details class="dc-clipboard-tools" name="worksheet-tools" data-dnacalc="sparkline-tools">
            <summary>"Sparklines"</summary>
            <fieldset>
                <legend>"Insert in the active cell"</legend>
                <label>"Data range "
                    <input data-dnacalc="sparkline-data" size="10" placeholder="A2:E2" prop:value=move || data.get() on:input=move |ev| data.set(event_target_value(&ev))/>
                </label>
                <select data-dnacalc="sparkline-new-kind" on:change=move |ev| kind.set(event_target_value(&ev))>
                    {KINDS.iter().map(|(label, value)| view! { <option value=*value>{*label}</option> }).collect_view()}
                </select>
                <button type="button" data-dnacalc="sparkline-insert" on:click=insert>"Insert"</button>
            </fieldset>
            {selected}
        </details>
    }
    .into_any()
}
