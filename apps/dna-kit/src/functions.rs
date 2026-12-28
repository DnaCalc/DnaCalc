//! The worksheet functions in the Formulas tab's menus, and entering one of them in the cell that is being typed.

use crate::session::DraftInsertion;
use crate::dialogs::function_arguments::{self, Call};
use crate::{Seam, Session, ViewCommand};
use calc_skin::{FunctionList, FunctionSource, WorkbookId, query};
use calc_catalogue::{DeclarationRef, function_categories, named};
use dna_skin_runtime::Live;
use dna_skin_runtime::client::DRAWING_BUDGET;
use dna_skin_runtime::commands::Args;
use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use leptos::prelude::*;
use serde_json::{Value, json};
use std::sync::Arc;

pub const ENTER: &str = "classic.enter-function";
pub const RECENT: &str = "Recently Used";
/// What a menu's own entry gives [`ENTER`] before its category.
const CATEGORY: &str = "category:";
const KEPT: usize = 10;

/// The functions of the workbook on show that are not built in, as they were last told.
#[derive(Clone, Copy, Default)]
struct Known(RwSignal<Option<(WorkbookId, Arc<FunctionList>)>>);

/// The functions of add-ins, VBA code and LAMBDA names that a formula of the workbook can call. They are asked for while
/// `wanted` holds and kept afterwards, so that the next draft has them at once. None until the first answer.
pub fn known_functions(session: Session, wanted: impl Fn() -> bool + 'static) -> Signal<Option<Arc<FunctionList>>> {
    let known = session.local::<Known>().0;
    // A large add-in documents thousands of functions, and a busy computer takes its time over them.
    let watch = session.following_with_budget::<query::FunctionsOf>(DRAWING_BUDGET);
    Effect::new(move |_| {
        if let Live::Ready(answer) = watch.at(wanted().then_some(query::FunctionsOf {}))
            && let Some(stamp) = session.stamp()
            && known.with_untracked(|held| held.as_ref().is_none_or(|(workbook, list)| *workbook != stamp.workbook || **list != answer.body))
        {
            known.set(Some((stamp.workbook, Arc::new(answer.body))));
        }
    });
    Signal::derive(move || {
        let workbook = session.stamp()?.workbook;
        known.with(|held| held.as_ref().filter(|(of, _)| *of == workbook).map(|(_, list)| list.clone()))
    })
}

/// Keeps what a dialog was told, for [`enter`].
pub(crate) fn learn(session: Session, list: &FunctionList) {
    if let Some(stamp) = session.stamp() {
        session.local::<Known>().0.set(Some((stamp.workbook, Arc::new(list.clone()))));
    }
}

/// The functions entered last in this window, newest first. It begins with those of the AutoSum menu.
#[derive(Clone, Copy)]
pub(crate) struct Recent(pub RwSignal<Vec<String>>);

impl Default for Recent {
    fn default() -> Self {
        Self(RwSignal::new(["SUM", "AVERAGE", "COUNT", "MAX", "MIN"].map(String::from).to_vec()))
    }
}

/// The functions of a category by name, or of [`RECENT`].
pub(crate) fn of(category: &str, recent: &[String]) -> Vec<DeclarationRef> {
    if category == RECENT {
        return recent.iter().filter_map(|name| named(name)).collect();
    }
    function_categories().find(|one| one.name == category).map(|one| one.functions().collect()).unwrap_or_default()
}

fn category(node: &CommandNode) -> Option<&str> {
    (node.command.as_deref() == Some(ENTER)).then(|| node.args.as_str()?.strip_prefix(CATEGORY)).flatten()
}

pub(crate) fn holds(tree: &[CommandNode]) -> bool {
    tree.iter().any(|node| category(node).is_some() || holds(&node.children))
}

/// The tree with the functions of a category in place of the entry that names it.
pub(crate) fn with_functions(tree: &[CommandNode], recent: &[String]) -> Vec<CommandNode> {
    tree.iter().map(|node| {
        let mut node = node.clone();
        node.children = with_functions(&node.children, recent);
        if let Some((place, name)) = node.children.iter().enumerate().find_map(|(place, child)| Some((place, category(child)?.to_owned()))) {
            let functions = of(&name, recent).into_iter().map(|function| CommandNode {
                command: Some(ENTER.into()),
                args: Value::String(function.spelling().into()),
                ..CommandNode::of(&format!("{}.{}", node.id, function.spelling()), NodeKind::Button, function.spelling())
            });
            node.children.splice(place..=place, functions);
        }
        node
    }).collect()
}

/// Begins a call of `function` at the caret of the draft, or in the active cell. Function Arguments asks for its
/// arguments; a call that it has no boxes for is left open in the draft.
pub(crate) fn enter(session: Session, draft: Option<DraftInsertion>, function: &str) -> Result<(), String> {
    let own = session.local::<Known>().0.with_untracked(|known| {
        known.as_ref()?.1.functions.iter().find(|one| one.name.eq_ignore_ascii_case(function)).cloned()
    });
    let (name, alone) = match named(function) {
        Some(function) => (function.spelling().to_owned(), function.arity().max == 0),
        // A function whose author said nothing of its arguments may take some.
        None => own.map(|own| (own.name, own.arguments.is_empty() && own.source != FunctionSource::Addin))
            .ok_or("Choose a worksheet function.")?,
    };
    let asks = !alone && function_arguments::asks(&name);
    let typed = draft.as_ref().and_then(|draft| draft.place(session)).filter(|(_, text, _)| asks && (text.is_empty() || text.starts_with('=')));
    let call = if alone { format!("{name}()") } else { format!("{name}(") };
    match (draft, typed) {
        (_, Some((at, text, (from, to)))) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            let part = |units: &[u16]| String::from_utf16_lossy(units);
            let before = if text.is_empty() { "=".to_owned() } else { part(&units[..from]) };
            let call = Call { name: name.clone(), before, after: part(&units[to..]), arguments: Vec::new() };
            function_arguments::open(session, at, call, Some(text))?;
        }
        (None, _) if asks => {
            let at = session.active().ok_or("Select a worksheet cell.")?;
            let call = Call { name: name.clone(), before: "=".into(), ..Call::default() };
            function_arguments::open(session, at, call, None)?;
        }
        (Some(draft), _) => {
            let empty = session.edit().is_some_and(|edit| edit.text.is_empty());
            draft.insert(session, &if empty { format!("={call}") } else { call })?;
        }
        (None, _) => {
            let at = session.active().ok_or("Select a worksheet cell.")?;
            session.begin_edit(at, Some(format!("={call}")));
        }
    }
    session.local::<Recent>().0.update(|recent| {
        recent.retain(|one| *one != name);
        recent.insert(0, name);
        recent.truncate(KEPT);
    });
    Ok(())
}

pub(crate) fn command(view: &crate::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, ENTER, "Insert a Function", &[], move |invocation| {
        let name = invocation.args.as_str().unwrap_or_default();
        if let Some(category) = name.strip_prefix(CATEGORY) {
            return crate::dialogs::insert_function::open_at(session, category);
        }
        if !matches!(session.seam(), Seam::Idle) {
            return Err("Finish the current edit first.".into());
        }
        enter(session, session.draft_insertion(), name)
    })
    .when(crate::dialogs::insert_function::WHEN)
    .args(Args::Schema(json!({ "type": "string" })))
}
