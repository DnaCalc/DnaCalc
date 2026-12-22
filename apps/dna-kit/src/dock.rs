//! Side panels: what can be docked, where each one is, and the commands that move it.
//!
//! A panel is an instrument a view or a tool brings, or a registered page. Its placement is kept here by the
//! panel's identity, so every surface that shows it (the shell's side areas, a layout's `panel` block) and
//! every command agree on the side. A skin may place a panel too; a person's move or close of such a panel
//! lasts until another skin takes over. A page a workbook brings stays placed while that workbook is open.

use crate::commands::{Args, CommandId, Invocation};
use crate::page::input;
use crate::page::{PageAccess, PageRenderer};
use crate::view::{Definition, InstalledBlocks, PanelSpec, PartContext};
use crate::{Session, ViewCommand};
use calc_skin::{Page, WorkbookId};
use dna_skin_runtime::blocks::{BlockFocus, BlockSpec, Cardinality, Region, props};
use leptos::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const PLACE: &str = "dock.place";
pub const CLOSE: &str = "dock.close";

/// The shell's shared panel positions. A panel is shown in one of them at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockSide {
    Right,
    Bottom,
}

impl DockSide {
    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Right => Self::Bottom,
            Self::Bottom => Self::Right,
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Right, Self::Bottom].into_iter().find(|side| side.label() == name)
    }
}

/// An instrument that can be docked beside the view on stage.
#[derive(Clone)]
pub struct DockSpec {
    /// The identity its placement is kept under, and the name a skin or a layout places it by.
    pub id: String,
    /// The command that opens it.
    pub command: String,
    pub label: String,
    /// Draws the panel in one of the shell's sides, or nothing while it is not there.
    pub mount: Rc<dyn Fn(Session, DockSide) -> AnyView>,
    /// A panel that the operator or a macro can show by its published name.
    pub panel: Option<PanelSpec>,
    /// Its placement is kept here, so it can be on either side. A panel that is not movable keeps its own
    /// open state and stays on the right.
    pub movable: bool,
}

/// A page the installation brings. What it may do is decided here, by the installation, and never by the
/// page or by the layout that places it.
#[derive(Clone)]
pub struct PageSpec {
    pub id: String,
    pub title: String,
    pub access: PageAccess,
    /// Reads the page's declaration. It is read again when a signal it uses changes.
    pub load: Rc<dyn Fn(Session) -> Result<Page, String>>,
}

impl PageSpec {
    /// The place its panel is mounted in: its drafts are kept under this name.
    pub fn place(&self) -> String {
        place_of(&self.id)
    }

    /// The command that opens and closes its panel.
    pub fn command(&self) -> String {
        format!("panel.{}", self.id)
    }
}

fn place_of(id: &str) -> String {
    format!("panel:{id}")
}

pub use dna_skin_runtime::blocks::is_reserved;

/// Where a panel is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub side: DockSide,
    /// The width its skin gives it on the right.
    pub width: Option<u16>,
    /// A skin placed it, so it shows what the skin names rather than the whole instrument.
    pub by_skin: bool,
}

impl Placed {
    /// The panel's width style on this side.
    pub fn width_style(self) -> Option<String> {
        self.width.filter(|_| self.side == DockSide::Right).map(|width| format!("{width}px"))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Own {
    side: DockSide,
    /// Set for a page of this workbook: another workbook's page of the same name is not open because this
    /// one was.
    workbook: Option<WorkbookId>,
}

#[derive(Clone, Default)]
struct Placements {
    own: BTreeMap<String, Own>,
    /// What a person did with a panel the skin of this revision places.
    over: BTreeMap<String, (u64, Option<DockSide>)>,
}

#[derive(Clone, Copy, Default)]
struct State(RwSignal<Placements>);

/// Where every panel is.
pub(crate) struct Panels(Placements);

pub(crate) fn panels(session: Session) -> Panels {
    Panels(session.local::<State>().0.get_untracked())
}

pub(crate) fn put_back(session: Session, panels: Panels) {
    session.local::<State>().0.set(panels.0);
}

/// Where the panel is, or `None` while it is closed.
pub fn placed(session: Session, id: &str) -> Option<Placed> {
    let state = session.local::<State>().0;
    if let Some((revision, side, width)) = session.skin_panel(id) {
        let side = state.with(|known| {
            known.over.get(id).filter(|(chosen, _)| *chosen == revision).map_or(Some(side), |(_, side)| *side)
        });
        return side.map(|side| Placed { side, width, by_skin: true });
    }
    let own = state.with(|known| known.own.get(id).copied())?;
    let here = own.workbook.is_none_or(|workbook| session.stamp().is_some_and(|stamp| stamp.workbook == workbook));
    here.then_some(Placed { side: own.side, width: None, by_skin: false })
}

/// Shows the panel on a side, or closes it. A page that closes loses what was typed in it and not applied; a
/// page that moves keeps it.
pub fn place(session: Session, id: &str, side: Option<DockSide>) {
    let state = session.local::<State>().0;
    let skin = untrack(|| session.skin_panel(id));
    let workbook = (!session.docks().iter().any(|dock| dock.id == id))
        .then(|| untrack(|| session.stamp()).map(|stamp| stamp.workbook))
        .flatten();
    state.update(|known| match (skin, side) {
        (Some((revision, ..)), side) => {
            known.over.insert(id.to_owned(), (revision, side));
        }
        (None, Some(side)) => {
            known.own.insert(id.to_owned(), Own { side, workbook });
        }
        (None, None) => {
            known.own.remove(id);
        }
    });
    if side.is_none() {
        input::discard(session, &place_of(id));
    }
}

/// Opens a closed panel on the right and closes an open one.
pub fn toggle(session: Session, id: &str) {
    let open = untrack(|| placed(session, id)).is_some();
    place(session, id, (!open).then_some(DockSide::Right));
}

/// The panel a command names: an installed one that can move, or a page of the open workbook.
fn movable(session: Session, invocation: &Invocation) -> Result<String, String> {
    let id = invocation.args.get("panel").and_then(serde_json::Value::as_str).ok_or("Choose a panel")?;
    match session.docks().iter().find(|dock| dock.id == id) {
        Some(dock) if dock.movable => {}
        Some(dock) => return Err(format!("{} stays on the right", dock.label)),
        None if untrack(|| session.skin_pages()).contains_key(id) => {}
        None => return Err(format!("There is no panel {id}")),
    }
    Ok(id.to_owned())
}

pub(crate) fn commands(session: Session, pages: &[PageSpec]) -> Vec<ViewCommand> {
    let mut commands = vec![
        ViewCommand::global(PLACE, "Place a panel", &[], move |invocation| {
            let id = movable(session, invocation)?;
            let side = invocation.args.get("side").and_then(serde_json::Value::as_str).and_then(DockSide::named)
                .ok_or("Choose the right or the bottom side")?;
            place(session, &id, Some(side));
            Ok(())
        })
        .args(Args::Schema(json!({
            "type": "object", "additionalProperties": false, "required": ["panel", "side"],
            "properties": { "panel": { "type": "string" }, "side": { "type": "string", "enum": ["right", "bottom"] } },
        }))),
        ViewCommand::global(CLOSE, "Close a panel", &[], move |invocation| {
            place(session, &movable(session, invocation)?, None);
            Ok(())
        })
        .args(Args::Schema(json!({
            "type": "object", "additionalProperties": false, "required": ["panel"],
            "properties": { "panel": { "type": "string" } },
        }))),
    ];
    commands.extend(pages.iter().map(|page| {
        let id = page.id.clone();
        let mut command = ViewCommand::global("panel.page", "", &[], move |_| {
            toggle(session, &id);
            Ok(())
        });
        command.spec.id = CommandId::from(page.command().as_str());
        command.spec.label = page.title.clone().into();
        command
    }));
    commands
}

/// The buttons that move a placed panel to the other side and close it.
pub fn controls(session: Session, id: &str, side: DockSide) -> impl IntoView + use<> {
    let button = |command: &'static str, label: &'static str, args: serde_json::Value| view! {
        <button type="button" data-command=command on:click=move |_| {
            let _ = session.run(&Invocation { command: CommandId::new(command), args: args.clone() });
        }>{label}</button>
    };
    view! {
        <div class="dna-dock-controls">
            {button(PLACE, "Move panel", json!({ "panel": id, "side": side.other().label() }))}
            {button(CLOSE, "Close panel", json!({ "panel": id }))}
        </div>
    }
}

/// The panel of a registered page.
pub(crate) fn page_dock(page: PageSpec) -> DockSpec {
    let mounted = page.clone();
    DockSpec {
        command: page.command(),
        id: page.id,
        label: page.title,
        mount: Rc::new(move |session, side| page_panel(session, mounted.clone(), side)),
        panel: None,
        movable: true,
    }
}

fn page_panel(session: Session, page: PageSpec, side: DockSide) -> AnyView {
    let id = page.id.clone();
    let here = Memo::new(move |_| placed(session, &id).filter(|placed| placed.side == side));
    let page = StoredValue::new_local(page);
    view! {
        <Show when=move || here.with(Option::is_some)>
            <aside class="dna-page-panel" data-dnacalc="page-panel" data-panel=page.with_value(|page| page.id.clone())
                data-panel-side=side.label() aria-label=page.with_value(|page| page.title.clone())
                style:width=move || here.get().and_then(Placed::width_style)>
                {controls(session, &page.with_value(|page| page.id.clone()), side)}
                {page.with_value(|page| mount_page(session, page.place(), page, false))}
            </aside>
        </Show>
    }
    .into_any()
}

/// A registered page in a named place. `read_only` can take the page's input away here; nothing can give a
/// page more than its registration does.
fn mount_page(session: Session, place: String, page: &PageSpec, read_only: bool) -> AnyView {
    let access = if read_only { PageAccess::Read } else { page.access };
    let load = StoredValue::new_local(page.load.clone());
    let document = Memo::new(move |_| {
        let page = load.with_value(|load| load(session))?;
        session.validate_page(&page).map(|()| page)
    });
    (move || match document.get() {
        Ok(page) => {
            let input = input::open(session, &place, &page, access);
            let footer = input.and_then(|_| input::footer(session, place.clone(), &page));
            view! { <PageRenderer session document=page input=input/>{footer} }.into_any()
        }
        Err(reason) => view! { <p role="alert">{reason}</p> }.into_any(),
    })
    .into_any()
}

fn text(part: &PartContext, name: &str) -> Option<String> {
    part.props.get(name).and_then(serde_json::Value::as_str).map(str::to_owned)
}

fn unavailable(what: &str, name: Option<String>) -> AnyView {
    let name = name.map(|name| format!(" {name}")).unwrap_or_default();
    view! { <p role="status">{format!("The {what}{name} is not installed.")}</p> }.into_any()
}

/// A registered page, or a page of the open workbook, which is only ever shown to read.
fn page_block(part: PartContext) -> AnyView {
    let session = part.session;
    let name = text(&part, "page");
    let read_only = part.props.get("read_only").and_then(serde_json::Value::as_bool).unwrap_or(false);
    let place = format!("page:{}", part.id);
    let registered = name.as_ref().and_then(|name| session.registered_page(name));
    if let Some(page) = registered {
        let closing = place.clone();
        on_cleanup(move || input::discard(session, &closing));
        return mount_page(session, place, &page, read_only);
    }
    let Some(name) = name else { return unavailable("page", None) };
    let page = PageSpec {
        id: name.clone(),
        title: part.label,
        access: PageAccess::Read,
        load: Rc::new(move |session| {
            session.skin_pages().remove(&name).ok_or_else(|| format!("The page {name} is not installed."))
        }),
    };
    mount_page(session, place, &page, true)
}

/// A block placed by its name alone, as a view names the parts of its bridge.
pub fn named_block(session: Session, id: &str) -> AnyView {
    match session.block_mount(id) {
        Some(mount) => mount(PartContext {
            session, id: id.to_owned(), label: id.to_owned(), bind: BTreeMap::new(), props: BTreeMap::new(),
        }),
        None => unavailable("block", Some(id.to_owned())),
    }
}

/// One block of an installed view. A page is the view's own, and what is typed in it is kept under the view.
/// Any other block is mounted as it is anywhere else.
pub fn view_block(view: &Definition, block: &str, part: PartContext) -> AnyView {
    if block != "page" {
        return match part.session.block_mount(block) {
            Some(mount) => mount(part),
            None => unavailable("block", Some(block.to_owned())),
        };
    }
    let Some((name, page)) = text(&part, "page").and_then(|name| view.manifest.pages.get_key_value(&name)) else {
        return unavailable("page", text(&part, "page"));
    };
    let read_only = part.props.get("read_only").and_then(serde_json::Value::as_bool).unwrap_or(false);
    let held = page.clone();
    let page = PageSpec {
        id: name.clone(),
        title: page.title.clone(),
        access: PageAccess::Input,
        load: Rc::new(move |_| Ok(held.clone())),
    };
    mount_page(part.session, input::view_place(view.id(), &part.id), &page, read_only)
}

/// One side of a layout. It shows the named panel while the panel is on that side, and gives a panel that is
/// nowhere yet its first place.
fn panel_block(part: PartContext) -> AnyView {
    let session = part.session;
    let name = text(&part, "panel");
    let side = text(&part, "side").as_deref().and_then(DockSide::named).unwrap_or(DockSide::Right);
    let Some(dock) = session.docks().iter().find(|dock| Some(&dock.id) == name.as_ref()).cloned() else {
        return unavailable("panel", name);
    };
    if dock.movable && untrack(|| placed(session, &dock.id)).is_none() {
        place(session, &dock.id, Some(side));
    }
    let width = part.props.get("width").and_then(serde_json::Value::as_u64)
        .filter(|_| side == DockSide::Right).map(|width| format!("{width}px"));
    view! {
        <div class="dna-panel-slot" data-panel-slot=dock.id.clone() style:width=width>{(dock.mount)(session, side)}</div>
    }
    .into_any()
}

/// The blocks that mount pages, panels and dialogs. None of them goes inside a page: a page that held a page
/// could hold itself.
pub fn block_specs() -> [BlockSpec; 3] {
    let mut page = BlockSpec::new("page", "Page", &[Region::Stage, Region::Dock])
        .states(&["reading", "refused", "missing"])
        .focus(BlockFocus::Tab)
        .capability("write", false, "Inputs are shown and cannot be changed")
        .example(json!({}), json!({ "page": "planning", "read_only": true }));
    page.props_schema = props(&[("label", "string"), ("page", "string"), ("read_only", "boolean")], &["page"]);
    let mut panel = BlockSpec::new("panel", "Panel", &[Region::Dock])
        .states(&["closed", "open", "missing"])
        .focus(BlockFocus::Tab)
        .example(json!({}), json!({ "panel": "inspector.trace", "side": "right", "width": 320 }));
    panel.props_schema = props(
        &[("label", "string"), ("panel", "string"), ("side", "string"), ("width", "integer")],
        &["panel"],
    );
    let mut dialog = BlockSpec::new("dialog", "Dialogs", &[Region::Overlay])
        .states(&["closed", "open"])
        .focus(BlockFocus::Owns)
        .example(json!({}), json!({}));
    dialog.cardinality = Cardinality::One;
    [page, panel, dialog]
}

pub(crate) fn install_blocks(blocks: &mut InstalledBlocks) {
    let [page, panel, dialog] = block_specs();
    blocks.install(page, page_block);
    blocks.install(panel, panel_block);
    blocks.install(dialog, |part| crate::dialog::mount(part.session).into_any());
}

#[cfg(test)]
mod tests {
    use super::*;
    use dna_skin_runtime::blocks::Placement;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ci23s__the_mount_blocks_pass_their_own_check_and_stay_out_of_pages() {
        let blocks = crate::Registry::default().blocks();
        for spec in block_specs() {
            let page: Page = serde_json::from_value(json!({
                "schema": "dna.page/1", "title": "T", "root": spec.example
            }))
            .unwrap();
            for region in spec.regions.clone() {
                let placement = Placement { region, ..Placement::page() };
                assert!(blocks.page_faults(&page, placement).is_empty(), "{}", spec.id);
            }
            assert!(!blocks.page_faults(&page, Placement::page()).is_empty(), "{} inside a page", spec.id);
        }
        for id in ["trust", "review", "trust.prompt", "review-change"] {
            assert!(is_reserved(id), "{id}");
        }
        assert!(!is_reserved("reviews"));
    }
}
