//! Workbook ribbon controls projected by the add-in host.
use crate::wire::{
    AddinList, AddinRibbonAction, AddinRibbonContext, AddinRibbonControl, AddinRibbonKind,
    AddinRibbonSource, Request,
};
use leptos::prelude::*;
use crate::controller::Controller;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy)]
enum Placement {
    Ribbon,
    Popup(u64),
    WorksheetMenu,
}

pub(crate) fn controls(
    controller: Controller,
    list: RwSignal<AddinList>,
    error: RwSignal<String>,
    in_table: Memo<bool>,
    run: impl Fn(Request) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let selected = RwSignal::new(None::<(Option<AddinRibbonContext>, String, String)>);
    let pointer = StoredValue::new(None::<(i32, i32)>);
    let position = window_event_listener(leptos::ev::mousemove, move |event| {
        pointer.set_value(Some((event.client_x(), event.client_y())));
    });
    let dismiss = window_event_listener(leptos::ev::keydown, move |event| {
        if event.key() == "Escape"
            && let Some(token) = list.with_untracked(|list| list.command_bar_popup.as_ref().map(|popup| popup.token))
        {
            event.prevent_default();
            run(Request::DismissCommandBarPopup { token });
        }
    });
    on_cleanup(move || {
        position.remove();
        dismiss.remove();
    });
    Effect::new(move |_| {
        if !in_table.get() && selected.get_untracked().is_some_and(|(context, _, _)| context.is_some()) {
            selected.set(None);
        }
    });
    let tabs = move || list.with(|list| {
        let in_table = in_table.get();
        list.ribbon.iter().filter(|tab| match tab.context {
            None => true,
            Some(AddinRibbonContext::Table) => in_table,
        }).cloned().collect::<Vec<_>>()
    });
    view! {
        <div class="dc-addin-ribbon" data-dnacalc="addin-ribbon"
            hidden=move || tabs().is_empty() && list.with(|list| list.quick_access.is_empty())>
            {move || {
                let controls = list.with(|list| list.quick_access.clone());
                (!controls.is_empty()).then(|| view! {
                    <div class="dc-addin-quick-access" data-dnacalc="addin-quick-access"
                        role="toolbar" aria-label="Quick Access Toolbar">
                        {controls.into_iter().flat_map(|group| {
                            group.controls.into_iter().map(move |control| control_view(controller, &group.source, control, Placement::Ribbon, run))
                        }).collect_view()}
                    </div>
                })
            }}
            {move || {
                let tabs = tabs();
                let tabs_empty = tabs.is_empty();
                let current = selected.get()
                    .filter(|(context, addin, id)| tabs.iter().any(|tab| &tab.context == context && &tab.addin == addin && &tab.id == id))
                    .or_else(|| tabs.first().map(|tab| (tab.context, tab.addin.clone(), tab.id.clone())));
                let tab_buttons = tabs.iter().map(|tab| {
                    let key = (tab.context, tab.addin.clone(), tab.id.clone());
                    let active = current.as_ref() == Some(&key);
                    view! {
                        <button type="button" aria-pressed=active
                            data-dnacalc="addin-ribbon-tab"
                            on:click=move |_| selected.set(Some(key.clone()))>
                            {tab.label.clone()}
                        </button>
                    }
                }).collect_view();
                let groups = tabs.into_iter().find(|tab| {
                    current.as_ref().is_some_and(|(context, path, id)| tab.context == *context && tab.addin == *path && tab.id == *id)
                }).map(|tab| {
                    tab.groups.into_iter().map(|group| {
                        let buttons = group.controls.into_iter().map(|control| {
                            control_view(controller, &group.source, control, Placement::Ribbon, run)
                        }).collect_view();
                        view! {
                            <fieldset data-dnacalc="addin-ribbon-group">
                                <legend>{group.label}</legend>
                                {buttons}
                            </fieldset>
                        }
                    }).collect_view()
                });
                view! {
                    {(!tabs_empty).then(|| view! { <nav aria-label="Add-in ribbon">{tab_buttons}</nav> })}
                    <div class="dc-addin-ribbon-groups">{groups}</div>
                    <div role="status" class="dc-addin-ribbon-error">{move || error.get()}</div>
                }
            }}
        </div>
        {move || list.with(|list| list.command_bar_popup.clone()).map(|popup| {
            let (pointer_x, pointer_y) = pointer.get_value().unwrap_or((16, 48));
            let x = popup.at.0.map_or(pointer_x, |x| x.saturating_sub(window().screen_x().ok().and_then(|value| value.as_f64()).unwrap_or_default() as i32));
            let y = popup.at.1.map_or(pointer_y, |y| y.saturating_sub(window().screen_y().ok().and_then(|value| value.as_f64()).unwrap_or_default() as i32));
            let token = popup.token;
            view! {
                <div class="dc-command-bar-popup-backdrop" aria-hidden="true"
                    on:click=move |_| run(Request::DismissCommandBarPopup { token })></div>
                <div class="dc-command-bar-popup" data-dnacalc="command-bar-popup"
                    role="menu" aria-label=popup.label
                    style:left=format!("clamp(0px, {x}px, max(0px, 100vw - 18rem))")
                    style:top=format!("clamp(0px, {}px, max(0px, 100vh - 12rem))", y.saturating_add(1))>
                    {popup.controls.into_iter().map(|control| {
                        control_view(controller, &AddinRibbonSource::CommandBars, control, Placement::Popup(token), run)
                    }).collect_view()}
                </div>
            }
        })}
    }
}

pub(crate) fn worksheet_controls(
    controller: Controller,
    list: RwSignal<AddinList>,
    run: impl Fn(Request) + Copy + Send + Sync + 'static,
) -> AnyView {
    (move || {
        let target = controller.context_menu.get().and_then(|menu| menu.target);
        let groups = list.with(|list| {
            list.worksheet_menus.iter()
                .filter(|menu| Some(menu.target) == target)
                .map(|menu| menu.group.clone())
                .collect::<Vec<_>>()
        });
        groups.into_iter().flat_map(|group| {
            group.controls.into_iter().map(move |control| {
                control_view(controller, &group.source, control, Placement::WorksheetMenu, run)
            })
        }).collect_view()
    }).into_any()
}

fn control_view(
    controller: Controller,
    source: &AddinRibbonSource,
    control: AddinRibbonControl,
    placement: Placement,
    run: impl Fn(Request) + Copy + Send + Sync + 'static,
) -> AnyView {
    let AddinRibbonControl {
        id,
        kind,
        label,
        enabled,
        screentip,
        children,
        items,
        pressed,
        selected,
        text,
    } = control;
    let button = source.clone();
    let control_id = id.clone();
    let menu_item = matches!(placement, Placement::WorksheetMenu).then_some("menuitem");
    let act = move |action| {
        let request = match &button {
            AddinRibbonSource::Workbook { path } => Request::AddinRibbonAction {
                path: path.clone(),
                control: control_id.clone(),
                action,
            },
            AddinRibbonSource::CommandBars => {
                let Ok(token) = control_id.parse() else {
                    return;
                };
                let opening = match placement {
                    Placement::Popup(token) => Some(token),
                    Placement::Ribbon | Placement::WorksheetMenu => None,
                };
                Request::PressCommandBar { token, opening }
            }
        };
        run(request);
    };
    match kind {
        AddinRibbonKind::Button | AddinRibbonKind::TableSort { .. } => view! {
            <button type="button"
                disabled=move || {
                    !enabled || (matches!(kind, AddinRibbonKind::TableSort { .. })
                        && controller.table_view().is_none())
                }
                title=screentip role=menu_item data-dnacalc="addin-ribbon-button" data-control=id
                on:click=move |_| match kind {
                    AddinRibbonKind::TableSort { descending } => controller.sort_table_column(descending),
                    _ => act(AddinRibbonAction::Click),
                }>
                {label}
            </button>
        }.into_any(),
        AddinRibbonKind::TableFilter => view! {
            <label title=screentip>
                <input type="checkbox"
                    disabled=move || !enabled || controller.table_view().is_none()
                    prop:checked=move || controller.table_view().is_some_and(|table| table.filter.is_some())
                    data-dnacalc="addin-ribbon-toggle" data-control=id
                    on:click=move |event| {
                        event.prevent_default();
                        controller.toggle_table_filter();
                    } />
                {label}
            </label>
        }.into_any(),
        AddinRibbonKind::Toggle => view! {
            <label title=screentip>
                <input type="checkbox" disabled=!enabled checked=pressed.unwrap_or(false)
                    data-dnacalc="addin-ribbon-toggle" data-control=id
                    on:change=move |event| act(AddinRibbonAction::Toggle(event_target_checked(&event))) />
                {label}
            </label>
        }.into_any(),
        AddinRibbonKind::Menu => {
            let commands = children.into_iter().map(|child| control_view(controller, source, child, placement, run)).collect_view();
            view! {
                <details title=screentip data-dnacalc="addin-ribbon-menu" data-control=id>
                    <summary role=menu_item aria-disabled=!enabled on:click=move |event| {
                        if !enabled {
                            event.prevent_default();
                        }
                    }>{label}</summary>
                    <div>{commands}</div>
                </details>
            }.into_any()
        }
        AddinRibbonKind::Combo | AddinRibbonKind::Text => {
            let mut identity = DefaultHasher::new();
            (source, &id).hash(&mut identity);
            let list_id = format!("addin-choice-{:x}", identity.finish());
            let suggestions = items.into_iter().map(|item| view! {
                <option value=item/>
            }).collect_view();
            let with_choices = kind == AddinRibbonKind::Combo;
            view! {
                <label title=screentip>
                    {label}
                    <input type="text" disabled=!enabled value=text.unwrap_or_default()
                        list=with_choices.then(|| list_id.clone())
                        data-dnacalc="addin-ribbon-text" data-control=id
                        on:change=move |event| act(AddinRibbonAction::Text(event_target_value(&event))) />
                    {with_choices.then(|| view! { <datalist id=list_id>{suggestions}</datalist> })}
                </label>
            }.into_any()
        }
        AddinRibbonKind::DropDown => {
            let options = items.into_iter().enumerate().map(|(index, item)| view! {
                <option value=index.to_string() selected=selected == Some(index)>{item}</option>
            }).collect_view();
            view! {
                <label title=screentip>
                    {label}
                    <select disabled=!enabled data-dnacalc="addin-ribbon-select" data-control=id
                        on:change=move |event| {
                            if let Ok(index) = event_target_value(&event).parse() {
                                act(AddinRibbonAction::Select(index));
                            }
                        }>
                        {options}
                    </select>
                </label>
            }.into_any()
        }
        AddinRibbonKind::Separator => view! { <hr/> }.into_any(),
    }
}
