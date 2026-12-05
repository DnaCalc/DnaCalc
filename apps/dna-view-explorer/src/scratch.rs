//! The standalone Explorer's explicit worksheet context.

use calc_skin::address::{column_letters, parse_address};
use calc_skin::ScratchSheet;
use dna_formula_ui::formula_field::{FormulaAssist, PointClick};
use leptos::prelude::*;

#[component]
pub(crate) fn Worksheet(
    sheet: RwSignal<Option<ScratchSheet>>,
    assist: FormulaAssist,
    on_edit: Callback<()>,
) -> impl IntoView {
    let active = move || sheet.with(Option::is_some);
    let origin = Memo::new(move |_| {
        sheet.with(|value| {
            value.as_ref().and_then(|value| parse_address(&value.formula_cell))
        })
    });
    Effect::new(move |_| {
        assist.disable_point_mode();
        if let Some(position) = origin.get() {
            assist.enable_worksheet_pointing(move || position);
        }
    });
    view! {
        <section class="dna-fe-section" aria-label="Scratch worksheet">
            <Show when=active fallback=move || view! {
                <button type="button" data-skin0="scratch-mode" on:click=move |_| {
                    sheet.set(Some(ScratchSheet::default()));
                    on_edit.run(());
                }>"Start scratch worksheet"</button>
            }>
                <label>"Formula cell"
                    <input data-skin0="scratch-formula-cell"
                        prop:value=move || sheet.with(|value| value.as_ref().map(|value| value.formula_cell.clone()).unwrap_or_default())
                        on:input=move |event| {
                            if let Some(value) = sheet.write().as_mut() {
                                value.formula_cell = event_target_value(&event);
                            }
                            on_edit.run(());
                        }/>
                </label>
                <div class="dna-fe-scratch-scroll">
                    <table class="dna-fe-scratch-grid">
                        <caption>{move || sheet.with(|value| value.as_ref().map(|value| value.sheet.clone()).unwrap_or_default())}</caption>
                        <thead><tr>
                            <td></td>
                            {(1..=ScratchSheet::COLUMNS).map(|column| view! {
                                <th scope="col">{column_letters(column)}</th>
                            }).collect_view()}
                        </tr></thead>
                        <tbody>
                            {(1..=ScratchSheet::ROWS).map(move |row| view! {
                                <tr><th scope="row">{row}</th>
                                    {(1..=ScratchSheet::COLUMNS).map(move |column| {
                                        let index = ((row - 1) * ScratchSheet::COLUMNS + column - 1) as usize;
                                        let address = format!("{}{row}", column_letters(column));
                                        view! {
                                            <td class:dna-fe-scratch-pointed=move || {
                                                assist.pointed_cells().is_some_and(|(first_row, first_column, last_row, last_column)| {
                                                    (first_row..=last_row).contains(&row)
                                                        && (first_column..=last_column).contains(&column)
                                                })
                                            }>
                                                <input aria-label=address.clone() data-scratch-cell=address
                                                prop:value=move || sheet.with(|value| {
                                                    value.as_ref().and_then(|value| value.cells.get(index)).cloned().unwrap_or_default()
                                                })
                                                on:mousedown=move |event: leptos::ev::MouseEvent| {
                                                    if event.button() != 0 || event.ctrl_key() || event.meta_key() || event.alt_key() {
                                                        return;
                                                    }
                                                    let gesture = if event.shift_key() { PointClick::Extend } else { PointClick::Replace };
                                                    if assist.point_click(row, column, gesture) {
                                                        event.prevent_default();
                                                    }
                                                }
                                                on:input=move |event| {
                                                    if let Some(value) = sheet.write().as_mut() {
                                                        if index >= value.cells.len() {
                                                            value.cells.resize(index + 1, String::new());
                                                        }
                                                        value.cells[index] = event_target_value(&event);
                                                    }
                                                    on_edit.run(());
                                                }/>
                                            </td>
                                        }
                                    }).collect_view()}
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
            </Show>
        </section>
    }
}
