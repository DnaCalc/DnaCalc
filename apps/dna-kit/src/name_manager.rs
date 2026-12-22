//! Defined names over the workbook's inventory and the shared preview seam.

use crate::commands::CommandId;
use crate::dialog::{self, Commit, Family, Field, Kind, Spec, Tab, Target};
use crate::{Invocation, Live, Seam, Session, ViewCommand};
use calc_skin::grid::Key;
use calc_skin::{
    Batch, Change, InventoryItem, InventoryKind, ModelChange, ModelPropertyDiff, NameChange,
    NameScope, Revision, SourceRef, query,
};
use leptos::prelude::*;

pub const OPEN: &str = "classic.name-manager";
const CHANGE: &str = "classic.change-name";

#[derive(Clone)]
struct ExistingName {
    name: String,
    formula: String,
    comment: String,
    revision: Revision,
}

#[derive(Clone)]
struct Draft {
    name: String,
    formula: String,
    comment: String,
    scope: NameScope,
    existing: Option<ExistingName>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: String::new(),
            formula: String::new(),
            comment: String::new(),
            scope: NameScope::Workbook,
            existing: None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct NameManager {
    draft: RwSignal<Draft>,
}

pub static FAMILY: Family = Family {
    id: "name-manager",
    command: OPEN,
    label: "Name Manager",
    chords: &["Ctrl+F3"],
    when: "mode:ready",
    target,
    spec: |_| Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "",
        tabs: vec![Tab {
            id: "names",
            label: "Names",
            fields: vec![Field::new("name-manager.names", "", Kind::Custom)],
        }],
    },
    begin: |session, _| session.local::<NameManager>().draft.set(Draft::default()),
    poll: Family::ready,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: |session, _| session.local::<NameManager>().contents(session).into_any(),
    commit: |_, _| Ok(Commit::Nothing),
    done: Family::no_done,
    modal: true,
};

fn target(session: Session) -> Result<Target, String> {
    if let Ok(target) = Target::selection(session) {
        return Ok(target);
    }
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    let book = session.summary().ok_or("The workbook is unavailable.")?;
    let sheet = book
        .sheets
        .first()
        .ok_or("The workbook has no sheets.")?
        .sheet;
    Ok(Target {
        workbook: stamp.workbook,
        revision: stamp.model,
        sheet,
        areas: Vec::new(),
        active: Key(sheet.0, sheet.1, 1, 1),
    })
}

pub(crate) fn commands(view: &crate::view::Scope, session: Session) -> [ViewCommand; 1] {
    [ViewCommand::new(
        view,
        CHANGE,
        "Change a defined name",
        &[],
        move |invocation| {
            let (base, scope, change): (Revision, NameScope, NameChange) =
                serde_json::from_value(invocation.args.clone())
                    .map_err(|_| "The name change is incomplete.")?;
            let target = dialog::target(session)
                .filter(|target| {
                    dialog::open(session) == Some(FAMILY.id)
                        && session
                            .stamp()
                            .is_some_and(|stamp| stamp.workbook == target.workbook)
                })
                .ok_or("Open Name Manager for the current workbook.")?;
            let label = match change {
                NameChange::Define { .. } | NameChange::DefineFunction { .. } => "Define name",
                NameChange::Rename { .. } | NameChange::SetFormula { .. } => "Edit name",
                NameChange::Remove { .. } => "Delete name",
            };
            let draft = session.local::<NameManager>().draft;
            session.submit_then(
                Batch {
                    id: String::new(),
                    workbook: Some(target.workbook),
                    base: Some(base),
                    expects: vec![SourceRef::Workbook],
                    selection_seq: None,
                    label: Some(label.into()),
                    changes: vec![Change::Model(ModelChange::Name { scope, change })],
                },
                move || draft.set(Draft::default()),
            );
            Ok(())
        },
    )
            .args(crate::commands::Args::Any)
    .when("mode:ready && writable")]
}

impl NameManager {
    fn change(self, session: Session, remove: bool) {
        let draft = self.draft.get_untracked();
        if !remove && (draft.name.trim().is_empty() || draft.formula.trim().is_empty()) {
            dialog::say(session, "Enter a name and what it refers to.".into());
            return;
        }
        let Some(stamp) = session.stamp() else {
            return;
        };
        let (base, change) = match draft.existing {
            Some(existing) if remove => (
                existing.revision,
                NameChange::Remove {
                    name: existing.name,
                },
            ),
            Some(existing) if draft.name != existing.name => {
                if draft.formula != existing.formula || draft.comment != existing.comment {
                    session.refuse(calc_skin::Refusal::NotModelled {
                        owner: "dc-s2xup".into(),
                        what: "Renaming a name and changing its formula or comment in one edit. Save the changes separately.".into(),
                    });
                    return;
                }
                (
                    existing.revision,
                    NameChange::Rename {
                        name: existing.name,
                        to: draft.name,
                    },
                )
            }
            Some(existing) => (
                existing.revision,
                NameChange::SetFormula {
                    name: existing.name,
                    formula: draft.formula,
                    comment: (draft.comment != existing.comment).then_some(draft.comment),
                },
            ),
            None if remove => return,
            None => (
                stamp.model,
                NameChange::Define {
                    name: draft.name,
                    formula: draft.formula,
                    comment: (!draft.comment.is_empty()).then_some(draft.comment),
                },
            ),
        };
        let _ = session.run(&Invocation {
            command: CommandId::new(CHANGE),
            args: serde_json::json!((base, draft.scope, change)),
        });
    }

    fn contents(self, session: Session) -> impl IntoView {
        let filter = RwSignal::new(String::new());
        let inventory = session.watch(query::Inventory {
            kinds: vec![InventoryKind::Names],
        });
        on_cleanup(move || session.unwatch(inventory));
        let disabled = move || {
            !matches!(session.seam(), Seam::Idle)
                || session
                    .summary()
                    .is_some_and(|book| book.capabilities.read_only)
        };
        let save_on_enter = move |event: leptos::ev::KeyboardEvent| {
            if event.key() == "Enter"
                && !event.ctrl_key()
                && !event.alt_key()
                && !event.meta_key()
                && !event.is_composing()
                && !disabled()
            {
                event.stop_propagation();
                event.prevent_default();
                self.change(session, false);
            }
        };
        let rows = move || {
            let answer = match session.read(inventory) {
                Live::Ready(answer) => answer,
                Live::Refused(_) => {
                    return view! { <tr><td colspan="4">"Names are unavailable."</td></tr> }
                        .into_any();
                }
                _ => return view! { <tr><td colspan="4">"Loading names…"</td></tr> }.into_any(),
            };
            let query = filter.get().to_lowercase();
            let revision = answer.stamp.model;
            let mut items: Vec<_> = answer
                .body
                .into_iter()
                .filter_map(|item| {
                    let InventoryItem::Name {
                        scope,
                        name,
                        formula,
                        comment,
                        hidden: false,
                        ..
                    } = item
                    else {
                        return None;
                    };
                    name.to_lowercase()
                        .contains(&query)
                        .then_some((scope, name, formula, comment.unwrap_or_default()))
                })
                .collect();
            items.sort_by_cached_key(|(_, name, ..)| name.to_lowercase());
            if items.is_empty() {
                return view! { <tr><td colspan="4">"No matching names."</td></tr> }.into_any();
            }
            items.into_iter().map(|(scope, name, formula, comment)| {
                let scope_label = match &scope {
                    NameScope::Workbook => "Workbook".into(),
                    NameScope::Sheet(sheet) => session.summary().into_iter().flat_map(|book| book.sheets)
                        .find(|item| item.sheet == *sheet).map_or_else(|| "Worksheet".into(), |item| item.name),
                };
                let selected = Draft {
                    name: name.clone(), formula: formula.clone(), scope: scope.clone(),
                    comment: comment.clone(),
                    existing: Some(ExistingName {
                        comment: comment.clone(),
                        name: name.clone(), formula: formula.clone(), revision,
                    }),
                };
                view! {
                    <tr>
                        <td><button type="button"
                            on:click=move |_| self.draft.set(selected.clone())>{name}</button></td>
                        <td>{scope_label}</td>
                        <td><code>{formula}</code></td>
                        <td>{comment}</td>
                    </tr>
                }
            }).collect_view().into_any()
        };
        view! {
            <div class="dna-name-manager dna-dialog-fields"
                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                    if event.key() == "Enter" { event.stop_propagation(); }
                }>
                <div class="dna-name-manager-tools">
                    <label>"Filter names" <input type="search"
                        on:input=move |event| filter.set(event_target_value(&event))/></label>
                    <button type="button" disabled=disabled
                        on:click=move |_| self.draft.set(Draft::default())>"New"</button>
                    <button type="button" disabled=disabled data-command="edit.undo"
                        on:click=move |_| { let _ = session.command("edit.undo"); }>"Undo"</button>
                    <button type="button" disabled=disabled data-command="edit.redo"
                        on:click=move |_| { let _ = session.command("edit.redo"); }>"Redo"</button>
                </div>
                <div class="dna-name-manager-list">
                    <table data-dnacalc="name-manager-list">
                        <thead><tr><th scope="col">"Name"</th><th scope="col">"Scope"</th>
                            <th scope="col">"Refers to"</th><th scope="col">"Comment"</th></tr></thead>
                        <tbody>{rows}</tbody>
                    </table>
                </div>
                    <fieldset disabled=disabled>
                        <legend>{move || if self.draft.with(|draft| draft.existing.is_some()) {
                            "Edit name"
                        } else {
                            "New name"
                        }}</legend>
                        <label>"Name" <input type="text" required data-dnacalc="name-manager-name"
                            prop:value=move || self.draft.with(|draft| draft.name.clone())
                            on:keydown=save_on_enter
                            on:input=move |event| self.draft.update(|draft| draft.name = event_target_value(&event))/>
                        </label>
                        <label>"Scope" <select
                            prop:value=move || serde_json::to_string(&self.draft.get().scope).unwrap()
                            disabled=move || self.draft.with(|draft| draft.existing.is_some())
                            on:change=move |event| {
                                if let Ok(scope) = serde_json::from_str(&event_target_value(&event)) {
                                    self.draft.update(|draft| draft.scope = scope);
                                }
                            }>
                            <option value=serde_json::to_string(&NameScope::Workbook).unwrap()>"Workbook"</option>
                            {move || session.summary().into_iter().flat_map(|book| book.sheets)
                                .filter(|item| item.worksheet)
                                .map(|item| view! {
                                    <option value=serde_json::to_string(&NameScope::Sheet(item.sheet)).unwrap()>
                                        {item.name}
                                    </option>
                                }).collect_view()}
                        </select></label>
                        <label>"Refers to" <input type="text" required data-dnacalc="name-manager-formula"
                            prop:value=move || self.draft.with(|draft| draft.formula.clone())
                            on:keydown=save_on_enter
                            on:input=move |event| self.draft.update(|draft| draft.formula = event_target_value(&event))/>
                        </label>
                        <label>"Comment" <textarea maxlength="255" rows="2" data-dnacalc="name-manager-comment"
                            prop:value=move || self.draft.with(|draft| draft.comment.clone())
                            on:input=move |event| self.draft.update(|draft| draft.comment = event_target_value(&event))/>
                        </label>
                        <div class="dna-name-manager-tools">
                            <button type="button" data-dnacalc="name-manager-save" data-command=CHANGE
                                on:click=move |_| self.change(session, false)>"Save"</button>
                            <button type="button" data-command=CHANGE
                                disabled=move || self.draft.with(|draft| draft.existing.is_none())
                                on:click=move |_| self.change(session, true)>"Delete"</button>
                        </div>
                    </fieldset>
                {move || match session.seam() {
                    Seam::Review(preview) => Some(view! {
                        <section role="alert" aria-label="Review name change">
                            {preview.properties.into_iter().filter_map(|property| match property {
                                ModelPropertyDiff::DefinedName { before, after, .. } => {
                                    let text = |name: Option<calc_skin::DefinedNameText>| {
                                        name.map_or_else(|| "—".into(), |name| format!("{} {}", name.name, name.formula))
                                    };
                                    Some(view! { <p>{text(before)}" → "{text(after)}</p> })
                                }
                                _ => None,
                            }).collect_view()}
                            {preview.warnings.join(" · ")}
                            <button type="button" data-command="edit.apply-review"
                                on:click=move |_| { let _ = session.command("edit.apply-review"); }>"Apply"</button>
                            <button type="button" data-command="edit.cancel"
                                on:click=move |_| { let _ = session.command("edit.cancel"); }>"Cancel"</button>
                        </section>
                    }),
                    _ => None,
                }}
                <p role="status">{move || session.notice()}</p>
            </div>
        }
    }
}
