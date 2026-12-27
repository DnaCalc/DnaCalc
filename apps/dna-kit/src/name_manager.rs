//! Defined names over the workbook's inventory and the shared preview seam.

use crate::commands::CommandId;
use crate::dialog::piece::{BOX, BUTTON, GAP, Piece, known, picked, typed};
use crate::dialog::{self, Commit, Family, Field, Kind, Own, Spec, Tab, Target};
use crate::{Invocation, Live, Seam, Session, ViewCommand, Watch};
use calc_skin::grid::Key;
use calc_skin::{
    Batch, Change, InventoryItem, InventoryKind, ModelChange, ModelPropertyDiff, NameChange,
    NameScope, Revision, SourceRef, query,
};
use dna_forms::{Choose, Event, Kind as Drawn, Value as Shown};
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
    filter: RwSignal<String>,
    read: RwSignal<Option<Watch<query::Inventory>>>,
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
            fields: vec![Field::new("name-manager.names", "", Kind::Own(&PARTS))],
        }],
    },
    begin: |session, _| {
        let manager = session.local::<NameManager>();
        manager.draft.set(Draft::default());
        manager.filter.set(String::new());
        manager.read.set(Some(session.watch(query::Inventory { kinds: vec![InventoryKind::Names] })));
    },
    poll: Family::ready,
    end: |session| {
        if let Some(watch) = session.local::<NameManager>().read.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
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

    fn unavailable(session: Session) -> bool {
        !matches!(session.seam(), Seam::Idle) || session.summary().is_some_and(|book| book.capabilities.read_only)
    }

    /// The names that the filter leaves, in the order of the alphabet.
    fn listed(self, session: Session) -> Live<Vec<Draft>> {
        let answer = match self.read.get().map(|watch| session.read(watch)) {
            Some(Live::Ready(answer)) => answer,
            Some(Live::Refused(reason)) => return Live::Refused(reason),
            _ => return Live::Loading,
        };
        let (query, revision) = (self.filter.get().to_lowercase(), answer.stamp.model);
        let mut names: Vec<_> = answer.body.into_iter().filter_map(|item| match item {
            InventoryItem::Name { scope, name, formula, comment, hidden: false, .. } if name.to_lowercase().contains(&query) => {
                let comment = comment.unwrap_or_default();
                let existing = ExistingName { name: name.clone(), formula: formula.clone(), comment: comment.clone(), revision };
                Some(Draft { name, formula, comment, scope, existing: Some(existing) })
            }
            _ => None,
        }).collect();
        names.sort_by_cached_key(|draft| draft.name.to_lowercase());
        Live::Ready(names)
    }
}

/// Where a name can be known: in the whole workbook, or on one worksheet.
fn scopes(session: Session) -> Vec<(NameScope, String)> {
    let sheets = session.summary().into_iter().flat_map(|book| book.sheets).filter(|sheet| sheet.worksheet);
    std::iter::once((NameScope::Workbook, "Workbook".to_owned()))
        .chain(sheets.map(|sheet| (NameScope::Sheet(sheet.sheet), sheet.name)))
        .collect()
}

static PARTS: Own = Own {
    hear: |session, event| {
        let manager = session.local::<NameManager>();
        if let Some((id, text)) = typed(event) {
            match id {
                "filter" => manager.filter.set(text.to_owned()),
                "name" => manager.draft.update(|draft| draft.name = text.to_owned()),
                "formula" => manager.draft.update(|draft| draft.formula = text.to_owned()),
                "comment" => manager.draft.update(|draft| draft.comment = text.to_owned()),
                _ => {}
            }
        } else if let Some((id, row)) = picked(event) {
            if id == "scope" {
                if let Some((scope, _)) = untrack(|| scopes(session)).into_iter().nth(row) {
                    manager.draft.update(|draft| draft.scope = scope);
                }
            } else if let Live::Ready(names) = untrack(|| manager.listed(session))
                && let Some(draft) = names.into_iter().nth(row)
            {
                manager.draft.set(draft);
            }
        } else if let Event::Pressed { id } = event {
            let command = match id.as_str() {
                "new" => return manager.draft.set(Draft::default()),
                "save" => return manager.change(session, false),
                "delete" => return manager.change(session, true),
                "undo" => "edit.undo",
                "redo" => "edit.redo",
                "apply" => "edit.apply-review",
                _ => "edit.cancel",
            };
            let _ = session.command(command);
        }
    },
    enter: |session, id| {
        if matches!(id, "name" | "formula") && !untrack(|| NameManager::unavailable(session)) {
            session.local::<NameManager>().change(session, false);
        }
        matches!(id, "name" | "formula" | "filter" | "scope" | "rows")
    },
    ..Own::drawn(draw)
};

fn draw(session: Session) -> Piece {
    const WIDTHS: [f64; 4] = [110., 80., 160., 110.];
    const FIELDS: f64 = 60.;
    let width = WIDTHS.iter().sum::<f64>() + dna_forms::SCROLL_BAR + 6.;
    let mut piece = Piece { width, ..Piece::default() };
    let manager = session.local::<NameManager>();
    let (draft, usable) = (manager.draft.get(), !NameManager::unavailable(session));
    let scopes = scopes(session);
    let text = Drawn::Text { lines: false, secret: false, locked: false, most: 0 };

    piece.text("filter label", "Filter names", 0., 4., false, 80.);
    let filter = piece.put("filter", text.clone(), FIELDS, 1., 150., BOX);
    filter.value = Shown::Text(manager.filter.get());
    filter.marks = known("name-manager-filter");
    filter.marks.push(("aria-label".into(), "Filter names".into()));
    let mut x = 230.;
    for (id, caption, command) in [("new", "New", ""), ("undo", "Undo", "edit.undo"), ("redo", "Redo", "edit.redo")] {
        let button = piece.button(id, caption, &mut x, 0.);
        button.enabled = usable;
        if !command.is_empty() {
            button.marks = vec![("data-command".into(), command.into())];
        }
    }

    let mut x = 3.;
    for (name, width) in ["Name", "Scope", "Refers to", "Comment"].into_iter().zip(WIDTHS) {
        piece.text(format!("heading {name}"), name, x, 26., true, width);
        x += width;
    }
    let names = manager.listed(session);
    let says = match &names {
        Live::Ready(names) if names.is_empty() => "No matching names.",
        Live::Ready(_) => "",
        Live::Refused(_) => "Names are unavailable.",
        _ => "Loading names…",
    };
    if let (Live::Ready(names), "") = (names, says) {
        let known_as = |draft: &Draft| draft.existing.as_ref().map(|existing| (existing.name.clone(), draft.scope.clone()));
        let chosen = known_as(&draft);
        let kind = Drawn::List { columns: WIDTHS.to_vec(), choose: Choose::One, marks: false };
        let list = piece.put("rows", kind, 0., 40., width, dna_forms::list_height(12));
        list.value = Shown::Rows(names.iter().position(|one| chosen.is_some() && known_as(one) == chosen).into_iter().collect());
        list.items = names.iter().map(|one| {
            let scope = scopes.iter().find(|(scope, _)| *scope == one.scope).map_or("Worksheet", |(_, name)| name);
            vec![one.name.clone(), scope.to_owned(), one.formula.clone(), one.comment.clone()]
        }).collect();
        list.row_marks = list.items.iter().map(|row| {
            ["data-name", "data-scope", "data-formula", "data-comment"].into_iter().map(str::to_owned).zip(row.iter().cloned()).collect()
        }).collect();
        list.marks = known("name-manager-list");
        list.marks.push(("aria-label".into(), "Names".into()));
    } else {
        piece.text("says", says, 3., 44., false, width).marks = known("name-manager-list");
    }

    let top = 172.;
    let group = piece.put("edited", Drawn::Group, 0., top, width, 116.);
    group.caption = if draft.existing.is_some() { "Edit name" } else { "New name" }.into();
    let line = |id: &str, label: &str, y: f64, kind: Drawn, height: f64, value: Shown, piece: &mut Piece| {
        piece.text(format!("{id} label"), label, 8., top + y + 3., false, 70.);
        let field = piece.put(id, kind, 8. + FIELDS, top + y, 300., height);
        field.value = value;
        field.enabled = usable;
        field.marks = known(&format!("name-manager-{id}"));
        field.marks.push(("aria-label".into(), label.into()));
    };
    line("name", "Name", 12., text.clone(), BOX, Shown::Text(draft.name.clone()), &mut piece);
    let scope = scopes.iter().position(|(scope, _)| *scope == draft.scope);
    line("scope", "Scope", 32., Drawn::Drop, BOX, Shown::Rows(scope.into_iter().collect()), &mut piece);
    let field = piece.controls.last_mut().expect("the scope was placed");
    field.items = scopes.iter().map(|(_, name)| vec![name.clone()]).collect();
    field.enabled = usable && draft.existing.is_none();
    line("formula", "Refers to", 52., text, BOX, Shown::Text(draft.formula.clone()), &mut piece);
    let comment = Drawn::Text { lines: true, secret: false, locked: false, most: 255 };
    line("comment", "Comment", 72., comment, 36., Shown::Text(draft.comment.clone()), &mut piece);
    for (id, caption, y) in [("save", "Save", 12.), ("delete", "Delete", 12. + BUTTON + GAP)] {
        let button = piece.button(id, caption, &mut 380., top + y);
        button.enabled = usable && (id == "save" || draft.existing.is_some());
        button.marks = known(&format!("name-manager-{id}"));
        button.marks.push(("data-command".into(), CHANGE.into()));
    }

    let mut y = top + 122.;
    if let Seam::Review(preview) = session.seam() {
        let says = |name: Option<calc_skin::DefinedNameText>| name.map_or_else(|| "—".into(), |name| format!("{} {}", name.name, name.formula));
        let mut lines: Vec<_> = preview.properties.into_iter().filter_map(|property| match property {
            ModelPropertyDiff::DefinedName { before, after, .. } => Some(format!("{} → {}", says(before), says(after))),
            _ => None,
        }).collect();
        lines.extend((!preview.warnings.is_empty()).then(|| preview.warnings.join(" · ")));
        let review = piece.text("review", &lines.join("\n"), 0., y, false, width);
        review.marks = vec![("role".into(), "alert".into()), ("aria-label".into(), "Review name change".into())];
        y += review.place.h + 4.;
        let mut x = 0.;
        for (id, caption, command) in [("apply", "Apply", "edit.apply-review"), ("cancel", "Cancel", "edit.cancel")] {
            piece.button(id, caption, &mut x, y).marks = vec![("data-command".into(), command.into())];
        }
        y += BUTTON + GAP;
    }
    piece.text("notice", &session.notice(), 0., y, false, width).marks = vec![("role".into(), "status".into())];
    piece
}
