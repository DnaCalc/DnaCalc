//! Workbook ribbon controls projected by the add-in host.
use crate::wire::{
    AddinList, AddinRibbonAction, AddinRibbonContext, AddinRibbonControl, AddinRibbonKind,
    AddinRibbonSource, Request,
};
use leptos::prelude::*;
use crate::controller::Controller;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) fn controls(
    controller: Controller,
    list: RwSignal<AddinList>,
    error: RwSignal<String>,
    in_table: Memo<bool>,
    run: impl Fn(Request) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let selected = RwSignal::new(None::<(Option<AddinRibbonContext>, String, String)>);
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
                            group.controls.into_iter().map(move |control| control_view(controller, &group.source, control, run))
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
                            control_view(controller, &group.source, control, run)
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
    }
}

fn control_view(
    controller: Controller,
    source: &AddinRibbonSource,
    control: AddinRibbonControl,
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
                Request::PressCommandBar { token }
            }
        };
        run(request);
    };
    match kind {
        AddinRibbonKind::Button => view! {
            <button type="button" disabled=!enabled title=screentip
                data-dnacalc="addin-ribbon-button" data-control=id
                on:click=move |_| act(AddinRibbonAction::Click)>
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
            let commands = children.into_iter().map(|child| control_view(controller, source, child, run)).collect_view();
            view! {
                <details title=screentip data-dnacalc="addin-ribbon-menu" data-control=id>
                    <summary aria-disabled=!enabled on:click=move |event| {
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
