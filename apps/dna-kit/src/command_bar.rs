//! Menus and toolbars for any view, drawn from ordered command nodes.
//!
//! The tree, its check, the state of each appearance and the keyboard walk are
//! [`dna_skin_runtime::nodes`]; this module draws them and carries keys and clicks to that one state
//! machine. A bar never takes the caret from an editor on a click, and it reads no key while text is being
//! composed or a modifier is held.

use crate::Session;
use crate::commands::{CommandId, Invocation};
use crate::view::PartContext;
use crate::Live;
use crate::dialogs::colors;
use crate::{functions, shapes};
use crate::style_gallery::{self, Gallery};
use calc_skin::{BorderLine, StyleChoices, ThemeSwatch, ViewToolbar, query};
use calc_skin::grid::{Key, Sheet};
use dna_skin_runtime::client::Watch;
use dna_skin_runtime::blocks::{BlockFocus, BlockSpec, COMMAND_NODES, Region};
use dna_skin_runtime::commands::{Reading, StateValue};
use dna_skin_runtime::ribbon::context::{self, ContextTabs};
use dna_skin_runtime::ribbon::fit;
use dna_skin_runtime::nodes::{self, Appearance, CommandNode, MenuNav, NavKey, NavOutcome, NodeKind, NodeLine};
use leptos::leptos_dom::helpers::{request_animation_frame, window_event_listener};
use leptos::{prelude::*, wasm_bindgen::{JsCast, closure::Closure}, web_sys};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Escape for what the mouse opened: a press on a menu leaves the keys in the sheet, so Escape goes there and
/// not to the menu. It is heard on its way down, before the sheet takes it. `close` says whether it closed
/// something, and gets the element that has the keys, which closes its own menu itself.
fn on_escape_elsewhere(close: impl Fn(Option<&web_sys::Element>) -> bool + 'static) {
    if !cfg!(target_arch = "wasm32") {
        return;
    }
    let listener = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
        if event.key() == "Escape" && close(element(event.target()).as_ref()) {
            event.stop_propagation();
            event.prevent_default();
        }
    });
    let _ = window().add_event_listener_with_callback_and_bool("keydown", listener.as_ref().unchecked_ref(), true);
    let listener = StoredValue::new_local(listener);
    on_cleanup(move || {
        if let Some(listener) = listener.try_read_value() {
            let _ = window().remove_event_listener_with_callback_and_bool("keydown", listener.as_ref().unchecked_ref(), true);
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarKind {
    Menu,
    /// The menu bar of the view: Alt with a menu's letter, and F10, come here.
    ViewMenu,
    /// A toolbar moves what does not fit under one More menu.
    Toolbar,
    /// A toolbar that keeps every entry: a ribbon group is as wide as what it holds and never folds.
    Group,
    /// The Quick Access Toolbar: drawn as a group, and what does not fit beside its neighbours goes under one
    /// More menu, as in a toolbar.
    Quick,
    /// One menu that stands open at a point of the window, for a right click. It is gone when it closes.
    Context,
}

impl BarKind {
    fn component(self) -> &'static str {
        match self {
            Self::Menu | Self::ViewMenu => "menu-bar",
            Self::Toolbar | Self::Group | Self::Quick => "toolbar",
            Self::Context => "context-menu",
        }
    }

    fn menus(self) -> bool {
        matches!(self, Self::Menu | Self::ViewMenu | Self::Context)
    }

    /// Drawn as the controls of a ribbon group.
    fn grouped(self) -> bool {
        matches!(self, Self::Group | Self::Quick)
    }

    /// Moves what does not fit under More.
    fn folds(self) -> bool {
        matches!(self, Self::Toolbar | Self::Quick)
    }
}

/// The room the More button needs, in CSS pixels.
const MORE_PX: i32 = 64;

#[derive(Clone, Copy)]
struct Bar {
    session: Session,
    kind: BarKind,
    checked: StoredValue<Checked, LocalStorage>,
    nav: RwSignal<MenuNav>,
    shown: Memo<Vec<CommandNode>>,
    shortcuts: StoredValue<BTreeMap<String, String>>,
    /// What was last chosen from a split's menu, by the split, where its entries run the split's own command.
    last: RwSignal<BTreeMap<String, Value>>,
    /// The entry last chosen from a split that remembers it, by the split.
    taken: RwSignal<BTreeMap<String, String>>,
    /// The menu the pointer opened by passing over it.
    passed: StoredValue<Option<String>>,
    /// Runs the node with this placement identifier.
    invoke: Callback<String>,
    /// Runs a list or combo node with the chosen or typed value.
    choose: Callback<(String, Value)>,
    /// Whether this bar is counted among those that read states from the workbook ([`Bar::reads`]).
    counted: StoredValue<bool>,
}

impl Bar {
    /// A command's state, as this bar shows it. The states that follow the selection cost two watches at the
    /// host. They are held only while a bar that reads one is drawn, so the bar counts itself at the first such
    /// read and not when it is drawn: a command that an extension registers later is counted like any other,
    /// and the View menu, which reads none, holds nothing in any view.
    fn reads(self, id: &CommandId) -> Option<crate::commands::CommandState> {
        let mut counted = self.counted.try_get_value().unwrap_or(true);
        let was = counted;
        let state = self.session.bar_reads(id, &mut counted);
        if counted != was {
            self.counted.set_value(counted);
        }
        state
    }

    fn look(self, node: &CommandNode) -> Appearance {
        let mut look = nodes::appearance(node, &|id| self.reads(&CommandId::from(id)));
        if let Some(checked) = self.checked.with_value(|of| of(node)) {
            look.checked = Reading::Known(checked);
        }
        look
    }

    /// Runs a command that asks how often it was clicked with the second click of two. Returns whether it did.
    fn clicked_again(self, node: &CommandNode, clicks: i32) -> bool {
        let Some(command) = node.command.as_deref().filter(|_| clicks > 1 && untrack(|| self.look(node)).enabled) else { return false };
        let counts = self.session.command_descriptors().into_iter()
            .any(|known| known.id == command && known.args_schema["properties"].get("click_count").is_some());
        counts && {
            let _ = self.session.run(&Invocation { command: CommandId::from(command), args: json!({ "click_count": clicks }) });
            true
        }
    }

    /// What a split that remembers its last entry shows and runs: that entry, or its own command until then.
    fn faced(self, node: &CommandNode) -> CommandNode {
        let taken = node.remember.then(|| self.taken.with(|taken| taken.get(&node.id).cloned())).flatten();
        taken.and_then(|id| find(&node.children, &id).cloned()).unwrap_or_else(|| node.clone())
    }

    /// The arguments a press of this node sends.
    fn args(self, node: &CommandNode) -> Value {
        self.last.with(|last| last.get(&node.id).cloned()).unwrap_or_else(|| node.args.clone())
    }
}

/// What was chosen last from the splits of a window, by the place of the split.
#[derive(Clone, Copy, Default)]
struct Chosen {
    last: RwSignal<BTreeMap<String, Value>>,
    taken: RwSignal<BTreeMap<String, String>>,
}

/// The theme colors of the workbook as this window last read them.
#[derive(Clone, Copy, Default)]
struct ThemeColors(RwSignal<Vec<Vec<ThemeSwatch>>>);

/// The styles that the galleries of a window last read.
#[derive(Clone, Copy, Default)]
struct Styles(RwSignal<Vec<(Gallery, StyleChoices)>>);

/// The question an open gallery of styles asks.
#[derive(Clone, Copy)]
enum Reader {
    Tables(Watch<query::TableStylesAt>),
    Cells(Watch<query::CellStylesAt>),
    Sparklines(Watch<query::SparklineStylesAt>),
    Names(Watch<query::Inventory>, Key),
    Circular(Watch<query::CalcState>),
}

impl Reader {
    fn start(session: Session, gallery: Gallery, at: Key) -> Self {
        match gallery {
            Gallery::Tables => Self::Tables(session.watch(query::TableStylesAt { at })),
            Gallery::Cells => Self::Cells(session.watch(query::CellStylesAt { at })),
            Gallery::Sparklines => Self::Sparklines(session.watch(query::SparklineStylesAt { at })),
            Gallery::Names => Self::Names(crate::dialogs::paste_name::watch(session), at),
            Gallery::Circular => Self::Circular(session.watch(query::CalcState)),
        }
    }

    fn answer(self, session: Session) -> Option<(Gallery, StyleChoices)> {
        let (gallery, answer) = match self {
            Self::Tables(watch) => (Gallery::Tables, session.read(watch)),
            Self::Cells(watch) => (Gallery::Cells, session.read(watch)),
            Self::Sparklines(watch) => (Gallery::Sparklines, session.read(watch)),
            Self::Names(watch, at) => {
                return match session.read(watch) {
                    Live::Ready(answer) => Some((Gallery::Names, crate::dialogs::paste_name::choices(answer.body, Sheet(at.0, at.1)))),
                    _ => None,
                };
            }
            Self::Circular(watch) => {
                return match session.read(watch) {
                    Live::Ready(answer) => Some((Gallery::Circular, crate::circular::choices(session, answer.body.circular))),
                    _ => None,
                };
            }
        };
        match answer {
            Live::Ready(answer) => Some((gallery, answer.body)),
            _ => None,
        }
    }

    fn stop(self, session: Session) {
        match self {
            Self::Tables(watch) => session.unwatch(watch),
            Self::Cells(watch) => session.unwatch(watch),
            Self::Sparklines(watch) => session.unwatch(watch),
            Self::Names(watch, _) => session.unwatch(watch),
            Self::Circular(watch) => session.unwatch(watch),
        }
    }
}

/// Whether the node opens a menu of colors.
fn is_palette(node: &CommandNode) -> bool {
    node.children.iter().any(|child| child.icon.as_deref().is_some_and(is_color))
}

fn holds_colors(tree: &[CommandNode]) -> bool {
    tree.iter().any(|node| is_palette(node) || holds_colors(&node.children))
}

/// The tree with the theme's colors before the standard ones of each menu of colors, both under Excel's headings.
/// They run what the standard colors run.
fn with_theme(tree: &[CommandNode], theme: &[Vec<ThemeSwatch>]) -> Vec<CommandNode> {
    tree.iter().map(|node| {
        let mut node = node.clone();
        node.children = with_theme(&node.children, theme);
        let first = node.children.iter().position(|child| child.icon.as_deref().is_some_and(is_color));
        if let Some(first) = first.filter(|_| !theme.is_empty()) {
            let command = node.children[first].command.clone();
            let heading = |name: &str, label| CommandNode::of(&format!("{}.{name}", node.id), NodeKind::Separator, label);
            let mut colors = vec![heading("theme", "Theme Colors")];
            for (row, swatches) in theme.iter().enumerate() {
                colors.extend(swatches.iter().enumerate().map(|(column, swatch)| CommandNode {
                    icon: Some(format!("#{}", swatch.rgb)),
                    command: command.clone(),
                    args: Value::String(colors::value(&swatch.color, &swatch.rgb)),
                    ..CommandNode::of(&format!("{}.theme-{row}-{column}", node.id), NodeKind::Button, &swatch.name)
                }));
            }
            colors.push(heading("standard", "Standard Colors"));
            node.children.splice(first..first, colors);
        }
        node
    }).collect()
}

/// The digits of the color that a color command's arguments state.
fn color_shown(args: &str) -> Option<String> {
    let color = args.rsplit(':').next().filter(|_| args.starts_with("theme:")).map_or_else(|| args.to_owned(), |rgb| format!("#{rgb}"));
    is_color(&color).then_some(color)
}

/// The split that shows and repeats this entry from now on. An entry that opens a dialog is not repeated.
fn remembering<'a>(tree: &'a [CommandNode], id: &str) -> Option<&'a CommandNode> {
    tree.iter().find_map(|node| {
        let holds = node.remember && node.children.iter().any(|child| child.id == id && !child.label.ends_with("..."));
        if holds { Some(node) } else { remembering(&node.children, id) }
    })
}

/// The split under which this node is another choice of the split's own command.
fn choice_of<'a>(tree: &'a [CommandNode], id: &str) -> Option<&'a CommandNode> {
    tree.iter().find_map(|node| {
        let holds = node.kind == NodeKind::Split
            && node.children.iter().any(|child| child.id == id && child.command == node.command);
        if holds { Some(node) } else { choice_of(&node.children, id) }
    })
}

/// Says that an entry is on or off, where that is a fact of the window and not of its command.
pub type Checked = std::rc::Rc<dyn Fn(&CommandNode) -> Option<bool>>;

fn find<'a>(tree: &'a [CommandNode], id: &str) -> Option<&'a CommandNode> {
    tree.iter().find_map(|node| if node.id == id { Some(node) } else { find(&node.children, id) })
}

fn element(target: Option<web_sys::EventTarget>) -> Option<web_sys::Element> {
    target.and_then(|target| target.dyn_into::<web_sys::Element>().ok())
}

/// Mounts one bar. `id` names the mount: it prefixes the overflow menu and tells two toolbars apart.
pub fn command_bar(session: Session, id: String, kind: BarKind, label: String, tree: Vec<CommandNode>) -> AnyView {
    command_bar_with(session, id, kind, label, tree, std::rc::Rc::new(|_| None))
}

/// [`command_bar`], with entries whose mark its caller knows.
pub fn command_bar_with(
    session: Session, id: String, kind: BarKind, label: String, tree: Vec<CommandNode>, checked: Checked,
) -> AnyView {
    bar_view(session, id, kind, label, tree, checked, None)
}

/// The menu a view declares for something that was right-clicked, while it is open.
#[derive(Clone, Copy, Default)]
struct ViewMenu(RwSignal<Option<OpenViewMenu>>);

#[derive(Clone, PartialEq)]
struct OpenViewMenu {
    serial: u64,
    target: String,
    at: (i32, i32),
    entries: Vec<CommandNode>,
}

/// Opens the menu that the view with the keys declares for `target` (`cell`, `row`, `column`, `sheet-tab`) at a
/// point of the window. False when it is a view the window was built with, or its document declares none: the
/// caller then shows its own menu, or none.
pub fn open_view_menu(session: Session, target: &str, at: (i32, i32)) -> bool {
    let Some(entries) = untrack(|| session.document())
        .and_then(|document| document.manifest.chrome.context_menus.get(target).cloned())
        .filter(|entries| !entries.is_empty())
    else {
        return false;
    };
    let state = session.local::<ViewMenu>().0;
    let serial = state.with_untracked(|open| open.as_ref().map_or(0, |open| open.serial)).wrapping_add(1);
    state.set(Some(OpenViewMenu { serial, target: target.to_owned(), at, entries }));
    true
}

/// What the probe says of the open menu of a view: its target, or nothing.
pub fn view_menu_probe(session: Session) -> Value {
    session.local::<ViewMenu>().0.with_untracked(|open| match open {
        Some(open) => json!({ "target": open.target, "entries": open.entries.len() }),
        None => Value::Null,
    })
}

/// The place where a view's own context menu shows. The window mounts it once.
pub fn view_menu(session: Session) -> impl IntoView {
    let state = session.local::<ViewMenu>().0;
    // Another view has other menus.
    Effect::new(move |seen: Option<calc_skin::ViewId>| {
        let view = session.view();
        if seen.is_some_and(|seen| seen != view) {
            state.set(None);
        }
        view
    });
    move || state.get().map(|open| {
        let serial = open.serial;
        let closed = Callback::new(move |()| {
            if state.with_untracked(|now| now.as_ref().is_some_and(|now| now.serial == serial)) {
                state.set(None);
            }
        });
        context_menu(session, format!("view/{}", open.target), format!("Menu of a {}", open.target.replace('-', " ")), open.entries, open.at, closed)
    })
}

/// The one entry of a context menu's bar: the menu itself, which is drawn open and without its own button.
const CONTEXT_ROOT: &str = "context";

/// A menu of command nodes at a point of the window, open from the start, with the keys on its first entry.
/// `closed` runs once, when the menu closes: after a choice, Escape, or a press anywhere else. The keys go
/// back to where they were.
pub fn context_menu(
    session: Session, id: String, label: String, entries: Vec<CommandNode>, at: (i32, i32), closed: Callback<()>,
) -> AnyView {
    let root = CommandNode { children: entries, ..CommandNode::of(CONTEXT_ROOT, NodeKind::Menu, &label) };
    let (x, y) = at;
    let name = id.clone();
    view! {
        <div class="dna-context-menu" data-dnacalc="view-context-menu" data-menu=name
            style:left=format!("{x}px") style:top=format!("{y}px")
            on:contextmenu=|event| event.prevent_default()>
            {bar_view(session, id, BarKind::Context, label, vec![root], std::rc::Rc::new(|_| None), Some(closed))}
        </div>
    }
    .into_any()
}

fn bar_view(
    session: Session, id: String, kind: BarKind, label: String, tree: Vec<CommandNode>, checked: Checked,
    closed: Option<Callback<()>>,
) -> AnyView {
    let checked = StoredValue::new_local(checked);
    let all = StoredValue::new(tree);
    let fit = RwSignal::new(usize::MAX);
    let mount = id.clone();
    let nav = RwSignal::new(MenuNav::default());
    // A ribbon's color menus begin with the workbook's theme. It is read while such a menu is open, and the
    // window keeps the answer for the next time.
    let ThemeColors(theme) = session.local::<ThemeColors>();
    if kind == BarKind::Group && all.with_value(|tree| holds_colors(tree)) {
        let choosing = Memo::new(move |_| all.with_value(|tree| {
            nav.with(|nav| nav.open_path(tree).into_iter().any(|id| find(tree, id).is_some_and(is_palette)))
        }));
        let reading = RwSignal::new(None::<Watch<query::PaletteOf>>);
        let stop = move || if let Some(watch) = reading.try_get_untracked().flatten() {
            session.unwatch(watch);
            reading.set(None);
        };
        Effect::new(move |_| {
            stop();
            if choosing.get() {
                reading.set(Some(session.watch(query::PaletteOf {})));
            }
        });
        Effect::new(move |_| {
            if let Some(Live::Ready(answer)) = reading.get().map(|watch| session.read(watch))
                && theme.with_untracked(|theme| *theme != answer.body.rows)
            {
                theme.set(answer.body.rows);
            }
        });
        on_cleanup(stop);
    }
    // The galleries of styles are read the same way, for the active cell, each time they open.
    let Styles(styles) = session.local::<Styles>();
    if kind == BarKind::Group && all.with_value(|tree| style_gallery::holds(tree)) {
        let choosing = Memo::new(move |_| all.with_value(|tree| {
            nav.with(|nav| nav.open_path(tree).into_iter().find_map(|id| Gallery::of(find(tree, id)?)))
        }));
        let reading = RwSignal::new(None::<Reader>);
        let stop = move || if let Some(reader) = reading.try_get_untracked().flatten() {
            reader.stop(session);
            reading.set(None);
        };
        Effect::new(move |_| {
            stop();
            if let Some((gallery, at)) = choosing.get().zip(untrack(|| session.active())) {
                reading.set(Some(Reader::start(session, gallery, at)));
            }
        });
        Effect::new(move |_| {
            if let Some((gallery, answer)) = reading.get().and_then(|reader| reader.answer(session)) {
                let known = styles.with_untracked(|styles| styles.iter().any(|held| held.0 == gallery && held.1 == answer));
                if !known {
                    styles.update(|styles| {
                        styles.retain(|held| held.0 != gallery);
                        styles.push((gallery, answer));
                    });
                }
            }
        });
        on_cleanup(stop);
    }
    if kind == BarKind::Group && all.with_value(|tree| shapes::holds(tree)) {
        all.update_value(|tree| *tree = shapes::with_shapes(tree));
    }
    let functions = kind == BarKind::Group && all.with_value(|tree| functions::holds(tree));
    let recent = session.local::<functions::Recent>().0;
    let shown = Memo::new(move |_| {
        all.with_value(|tree| match kind {
            BarKind::Group if functions => recent.with(|recent| functions::with_functions(tree, recent)),
            BarKind::Toolbar | BarKind::Quick => nodes::overflow(&mount, tree, fit.get()),
            BarKind::Group => styles.with(|styles| styles.iter().fold(
                theme.with(|theme| with_theme(tree, theme)),
                |tree, (gallery, styles)| style_gallery::with_styles(&tree, *gallery, styles),
            )),
            BarKind::Menu | BarKind::ViewMenu | BarKind::Context => tree.clone(),
        })
    });
    let root = NodeRef::<leptos::html::Div>::new();
    let measure = NodeRef::<leptos::html::Div>::new();
    // Where the keys were before they came into the bar, to give them back.
    let came_from = StoredValue::new_local(None::<web_sys::HtmlElement>);
    let shortcuts = StoredValue::new(
        session
            .command_descriptors()
            .into_iter()
            .filter_map(|command| Some((command.id, command.chords.into_iter().next()?.chord)))
            .collect::<BTreeMap<_, _>>(),
    );

    let give_back = move || {
        nav.update(MenuNav::close_all);
        if let Some(previous) = came_from.try_get_value().flatten() {
            let _ = previous.focus();
        }
    };
    let run = move |node: &CommandNode, args: Value| {
        let Some(command) = &node.command else { return };
        let _ = session.run(&Invocation { command: CommandId::from(command.as_str()), args });
    };
    // Another tab of the ribbon draws its bars anew, so the window keeps what was chosen.
    let Chosen { last, taken } = session.local::<Chosen>();
    let invoke = Callback::new(move |id: String| {
        let tree = shown.get_untracked();
        let Some(node) = find(&tree, &id) else { return };
        let enabled = untrack(|| nodes::appearance(node, &|id| session.command_state(&CommandId::from(id))).enabled);
        if enabled && !matches!(node.kind, NodeKind::List | NodeKind::Combo) {
            let args = last.with_untracked(|last| last.get(&node.id).cloned()).unwrap_or_else(|| node.args.clone());
            if let Some(split) = remembering(&tree, &id) {
                taken.update(|taken| drop(taken.insert(split.id.clone(), id.clone())));
            }
            let kept = taken.with_untracked(|taken| taken.get(&node.id).cloned()).filter(|_| node.remember);
            if let Some(kept) = kept.and_then(|kept| find(&node.children, &kept)) {
                run(kept, kept.args.clone());
                return give_back();
            }
            if let Some(split) = choice_of(&tree, &id) {
                last.update(|last| drop(last.insert(split.id.clone(), args.clone())));
            }
            run(node, args);
        }
        give_back();
    });
    let choose = Callback::new(move |(id, value): (String, Value)| {
        let tree = shown.get_untracked();
        if let Some(node) = find(&tree, &id) {
            run(node, value);
        }
        give_back();
    });
    let counted = StoredValue::new(false);
    on_cleanup(move || session.bar_gone(counted.try_get_value().unwrap_or(false)));
    let bar = Bar { session, kind, checked, nav, shown, shortcuts, last, taken, passed: StoredValue::new(None), invoke, choose, counted };

    let focus_node = move |id: &str| {
        let node = root.get_untracked()
            .and_then(|bar| bar.query_selector(&format!("[data-node='{id}']")).ok().flatten())
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok());
        node.is_some_and(|node| node.focus().is_ok())
    };
    // Puts the page's focus where the keys are. An entry of a menu that has just opened is drawn a moment later;
    // until then its menu holds the focus, so that no key typed meanwhile goes to the worksheet.
    let focus_current = move || {
        let target = move || {
            let tree = shown.get_untracked();
            nav.with_untracked(|nav| {
                let top = nav.open_path(&tree).first().map(|id| (*id).to_owned());
                Some((nav.focused(&tree)?.id.clone(), top))
            })
        };
        let Some((id, top)) = target() else { return };
        if focus_node(&id) {
            return;
        }
        if let Some(top) = top {
            // The page's focus moves; the keys stay on the entry.
            let keys = nav.get_untracked();
            focus_node(&top);
            nav.set(keys);
        }
        request_animation_frame(move || {
            // A quick second key can have run the entry already, and its dialog has the keys then. The bar itself
            // can be gone.
            let Some(root) = root.try_get_untracked() else { return };
            let here = root.is_some_and(|bar| bar.contains(document().active_element().as_deref()));
            if let (true, Some((id, _))) = (here, target()) {
                focus_node(&id);
            }
        });
    };
    // Opens the menu with this letter, or puts the keys on the first menu.
    let open_letter = move |letter: Option<char>| {
        let tree = shown.get_untracked();
        let is = |node: &CommandNode| match letter {
            Some(letter) => node.mnemonic.is_some_and(|own| own.to_lowercase().eq(letter.to_lowercase())),
            None => node.kind != NodeKind::Separator,
        };
        let Some(node) = tree.iter().find(|node| is(node)) else { return false };
        nav.update(|nav| {
            nav.close_all();
            nav.focus_node(&tree, &node.id);
            if letter.is_some() {
                nav.descend(&tree);
            }
        });
        focus_current();
        true
    };
    if let Some(closed) = closed {
        // The menu opens as it is drawn. From then on, the first time nothing of it is open it is over.
        let opened = StoredValue::new(false);
        Effect::new(move |_| {
            if root.get().is_none() || opened.get_value() {
                return;
            }
            let tree = shown.get_untracked();
            nav.update(|nav| {
                nav.close_all();
                nav.focus_node(&tree, CONTEXT_ROOT);
                nav.descend(&tree);
            });
            opened.set_value(true);
            focus_current();
        });
        let over = StoredValue::new(false);
        Effect::new(move |_| {
            let open = nav.with(|nav| !nav.open.is_empty());
            if !open && opened.get_value() && !over.get_value() {
                over.set_value(true);
                // A dialog the choice opened may have the keys by now. They go back only from the menu itself.
                let here = root.get_untracked().is_some_and(|bar| bar.contains(document().active_element().as_deref()));
                if here && let Some(previous) = came_from.try_get_value().flatten() {
                    let _ = previous.focus();
                }
                closed.run(());
            }
        });
    }
    if kind == BarKind::ViewMenu {
        Effect::new(move |seen: Option<u64>| {
            let (count, letter) = session.menu_call();
            if seen.is_some_and(|seen| seen != count) {
                open_letter(letter);
            }
            count
        });
    }

    let on_key = move |event: leptos::ev::KeyboardEvent| {
        if event.is_composing() || event.ctrl_key() || event.meta_key() {
            return;
        }
        if event.alt_key() {
            // From one open menu straight to another.
            let mut letters = event.key().chars().collect::<Vec<_>>().into_iter();
            if let (BarKind::ViewMenu, Some(letter), None) = (kind, letters.next(), letters.next())
                && open_letter(Some(letter))
            {
                event.stop_propagation();
                event.prevent_default();
            }
            return;
        }
        let pressed = event.key();
        let key = match pressed.as_str() {
            "ArrowLeft" => NavKey::Left,
            "ArrowRight" => NavKey::Right,
            "ArrowUp" => NavKey::Up,
            "ArrowDown" => NavKey::Down,
            "Home" => NavKey::Home,
            "End" => NavKey::End,
            "Enter" | " " => NavKey::Enter,
            "Escape" => NavKey::Escape,
            other => {
                let mut letters = other.chars();
                match (letters.next(), letters.next()) {
                    (Some(letter), None) => NavKey::Letter(letter),
                    _ => return,
                }
            }
        };
        // A list or a typed field keeps its own keys; only Escape leaves it.
        let in_field = element(event.target())
            .is_some_and(|target| matches!(target.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA"));
        if in_field && key != NavKey::Escape {
            return;
        }
        let tree = shown.get_untracked();
        let mut state = nav.get_untracked();
        let mut outcome = untrack(|| state.key(&tree, &|node| bar.look(node).enabled, key));
        // An arrow steps over the commands that the menu leaves out now.
        for _ in 0..tree.len().max(32) {
            let hidden = state.focused(&tree).is_some_and(|node| untrack(|| bar.look(node)).hidden);
            if outcome != NavOutcome::Moved || !hidden {
                break;
            }
            outcome = untrack(|| state.key(&tree, &|node| bar.look(node).enabled, if key == NavKey::End { NavKey::Up } else { key }));
        }
        // While the keys are in the bar, a letter that matches nothing is not typed into the sheet.
        event.stop_propagation();
        match outcome {
            NavOutcome::Ignored => return,
            NavOutcome::Moved => {
                nav.set(state);
                focus_current();
            }
            NavOutcome::Invoke(id) => {
                nav.set(state);
                invoke.run(id);
            }
            NavOutcome::Leave => {
                nav.set(state);
                give_back();
            }
        }
        event.prevent_default();
    };

    // The keys arriving from outside: remember where they were.
    let on_focus_in = move |event: leptos::ev::FocusEvent| {
        let Some(bar) = root.get_untracked() else { return };
        let from = element(event.related_target());
        let outside = from.as_ref().is_none_or(|from| !bar.contains(Some(from)));
        if outside {
            came_from.set_value(from.and_then(|from| from.dyn_into::<web_sys::HtmlElement>().ok()));
        }
        if let Some(id) = element(event.target()).and_then(|target| target.get_attribute("data-node")) {
            let tree = shown.get_untracked();
            let already = nav.with_untracked(|nav| nav.focused(&tree).is_some_and(|node| node.id == id));
            if !already {
                nav.update(|nav| {
                    nav.focus_node(&tree, &id);
                });
            }
        }
    };
    // A press anywhere else closes what is open.
    let away = window_event_listener(leptos::ev::pointerdown, move |event| {
        let Some(bar) = root.get_untracked() else { return };
        let inside = element(event.target()).is_some_and(|target| bar.contains(Some(&target)));
        if !inside && nav.with_untracked(|nav| !nav.open.is_empty()) {
            nav.update(MenuNav::close_all);
        }
    });
    on_cleanup(move || away.remove());
    on_escape_elsewhere(move |focused| {
        let Some(bar) = root.get_untracked() else { return false };
        if focused.is_some_and(|focused| bar.contains(Some(focused))) || nav.with_untracked(|nav| nav.open.is_empty()) {
            return false;
        }
        nav.update(|nav| drop(nav.open.pop()));
        true
    });
    if kind.folds() {
        // It runs a frame late, when the bar may already be gone: opening a workbook draws the bars anew.
        let refit = move || {
            let (Some(Some(bar)), Some(Some(row))) = (root.try_get_untracked(), measure.try_get_untracked()) else {
                return;
            };
            let entries = row.children();
            let widths: Vec<i32> = (0..entries.length())
                .filter_map(|index| entries.item(index))
                .filter_map(|entry| entry.dyn_into::<web_sys::HtmlElement>().ok())
                .map(|entry| entry.offset_width())
                .collect();
            if kind == BarKind::Quick {
                // The bar asks for the room of all its entries and gives way when its row is too narrow for
                // them; the width it is left with is the room it has.
                let all = format!("{}px", widths.iter().sum::<i32>());
                let style = web_sys::HtmlElement::style(&bar);
                if style.get_property_value("--dna-bar-natural").ok().as_deref() != Some(all.as_str()) {
                    let _ = style.set_property("--dna-bar-natural", &all);
                }
            }
            let available = bar.client_width();
            let fits = if widths.iter().sum::<i32>() <= available {
                usize::MAX
            } else {
                let mut used = 0;
                widths
                    .iter()
                    .take_while(|width| {
                        used += **width;
                        used <= available - MORE_PX
                    })
                    .count()
            };
            if fit.get_untracked() != fits {
                nav.update(MenuNav::close_all);
                fit.set(fits);
            }
        };
        Effect::new(move |_| {
            if measure.get().is_some() {
                request_animation_frame(refit);
            }
        });
        let resized = window_event_listener(leptos::ev::resize, move |_| refit());
        on_cleanup(move || resized.remove());
        if kind == BarKind::Quick {
            // Its neighbours change too: a longer workbook name leaves it less room without any resize.
            let watching = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
            Effect::new(move |_| {
                if let Some(bar) = root.get()
                    && watching.with_value(Option::is_none)
                {
                    // The next frame: a change of size made while sizes are being reported is a fault of the page.
                    let callback = Closure::<dyn FnMut()>::new(move || request_animation_frame(refit));
                    if let Ok(watch) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
                        watch.observe(&bar);
                        watching.set_value(Some((watch, callback)));
                    }
                }
            });
            on_cleanup(move || {
                watching.with_value(|watching| {
                    if let Some((watch, _)) = watching {
                        watch.disconnect();
                    }
                })
            });
        }
    }

    let role = if kind.menus() { "menubar" } else { "toolbar" };
    view! {
        <div class="dna-bar" role=role aria-label=label data-dnacalc=kind.component() data-bar=id
            data-dna-key-component=kind.component() node_ref=root
            on:keydown=on_key on:focusin=on_focus_in>
            {kind.folds().then(|| view! {
                // The whole toolbar at its natural width, out of sight, to measure what fits.
                <div class="dna-bar-measure" aria-hidden="true" node_ref=measure>
                    {all.with_value(|tree| tree.iter().map(measured).collect_view())}
                </div>
            })}
            {move || if kind.grouped() { group_blocks(bar, shown.get()) } else { level(bar, shown.get(), false) }}
        </div>
    }
    .into_any()
}

fn kind_name(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Menu => "menu",
        NodeKind::Separator => "separator",
        NodeKind::Button => "button",
        NodeKind::Toggle => "toggle",
        NodeKind::Split => "split",
        NodeKind::List => "list",
        NodeKind::Combo => "combo",
    }
}

/// The label with its mnemonic underlined.
/// The name a ribbon's button shows: without the dots that say a dialog follows, which only a menu shows.
fn face(label: &str) -> &str {
    label.trim_end_matches("...")
}

/// The name of a tall button in two lines, divided where the longer one is shortest. A name of one word has one.
fn tall_lines(label: &str) -> (&str, Option<&str>) {
    let size = |text: &str| text.chars().count();
    label
        .match_indices(' ')
        .map(|(at, _)| (&label[..=at], &label[at + 1..]))
        .min_by_key(|(first, second)| size(first.trim_end()).max(size(second)))
        .map_or((label, None), |(first, second)| (first, Some(second)))
}

fn caption(label: &str, mnemonic: Option<char>) -> AnyView {
    let at = mnemonic.and_then(|letter| {
        let lower = letter.to_lowercase().to_string();
        label.char_indices().find(|(_, each)| each.to_lowercase().to_string() == lower)
    });
    match at {
        Some((start, letter)) => {
            let end = start + letter.len_utf8();
            view! { {label[..start].to_owned()}<u>{label[start..end].to_owned()}</u>{label[end..].to_owned()} }.into_any()
        }
        None => label.to_owned().into_any(),
    }
}

/// Puts the caret in the box at a place of the ribbon, as its key tip asks. In a narrow window the box can stand in the
/// menu of its group, which is opened first.
pub(crate) fn enter_box(place: String) {
    let element = |attribute: &str, id: &str| {
        document().query_selector(&format!("[{attribute}='{id}']")).ok().flatten()?.dyn_into::<web_sys::HtmlElement>().ok()
    };
    request_animation_frame(move || {
        if let Some(field) = element("data-node", &place) {
            let _ = field.focus();
            return;
        }
        let group = place.rsplit_once('.').and_then(|(group, _)| element("data-node-open", group).or_else(|| element("data-node", group)));
        if let Some(group) = group {
            group.click();
            request_animation_frame(move || {
                if let Some(field) = element("data-node", &place) {
                    let _ = field.focus();
                }
            });
        }
    });
}

/// The picture of a node's icon. An icon can be a color, `#RRGGBB`, which is a swatch, or a blend of colors.
fn picture(node: &CommandNode) -> Option<AnyView> {
    let name = node.icon.as_deref()?;
    if style_gallery::is_sample(name) {
        return style_gallery::picture(node);
    }
    if is_color(name) {
        return Some(view! { <span class="dna-bar-swatch" style:background=name.to_owned() aria-hidden="true"></span> }.into_any());
    }
    if let Some(line) = name.strip_prefix("line-").and_then(BorderLine::named) {
        return Some(line_sample(line));
    }
    if let Some(blend) = blend(name) {
        return Some(view! { <span class="dna-bar-swatch" style:background=blend aria-hidden="true"></span> }.into_any());
    }
    if let Some(inside) = shapes::picture(name) {
        return Some(view! { <svg class="dna-bar-icon" viewBox="0 0 16 16" aria-hidden="true" inner_html=inside></svg> }.into_any());
    }
    crate::icons::picture(name).map(|inside| view! {
        <svg class="dna-bar-icon" viewBox="0 0 16 16" aria-hidden="true" inner_html=inside></svg>
    }.into_any())
}

/// The line as Line Style shows it, in the proportions the sheet draws it in.
fn line_sample(line: BorderLine) -> AnyView {
    use BorderLine as L;
    let dashes = match line {
        L::None => return view! { <span class="dna-bar-line" aria-hidden="true"></span> }.into_any(),
        L::Hair => "1 1",
        L::Dotted => "2 2",
        L::Dashed => "3 1",
        L::MediumDashed => "9 3",
        L::DashDot | L::MediumDashDot => "9 3 3 3",
        L::DashDotDot | L::MediumDashDotDot => "9 3 3 3 3 3",
        L::SlantDashDot => "11 1 5 1",
        L::Thin | L::Medium | L::Thick | L::Double => "none",
    };
    let (width, path) = match line {
        L::Double => (1, "M0 2.5h80M0 4.5h80"),
        L::Thick => (3, "M0 3.5h80"),
        L::Medium | L::MediumDashed | L::MediumDashDot | L::MediumDashDotDot | L::SlantDashDot => (2, "M0 4h80"),
        _ => (1, "M0 3.5h80"),
    };
    view! {
        <svg class="dna-bar-line" viewBox="0 0 80 7" aria-hidden="true">
            <path d=path fill="none" stroke="currentColor" stroke-width=width stroke-dasharray=dashes></path>
        </svg>
    }.into_any()
}

/// The background of a blend: colors from left to right, `#RRGGBB>#RRGGBB`, or from the top down, `#RRGGBB/#RRGGBB`.
fn blend(text: &str) -> Option<String> {
    ['>', '/'].into_iter().zip(["to right", "to bottom"]).find_map(|(mark, way)| {
        let colors: Vec<_> = text.split(mark).collect();
        (colors.len() > 1 && colors.iter().all(|color| is_color(color))).then(|| format!("linear-gradient({way}, {})", colors.join(", ")))
    })
}

fn is_color(text: &str) -> bool {
    text.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// A toolbar's entry as wide as it will be, to measure.
fn measured(node: &CommandNode) -> AnyView {
    let arrow = (node.kind == NodeKind::Split).then(|| view! { <span class="dna-bar-arrow">"▾"</span> });
    match node.kind {
        NodeKind::Separator => view! { <span class="dna-bar-separator"></span> }.into_any(),
        NodeKind::Combo => view! {
            <span class="dna-bar-field" data-kind="combo"><span class="dna-bar-box" data-wide=wide(node)></span></span>
        }.into_any(),
        _ => match picture(node) {
            Some(picture) => view! { <span class="dna-bar-entry"><span class="dna-bar-item" data-pictured="true">{picture}</span>{arrow}</span> }.into_any(),
            None => view! {
                <span class="dna-bar-entry"><span class="dna-bar-item" data-kind=kind_name(node.kind)>{node.label.clone()}</span>{arrow}</span>
            }.into_any(),
        },
    }
}

/// A box for names is wider than one for numbers.
fn wide(node: &CommandNode) -> String {
    let names = |text: &str| text.chars().count() > 5;
    (node.choices.iter().any(|choice| names(&choice.label)) || node.choices.is_empty() && names(&node.label)).to_string()
}

/// What a box shows for its command's value: the label of the choice that has it, or the value written as
/// the choices are (`110%` beside `100%`).
fn shown_value(node: &CommandNode, value: &StateValue) -> String {
    let text = match value {
        StateValue::Text(text) => text.clone(),
        StateValue::Number(number) => number.to_string(),
    };
    let plain = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    if let Some(choice) = node.choices.iter().find(|choice| plain(&choice.value) == text) {
        return choice.label.clone();
    }
    // The box of number formats names the category of a code that it does not list.
    if node.command.as_deref() == Some("grid.number-format") {
        return crate::dialogs::number_format::Choices::of(&text).category.to_owned();
    }
    let unit = node.choices.first().and_then(|choice| choice.label.strip_prefix(&plain(&choice.value)).map(str::to_owned));
    text + &unit.unwrap_or_default()
}

fn level(bar: Bar, entries: Vec<CommandNode>, in_menu: bool) -> AnyView {
    entries.into_iter().map(|node| entry(bar, node, in_menu)).collect_view().into_any()
}

/// A part of a ribbon group: controls side by side on one line or on several.
#[derive(Debug, PartialEq)]
struct GroupBlock {
    /// `tall`, `three`, `two`, `corner`, or `plain` for controls that name no line.
    form: &'static str,
    lines: Vec<Vec<CommandNode>>,
}

/// Divides a group's controls into its blocks, in their order. A control whose line lies above the line before
/// it begins the next block, so three times three small buttons are three columns.
fn blocks_of(entries: Vec<CommandNode>) -> Vec<GroupBlock> {
    let mut blocks: Vec<GroupBlock> = Vec::new();
    let mut last = 0;
    for node in entries {
        let (form, line) = match node.line {
            None => ("plain", 0),
            Some(NodeLine::Tall) => ("tall", 0),
            Some(NodeLine::Corner) => ("corner", 0),
            Some(NodeLine::FirstOfThree) => ("three", 0),
            Some(NodeLine::SecondOfThree) => ("three", 1),
            Some(NodeLine::ThirdOfThree) => ("three", 2),
            Some(NodeLine::FirstOfTwo) => ("two", 0),
            Some(NodeLine::SecondOfTwo) => ("two", 1),
        };
        match blocks.last_mut() {
            Some(block) if block.form == form && form != "tall" && line == last => {
                if let Some(held) = block.lines.last_mut() {
                    held.push(node);
                }
            }
            Some(block) if block.form == form && line > last => block.lines.push(vec![node]),
            _ => blocks.push(GroupBlock { form, lines: vec![vec![node]] }),
        }
        last = line;
    }
    blocks
}

fn group_blocks(bar: Bar, entries: Vec<CommandNode>) -> AnyView {
    blocks_of(entries)
        .into_iter()
        .map(|block| {
            let lines = block.lines.into_iter().map(|line| view! { <div class="dna-ribbon-line">{level(bar, line, false)}</div> }).collect_view();
            view! { <div class="dna-ribbon-block" data-form=block.form>{lines}</div> }
        })
        .collect_view()
        .into_any()
}

/// Whether nothing is built for a node: not its own command and, for a menu, none of its entries.
fn is_unbuilt(node: &CommandNode) -> bool {
    match node.kind {
        NodeKind::Separator => false,
        NodeKind::Menu => node.children.iter().filter(|child| child.kind != NodeKind::Separator).all(is_unbuilt),
        _ => node.unavailable.is_some(),
    }
}

fn entry(bar: Bar, node: CommandNode, in_menu: bool) -> AnyView {
    let id = node.id.clone();
    let stored = StoredValue::new(node.clone());
    let look = move || stored.with_value(|node| bar.look(node));
    let focused = {
        let id = id.clone();
        move || bar.nav.with(|nav| nav.focused(&bar.shown.get()).is_some_and(|node| node.id == id))
    };
    let tab_index = move || if focused() { "0" } else { "-1" };
    // Nothing runs it yet, and nothing in it runs either.
    let unbuilt = is_unbuilt(&node).then_some("true");
    match node.kind {
        NodeKind::Separator => view! {
            <span class="dna-bar-separator" role="separator" data-node=id>{node.label.clone()}</span>
        }
        .into_any(),
        NodeKind::List => {
            let choices = StoredValue::new(node.choices.clone());
            let picked = id.clone();
            // The choice that is the selection's value is shown, compared as a box compares it (18 in a
            // document is 18.0 from the workbook). A value that is none of the choices shows none chosen,
            // where a select by itself would show its first. While the value is not known (the command
            // tells none, or the selected cells differ) the list is left as it is.
            let list = NodeRef::<leptos::html::Select>::new();
            Effect::new(move |_| {
                let Reading::Known(value) = look().value else { return };
                let text = match value {
                    StateValue::Text(text) => text,
                    StateValue::Number(number) => number.to_string(),
                };
                let plain = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
                let at = choices.with_value(|choices| choices.iter().position(|choice| plain(&choice.value) == text));
                if let Some(list) = list.get() {
                    list.set_selected_index(at.map_or(-1, |at| at as i32));
                }
            });
            view! {
                <label class="dna-bar-field" title=move || look().reason>
                    <span>{node.label.clone()}</span>
                    <select node_ref=list data-node=id data-command=node.command.clone() tabindex=tab_index
                        disabled=move || !look().enabled
                        on:change=move |event| {
                            let field: web_sys::HtmlSelectElement = event_target(&event);
                            let index = field.selected_index();
                            let value = choices.with_value(|choices| choices.get(index.max(0) as usize).map(|choice| choice.value.clone()));
                            if let (true, Some(value)) = (index >= 0, value) {
                                bar.choose.run((picked.clone(), value));
                            }
                        }>
                        {node.choices.iter().map(|choice| view! { <option value=choice.label.clone()>{choice.label.clone()}</option> }).collect_view()}
                    </select>
                </label>
            }
            .into_any()
        }
        NodeKind::Combo => {
            let current = move || match look().value {
                Reading::Known(value) => stored.with_value(|node| shown_value(node, &value)),
                // The selected cells differ, or the answer is on its way.
                _ => String::new(),
            };
            let field = NodeRef::<leptos::html::Input>::new();
            let put = move |text: &str| {
                if let Some(field) = field.get_untracked() {
                    field.set_value(text);
                }
            };
            let typed = id.clone();
            let picked = id.clone();
            let chosen = move |id: &str, text: &str| {
                let wanted = text.trim();
                let value = stored.with_value(|node| {
                    node.choices.iter().find(|choice| choice.label.eq_ignore_ascii_case(wanted)).map(|choice| choice.value.clone())
                });
                bar.choose.run((id.to_owned(), value.unwrap_or_else(|| Value::String(text.to_owned()))));
                // What the command made of it is shown, also when it refused.
                put(&untrack(current));
            };
            // The arrows walk the choices in the box; Enter applies the one that is there.
            let walk = move |down: bool| {
                let Some(now) = field.get_untracked().map(|field| field.value()) else { return };
                stored.with_value(|node| {
                    let at = node.choices.iter().position(|choice| choice.label == now);
                    let to = match (at, down) {
                        (Some(at), true) => at + 1,
                        (Some(at), false) => at.wrapping_sub(1),
                        (None, _) => 0,
                    };
                    if let Some(choice) = node.choices.get(to) {
                        put(&choice.label);
                    }
                });
            };
            view! {
                <span class="dna-bar-field" data-kind="combo" data-unbuilt=unbuilt title=move || look().reason.unwrap_or_else(|| stored.with_value(|node| node.label.clone()))>
                    // Boxes under each other, such as Width, Height and Scale, say what they are.
                    {(in_menu || matches!(node.line, Some(NodeLine::FirstOfThree | NodeLine::SecondOfThree | NodeLine::ThirdOfThree)))
                        .then(|| view! { <span class="dna-bar-caption">{node.label.clone()}</span> })}
                    <span class="dna-bar-box" data-wide=wide(&node)>
                        <input type="text" node_ref=field data-node=id data-command=node.command.clone() tabindex=tab_index
                            aria-label=node.label.clone() placeholder=node.label.clone() disabled=move || !look().enabled
                            prop:value=current
                            on:focus=move |_| if let Some(field) = field.get_untracked() { field.select() }
                            on:blur=move |_| put(&untrack(current))
                            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                if event.is_composing() || event.alt_key() || event.ctrl_key() || event.meta_key() {
                                    return;
                                }
                                match event.key().as_str() {
                                    "Enter" => chosen(&typed, &event_target_value(&event)),
                                    "ArrowDown" => walk(true),
                                    "ArrowUp" => walk(false),
                                    _ => return,
                                }
                                event.prevent_default();
                                event.stop_propagation();
                            }/>
                        {(!node.choices.is_empty()).then(|| view! {
                            <select data-node-choices=picked.clone() tabindex="-1" aria-label=format!("{} choices", node.label)
                                disabled=move || !look().enabled
                                on:change=move |event| {
                                    let field: web_sys::HtmlSelectElement = event_target(&event);
                                    let label = field.value();
                                    // The same choice can be made again.
                                    field.set_selected_index(-1);
                                    if !label.is_empty() {
                                        chosen(&picked, &label);
                                    }
                                }>
                                <option value="" selected=true hidden=true></option>
                                {node.choices.iter().map(|choice| view! { <option value=choice.label.clone()>{choice.label.clone()}</option> }).collect_view()}
                            </select>
                        })}
                    </span>
                </span>
            }
            .into_any()
        }
        NodeKind::Menu | NodeKind::Button | NodeKind::Toggle | NodeKind::Split => {
            let opens = node.opens();
            let split = node.kind == NodeKind::Split;
            let toggle = node.kind == NodeKind::Toggle;
            let open = {
                let id = id.clone();
                move || bar.nav.with(|nav| nav.open_path(&bar.shown.get()).contains(&id.as_str()))
            };
            let checked = move || match look().checked {
                Reading::Known(true) => Some("true"),
                Reading::Known(false) => Some("false"),
                Reading::Mixed => Some("mixed"),
                _ => None,
            };
            let role = match (in_menu, toggle) {
                (true, true) => "menuitemcheckbox",
                (true, false) => "menuitem",
                (false, _) if bar.kind.menus() => "menuitem",
                (false, _) => "button",
            };
            let shortcut = node.command.as_ref().and_then(|command| bar.shortcuts.with_value(|all| all.get(command).cloned()));
            // Opening or closing the node's menu, for a click on a menu or on a split's arrow.
            let flip = {
                let id = id.clone();
                let open = open.clone();
                move || {
                    let tree = bar.shown.get_untracked();
                    let was_open = untrack(&open);
                    bar.nav.update(|nav| {
                        nav.focus_node(&tree, &id);
                        if !was_open {
                            nav.descend(&tree);
                        }
                    });
                }
            };
            // While one menu of a menu bar is open, the pointer opens the others by passing over them.
            let pass = {
                let open = open.clone();
                let flip = flip.clone();
                let id = id.clone();
                move |_| {
                    let another = bar.nav.with_untracked(|nav| !nav.open.is_empty()) && !untrack(&open);
                    if bar.kind.menus() && !in_menu && opens && another {
                        flip();
                        bar.passed.set_value(Some(id.clone()));
                    }
                }
            };
            let click = {
                let id = id.clone();
                let flip = flip.clone();
                move |event: leptos::ev::MouseEvent| {
                    // The press that follows the pointer onto a menu keeps it open; the next one closes it.
                    let passed = bar.passed.try_update_value(Option::take).flatten();
                    if opens && !split {
                        if passed.as_ref() != Some(&id) {
                            flip();
                        }
                    } else if !stored.with_value(|node| bar.clicked_again(node, event.detail())) {
                        bar.invoke.run(id.clone());
                    }
                }
            };
            let children = StoredValue::new(node.children.clone());
            let menu_label = node.label.clone();
            let palette = is_palette(&node);
            let gallery = Gallery::of(&node).map(Gallery::name).or_else(|| shapes::fills(&node).then_some("shapes"));
            let in_group = |line: NodeLine| bar.kind.grouped() && !in_menu && node.line == Some(line);
            let corner = in_group(NodeLine::Corner);
            let pictured = if corner {
                Some(view! { <span aria-hidden="true">"↘"</span> }.into_any())
            } else {
                picture(&node)
            };
            let pictured = match pictured {
                Some(_) if node.remember => Some((move || stored.with_value(|node| picture(&bar.faced(node)).or_else(|| picture(node)))).into_any()),
                pictured => pictured,
            };
            // A toolbar shows only the picture, except on a ribbon's tall button and where the node asks for its label, and says the rest when the pointer rests on it.
            let bare = pictured.is_some() && !in_group(NodeLine::Tall) && !(node.captioned && !in_menu && bar.kind.grouped()) && (!in_menu || node.icon.as_deref().is_some_and(|icon| is_color(icon) || icon.starts_with("line-") || shapes::is_shape(icon) || style_gallery::is_sample(icon)));
            let hint = {
                let chord = shortcut.clone();
                move || look().reason.or_else(|| bare.then(|| (stored.with_value(|node| bar.faced(node)).label, &chord)).map(|(label, chord)| match chord {
                    Some(chord) => format!("{label} ({chord})"),
                    None => label,
                }))
            };
            let color = move || stored.with_value(|node| {
                split.then(|| bar.args(node).as_str().and_then(color_shown)).flatten()
            });
            let tall = in_group(NodeLine::Tall);
            // Protect Sheet is called Unprotect Sheet while the sheet is protected.
            let called = {
                let look = look.clone();
                let label = node.label.clone();
                Memo::new(move |_| look().caption.map_or_else(|| label.clone(), str::to_owned))
            };
            let mnemonic = node.mnemonic;
            let named = move || {
                let label = called.get();
                if tall {
                    let (first, second) = tall_lines(face(&label));
                    view! { <span>{first.to_owned()}</span>{second.map(|second| view! { <span>{second.to_owned()}</span> })} }.into_any()
                } else if bar.kind.grouped() && !in_menu {
                    caption(face(&label), mnemonic)
                } else {
                    caption(&label, mnemonic)
                }
            };
            let open_for_menu = open.clone();
            let open_for_main = open.clone();
            view! {
                <span class="dna-bar-entry" data-kind=kind_name(node.kind) data-unbuilt=unbuilt data-open=move || open().to_string()
                    hidden=move || look().hidden
                    on:pointerenter=pass>
                    <button type="button" class="dna-bar-item" role=role data-node=id.clone()
                        data-pictured=bare.then_some("true") aria-label=move || bare.then(|| called.get())
                        style:--dna-bar-color=color
                        data-command=node.command.clone() tabindex=tab_index
                        aria-disabled=move || (!look().enabled).to_string()
                        aria-checked=move || (toggle && in_menu).then(checked).flatten()
                        aria-pressed=move || ((toggle || split) && !in_menu).then(checked).flatten()
                        aria-haspopup=(opens && !split).then_some("menu")
                        aria-expanded=move || (opens && !split).then(|| open_for_main().to_string())
                        aria-keyshortcuts=shortcut.clone()
                        title=hint
                        // The caret stays where it is: a click runs the command and moves no focus.
                        on:mousedown=move |event| event.prevent_default()
                        on:click=click>
                        {pictured}
                        {(!bare).then(|| view! { <span class="dna-bar-label">{named}</span> })}
                        {shortcut.clone().filter(|_| in_menu).map(|chord| view! { <kbd>{chord}</kbd> })}
                    </button>
                    {split.then(|| {
                        let open = open.clone();
                        let flip = flip.clone();
                        view! {
                            <button type="button" class="dna-bar-arrow" tabindex="-1" data-node-open=id.clone()
                                aria-haspopup="menu" aria-expanded=move || open().to_string()
                                aria-label=format!("{} options", node.label)
                                on:mousedown=move |event| event.prevent_default()
                                on:click=move |_| flip()>"▾"</button>
                        }
                    })}
                    {move || open_for_menu().then(|| {
                        let menu = NodeRef::<leptos::html::Div>::new();
                        let room = with_room(menu);
                        // A menu that opens no other one can scroll.
                        let long = gallery.is_none() && children.with_value(|children| children.len() > 30 && children.iter().all(|child| child.children.is_empty()));
                        view! {
                            <div class="dna-bar-menu" role="menu" data-palette=palette.then_some("true") data-gallery=gallery aria-label=menu_label.clone()
                                data-long=long.then_some("true") data-side=move || room.get().0 style:translate=move || room.get().1 node_ref=menu>
                                {level(bar, children.get_value(), true)}
                            </div>
                        }
                    })}
                </span>
            }
            .into_any()
        }
    }
}

/// Where an open menu goes when it would leave the window: `end` once it has been drawn past the edge, and as far
/// up as its last entries need.
fn with_room(menu: NodeRef<leptos::html::Div>) -> RwSignal<(Option<&'static str>, Option<String>)> {
    let place = RwSignal::new((None, None));
    menu.on_load(move |menu| {
        request_animation_frame(move || {
            let size = |size: Result<leptos::wasm_bindgen::JsValue, _>| size.ok().and_then(|size| size.as_f64()).unwrap_or(f64::INFINITY);
            let (width, height) = (size(window().inner_width()), size(window().inner_height()));
            let rect = menu.get_bounding_client_rect();
            // A menu that is wider than the room on the other side stays where it is.
            let side = (rect.right() > width && rect.left() >= rect.width()).then_some("end");
            let up = (rect.bottom() - height).min(rect.top());
            let shift = (up > 0.0).then(|| format!("0 {}px", -up.ceil()));
            if side.is_some() || shift.is_some() {
                place.try_set((side, shift));
            }
        });
    });
    place
}

/// The descriptors of the menu bar and the toolbar blocks. Each takes its nodes as a property, which the
/// document check reads as a tree of command nodes.
pub fn block_specs() -> [BlockSpec; 2] {
    let schema = json!({
        "type": "object",
        "properties": {
            "label": { "type": "string" },
            "nodes": { "type": "array", "format": COMMAND_NODES },
        },
        "required": ["nodes"],
        "additionalProperties": false,
    });
    let build = |id: &str, label: &str, example: Value| {
        let mut spec = BlockSpec::new(id, label, &[Region::Chrome, Region::Page])
            .states(&["closed", "open", "overflowing"])
            .focus(BlockFocus::Owns);
        spec.props_schema = schema.clone();
        spec.example(json!({}), json!({ "label": label, "nodes": example }))
    };
    [
        build(
            "menu-bar",
            "Menu bar",
            json!([{ "id": "menu.view", "kind": "menu", "label": "View", "mnemonic": "V", "children": [
                { "id": "menu.view.soon", "kind": "button", "label": "Arrange",
                  "unavailable": { "owner": "dc-n5uh3", "reason": "An example entry" } },
            ] }]),
        ),
        build(
            "toolbar",
            "Toolbar",
            json!([{ "id": "tools.soon", "kind": "button", "label": "Arrange",
                "unavailable": { "owner": "dc-n5uh3", "reason": "An example entry" } }]),
        ),
    ]
}

fn mount(kind: BarKind, part: PartContext) -> AnyView {
    let tree = part
        .props
        .get("nodes")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<CommandNode>>(value).ok())
        .unwrap_or_default();
    command_bar(part.session, part.id, kind, part.label, tree)
}

/// The descriptor of the ribbon group block: one group of a ribbon profile, drawn as a toolbar. It names the
/// group by its place in the profile, so the buttons, their key tips and their Office identifiers are the
/// profile's and the page repeats none of them.
pub fn ribbon_group_spec() -> BlockSpec {
    let mut spec = BlockSpec::new("ribbon-group", "Ribbon group", &[Region::Chrome, Region::Page])
        .states(&["shown", "overflowing", "missing"])
        .focus(BlockFocus::Owns);
    spec.props_schema = json!({
        "type": "object",
        "properties": {
            "label": { "type": "string" },
            "profile": { "type": "string" },
            "group": { "type": "string" },
        },
        "required": ["group"],
        "additionalProperties": false,
    });
    spec.example(json!({}), json!({ "group": "home-font" }))
}

/// The nodes of a profile's group and its label, or why there are none.
pub fn ribbon_group(profile: Option<&str>, group: &str) -> Result<(String, Vec<CommandNode>), String> {
    use dna_skin_runtime::ribbon::RibbonProfile;
    let name = profile.unwrap_or(&RibbonProfile::excel().id);
    let resolved = RibbonProfile::resolved(name).ok_or_else(|| format!("There is no ribbon profile {name}"))?;
    let place = resolved.control(group).ok_or_else(|| format!("The profile {name} has no place {group}"))?;
    let nodes = resolved.nodes(group);
    if nodes.is_empty() {
        return Err(format!("{} holds nothing to show", place.label));
    }
    Ok((place.label.clone(), nodes))
}

fn mount_ribbon_group(part: PartContext) -> AnyView {
    let text = |name: &str| part.props.get(name).and_then(Value::as_str).map(str::to_owned);
    let group = text("group").unwrap_or_default();
    match ribbon_group(text("profile").as_deref(), &group) {
        Ok((label, nodes)) => {
            let label = text("label").unwrap_or(label);
            view! {
                <div class="dna-ribbon-group" data-dnacalc="ribbon-group" data-group=group>
                    {command_bar(part.session, part.id, BarKind::Group, label.clone(), nodes)}
                    <span class="dna-ribbon-group-label" aria-hidden="true">{label}</span>
                </div>
            }
            .into_any()
        }
        Err(reason) => view! {
            <p class="dna-page-card" data-dnacalc="ribbon-group" data-state="missing" role="status">{reason}</p>
        }
        .into_any(),
    }
}

/// The descriptor of the ribbon block: the whole ribbon that a view document holds as its own.
pub fn ribbon_spec() -> BlockSpec {
    let mut spec = BlockSpec::new("ribbon", "Ribbon", &[Region::Chrome]).states(&["shown", "folded"]).focus(BlockFocus::Owns);
    spec.props_schema = json!({
        "type": "object",
        "properties": { "profile": { "type": "string" }, "revision": { "type": "string" }, "tabs": { "type": "array" } },
        "required": ["profile", "tabs"],
        "additionalProperties": false,
    });
    spec.example(json!({}), json!({ "profile": "excel-365-win-en-us", "tabs": [
        { "id": "home", "label": "Home", "keytip": "H", "items": [
            { "id": "home.soon", "kind": "button", "label": "Arrange",
              "unavailable": { "owner": "dc-x7czy", "reason": "An example entry" } },
        ] },
    ] }))
}

/// The tabs of a registered ribbon profile, as [`ribbon`] draws them.
pub fn profile_tabs(profile: &str) -> Option<Vec<ViewToolbar>> {
    use dna_skin_runtime::ribbon::RibbonProfile;
    Some(RibbonProfile::named(profile)?.snapshot().tabs)
}

/// The command that folds a ribbon to its tabs and unfolds it. The shell registers it.
pub const FOLD_RIBBON: &str = "shell.toggle-ribbon";

/// A window lower than this many pixels draws a ribbon's groups in one line (the page's rule: 38rem).
const LOW_WINDOW: f64 = 608.0;
/// A first guess at the width of a group drawn as one button, before one has been measured: its edges and
/// each letter of its name, in pixels.
const BUTTON_EDGE: f64 = 28.0;
const BUTTON_LETTER: f64 = 7.0;

/// The tab each ribbon shows, by the ribbon's mount.
#[derive(Clone, Copy, Default)]
struct RibbonTabs(RwSignal<BTreeMap<String, String>>);

/// The last tab of its own each ribbon showed, by the ribbon's mount: where it goes back to when a contextual
/// tab's selection is gone.
#[derive(Clone, Copy, Default)]
struct RibbonLasting(RwSignal<BTreeMap<String, String>>);

/// The keys of the groups [`ribbon_groups`] gives, in the same order: the separator's own, and none for
/// items before the first separator.
fn group_keys(items: &[CommandNode]) -> Vec<String> {
    let mut keys: Vec<(String, bool)> = Vec::new();
    for item in items {
        if item.kind == NodeKind::Separator {
            keys.push((item.id.clone(), false));
        } else if let Some((_, held)) = keys.last_mut() {
            *held = true;
        } else {
            keys.push((String::new(), true));
        }
    }
    keys.into_iter().filter(|(_, held)| *held).map(|(key, _)| key).collect()
}

/// The groups of a ribbon tab: each begins at a separator, whose label is the group's name.
fn ribbon_groups(items: &[CommandNode]) -> Vec<(String, Vec<CommandNode>)> {
    let mut groups: Vec<(String, Vec<CommandNode>)> = Vec::new();
    for item in items {
        if item.kind == NodeKind::Separator {
            groups.push((item.label.clone(), Vec::new()));
        } else if let Some((_, held)) = groups.last_mut() {
            held.push(item.clone());
        } else {
            groups.push((String::new(), vec![item.clone()]));
        }
    }
    groups.retain(|(_, held)| !held.is_empty());
    groups
}

/// The tab a ribbon opens on: the first with a named group. One that runs a command is none.
fn opening_tab(tabs: &[ViewToolbar]) -> Option<&ViewToolbar> {
    let named = |tab: &&ViewToolbar| tab.items.iter().any(|item| item.kind == NodeKind::Separator && !item.label.is_empty());
    let shows = || tabs.iter().filter(|tab| tab.command.is_none());
    shows().find(named).or_else(|| shows().next())
}

/// Draws a view's own ribbon. `id` names the mount. Folded, only the tabs show, and choosing one asks `unfold`.
pub fn ribbon(session: Session, id: String, tabs: Vec<ViewToolbar>, folded: Signal<bool>, unfold: Callback<()>) -> AnyView {
    ribbon_with(session, id, tabs, Vec::new(), BTreeMap::new(), folded, unfold)
}

/// The contextual sets of a registered ribbon profile, as [`ribbon_with`] draws them.
pub fn profile_contextual(profile: &str) -> Vec<ContextTabs> {
    dna_skin_runtime::ribbon::RibbonProfile::named(profile).map(|profile| profile.contextual()).unwrap_or_default()
}

/// The measured order in which the groups of a registered profile's tabs give way in a narrow window, by tab,
/// as [`ribbon_with`] takes it.
pub fn profile_steps(profile: &str) -> BTreeMap<String, Vec<fit::Step>> {
    dna_skin_runtime::ribbon::RibbonProfile::named(profile).map(fit::steps).unwrap_or_default()
}

/// [`ribbon`], with the tabs that stand after its own while their kind of thing is selected
/// ([`Session::selection_targets`]). Selecting such a thing shows the tabs and leaves the person on theirs;
/// when it is deselected the ribbon is back on the tab it was on before.
pub fn ribbon_with(
    session: Session, id: String, tabs: Vec<ViewToolbar>, sets: Vec<ContextTabs>, steps: BTreeMap<String, Vec<fit::Step>>, folded: Signal<bool>,
    unfold: Callback<()>,
) -> AnyView {
    let steps = StoredValue::new(steps);
    // The level each tab's groups were at when it was last drawn, so that coming back to a tab draws it so at once.
    let kept_levels = StoredValue::new(BTreeMap::<String, Vec<usize>>::new());
    let state = session.local::<RibbonTabs>().0;
    let lasting = session.local::<RibbonLasting>().0;
    let opening = opening_tab(&tabs).map(|tab| tab.id.clone()).unwrap_or_default();
    let tabs = StoredValue::new(tabs);
    let sets = StoredValue::new(sets);
    let mount = StoredValue::new(id);
    // The tabs that show their items now: the ribbon's own, and those of the sets whose kind is selected.
    let strip_tabs = Memo::new(move |_| {
        let selected = session.selection_targets();
        tabs.with_value(|tabs| sets.with_value(|sets| context::strip(tabs, sets, &selected)))
    });
    let known = move |id: &str| strip_tabs.with_untracked(|strip| strip.iter().any(|tab| tab.id == id));
    let shown = Memo::new(move |_| {
        let of = |held: RwSignal<BTreeMap<String, String>>| held.with(|held| mount.with_value(|mount| held.get(mount).cloned()));
        let (chosen, before) = (of(state), of(lasting));
        strip_tabs.with(|strip| context::open_tab(strip, chosen.as_deref(), before.as_deref(), &opening))
    });
    let choose = move |id: String| {
        if known(&id) && untrack(|| shown.get()) != id {
            if strip_tabs.with_untracked(|strip| strip.iter().any(|tab| tab.id == id && tab.set.is_none())) {
                lasting.update(|held| drop(held.insert(mount.get_value(), id.clone())));
            }
            state.update(|chosen| drop(chosen.insert(mount.get_value(), id)));
        }
    };
    // Every tab with its set's name, own tabs first.
    let every = move || -> Vec<(ViewToolbar, Option<String>)> {
        let own = tabs.with_value(|tabs| tabs.iter().cloned().map(|tab| (tab, None)).collect::<Vec<_>>());
        let brought = sets.with_value(|sets| sets.iter()
            .flat_map(|set| set.tabs.iter().cloned().map(|tab| (tab, Some(set.label.clone())))).collect::<Vec<_>>());
        own.into_iter().chain(brought).collect()
    };
    // The keys after Alt show the tab they go into.
    Effect::new(move |_| {
        let Some(first) = session.key_tip_path().and_then(|path| path.split(' ').next().map(str::to_owned)) else { return };
        if let Some(id) = every().into_iter().find(|(tab, _)| tab.keytip.as_deref() == Some(first.as_str())).map(|(tab, _)| tab.id) {
            choose(id);
        }
    });
    let strip = NodeRef::<leptos::html::Div>::new();
    let on_key = move |event: leptos::ev::KeyboardEvent| {
        if event.is_composing() || event.ctrl_key() || event.alt_key() || event.meta_key() || event.shift_key() {
            return;
        }
        let ids: Vec<String> = strip_tabs.with_untracked(|strip| strip.iter().map(|tab| tab.id.clone()).collect());
        if ids.is_empty() {
            return;
        }
        let at = ids.iter().position(|id| *id == untrack(|| shown.get())).unwrap_or(0);
        let to = match event.key().as_str() {
            "ArrowLeft" => (at + ids.len() - 1) % ids.len(),
            "ArrowRight" => (at + 1) % ids.len(),
            "Home" => 0,
            "End" => ids.len() - 1,
            _ => return,
        };
        choose(ids[to].clone());
        event.prevent_default();
        event.stop_propagation();
        let tab = strip.get_untracked()
            .and_then(|strip| strip.query_selector(&format!("[data-ribbon-tab='{}']", ids[to])).ok().flatten())
            .and_then(|tab| tab.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(tab) = tab {
            let _ = tab.focus();
        }
    };
    view! {
        <div class="dna-ribbon" data-dnacalc="ribbon" data-folded=move || folded.get().to_string()>
            <div class="dna-ribbon-tabs">
                {tabs.get_value().into_iter().filter_map(|tab| {
                    let command = CommandId::from(tab.command?.as_str());
                    Some(view! {
                        <button type="button" data-ribbon-tab=tab.id data-command=command.to_string()
                            on:mousedown=move |event| event.prevent_default()
                            on:click=move |_| {
                                let _ = session.run(&Invocation { command: command.clone(), args: Value::Null });
                            }>{tab.label}</button>
                    })
                }).collect_view()}
                <div role="tablist" aria-label="Ribbon tabs" data-dna-key-component="ribbon" node_ref=strip on:keydown=on_key>
                {move || every().into_iter().filter(|(tab, _)| strip_tabs.with(|strip| strip.iter().any(|shown| shown.id == tab.id))).map(|(tab, set)| {
                    let (id, pressed) = (tab.id.clone(), tab.id.clone());
                    let current = Memo::new(move |_| shown.get() == id);
                    view! {
                        <button type="button" role="tab" data-ribbon-tab=tab.id data-contextual=set.clone() title=set
                            aria-selected=move || current.get().to_string()
                            tabindex=move || if current.get() { "0" } else { "-1" }
                            on:mousedown=move |event| event.prevent_default()
                            on:click=move |_| {
                                choose(pressed.clone());
                                if untrack(|| folded.get()) {
                                    unfold.run(());
                                }
                            }>{tab.label}</button>
                    }
                }).collect_view()}
                </div>
                // Excel's arrow at the end of the ribbon.
                <button type="button" class="dna-ribbon-fold" data-command=FOLD_RIBBON aria-keyshortcuts="Control+F1"
                    aria-label=move || if folded.get() { "Expand the Ribbon" } else { "Collapse the Ribbon" }
                    title=move || if folded.get() { "Expand the Ribbon (Ctrl+F1)" } else { "Collapse the Ribbon (Ctrl+F1)" }
                    aria-expanded=move || (!folded.get()).to_string()
                    disabled=move || session.mode().editing()
                    on:mousedown=move |event| event.prevent_default()
                    on:click=move |_| { let _ = session.command(FOLD_RIBBON); }>
                    <svg class="dna-bar-icon" viewBox="0 0 16 16" aria-hidden="true">
                        <path d=move || if folded.get() { "M4 6l4 4 4-4" } else { "M4 10l4-4 4 4" }></path>
                    </svg>
                </button>
            </div>
            {move || (!folded.get()).then(|| {
                let id = shown.get();
                let tab = every().into_iter().map(|(tab, _)| tab).find(|tab| tab.id == id)?;
                let groups = ribbon_groups(&tab.items);
                let count = groups.len();
                // The steps by which this tab's groups give way, and the level each group is at: 0 in full.
                let plan = StoredValue::new(steps.with_value(|steps| fit::Plan::of(&group_keys(&tab.items), steps.get(&tab.id).map(Vec::as_slice))));
                let tab_id = StoredValue::new(tab.id.clone());
                let before = kept_levels.with_value(|kept| kept.get(&tab.id).filter(|levels| levels.len() == count).cloned());
                let levels = RwSignal::new(before.unwrap_or_else(|| vec![0; count]));
                let flyout = RwSignal::new(None::<usize>);
                let crowded = RwSignal::new(false);
                let panel = NodeRef::<leptos::html::Div>::new();
                // Whether the window was low when the widths were measured, and each group's width by level.
                let measured = StoredValue::new((None::<bool>, vec![BTreeMap::<usize, f64>::new(); count]));
                let names = StoredValue::new(groups.iter().map(|(label, _)| label.chars().count()).collect::<Vec<usize>>());
                let refit = move || {
                    let Some(panel) = panel.try_get_untracked().flatten() else { return };
                    let low = web_sys::window().and_then(|window| window.inner_height().ok()).and_then(|height| height.as_f64()).is_some_and(|height| height < LOW_WINDOW);
                    if measured.with_value(|(was, _)| was.is_some_and(|was| was != low)) {
                        // The groups have another height now, and with it other widths: measure all again from full.
                        measured.set_value((Some(low), vec![BTreeMap::new(); count]));
                        if levels.with_untracked(|levels| levels.iter().any(|level| *level != 0)) {
                            levels.set(vec![0; count]);
                            return;
                        }
                    }
                    let drawn = panel.children();
                    let group = |at: usize| drawn.item(at as u32).and_then(|group| group.dyn_into::<web_sys::HtmlElement>().ok());
                    let now = levels.get_untracked();
                    let room = f64::from(panel.client_width());
                    let fitted = measured.try_update_value(|(was, widths)| {
                        *was = Some(low);
                        for (at, level) in now.iter().enumerate() {
                            if let Some(group) = group(at) {
                                widths[at].insert(*level, f64::from(group.offset_width()));
                            }
                        }
                        let mut width = |at: usize, level: usize| -> f64 {
                            if let Some(wide) = widths[at].get(&level) {
                                return *wide;
                            }
                            let full = widths[at].get(&0).copied().unwrap_or(0.0);
                            let (button, is_button) = plan.with_value(|plan| (plan.is_button(at, level), plan.is_button(at, now[at])));
                            if button {
                                // Not drawn as a button yet: a guess, never wider than the group in full.
                                return (BUTTON_EDGE + BUTTON_LETTER * names.with_value(|names| names[at]) as f64).min(full);
                            }
                            let Some(group) = group(at).filter(|_| !is_button) else { return full };
                            // A form not drawn yet: draw it for this moment and measure it.
                            let held = group.get_attribute("data-form").unwrap_or_default();
                            let _ = group.set_attribute("data-form", &plan.with_value(|plan| plan.form(at, level).to_owned()));
                            let wide = f64::from(group.offset_width());
                            let _ = group.set_attribute("data-form", &held);
                            widths[at].insert(level, wide);
                            wide
                        };
                        let next = plan.with_value(|plan| plan.levels(room, &mut width));
                        let taken: f64 = next.iter().enumerate().map(|(at, level)| width(at, *level)).sum();
                        (next, taken)
                    });
                    let Some((next, taken)) = fitted else { return };
                    // Every step is taken and the row is still too wide: it goes on in a second row.
                    let over = taken > room + 0.5;
                    if crowded.get_untracked() != over {
                        crowded.set(over);
                    }
                    if levels.with_untracked(|levels| *levels != next) {
                        kept_levels.update_value(|kept| drop(kept.insert(tab_id.get_value(), next.clone())));
                        levels.set(next);
                    }
                };
                // After each drawing and each change of the window's size.
                Effect::new(move |_| {
                    levels.track();
                    request_animation_frame(refit);
                });
                let resized = window_event_listener(leptos::ev::resize, move |_| refit());
                let away = window_event_listener(leptos::ev::pointerdown, move |event| {
                    let Some(open) = flyout.get_untracked() else { return };
                    let inside = panel.get_untracked().and_then(|panel| panel.children().item(open as u32))
                        .zip(element(event.target())).is_some_and(|(group, target)| group.contains(Some(&target)));
                    if !inside {
                        flyout.set(None);
                    }
                });
                on_cleanup(move || {
                    resized.remove();
                    away.remove();
                });
                on_escape_elsewhere(move |focused| {
                    let Some(open) = flyout.get_untracked() else { return false };
                    let inside = panel.get_untracked().and_then(|panel| panel.children().item(open as u32))
                        .zip(focused).is_some_and(|(group, focused)| group.contains(Some(focused)));
                    if !inside {
                        flyout.set(None);
                    }
                    !inside
                });
                let groups = groups.into_iter().enumerate().map(|(index, (label, nodes))| {
                    let bar = format!("{}/{}/{index}", mount.get_value(), tab.id);
                    let named = if label.is_empty() { tab.label.clone() } else { label.clone() };
                    let group = label.clone();
                    let level = Memo::new(move |_| levels.with(|levels| levels.get(index).copied().unwrap_or(0)));
                    let is_narrow = Memo::new(move |_| plan.with_value(|plan| plan.is_button(index, level.get())));
                    let form = move || plan.with_value(|plan| plan.form(index, level.get()).to_owned());
                    let open = Memo::new(move |_| flyout.get() == Some(index));
                    let whole = StoredValue::new((bar, named, nodes, label));
                    let full = move || whole.with_value(|(bar, named, nodes, label)| view! {
                        {command_bar(session, bar.clone(), BarKind::Group, named.clone(), nodes.clone())}
                        <span class="dna-ribbon-group-label" aria-hidden="true">{label.clone()}</span>
                    });
                    view! {
                        <div class="dna-ribbon-group" data-dnacalc="ribbon-group" data-group=group
                            data-narrow=move || is_narrow.get().to_string() data-form=form
                            on:keydown=move |event| {
                                if event.key() == "Escape" && untrack(|| open.get()) {
                                    flyout.set(None);
                                    event.stop_propagation();
                                }
                            }>
                            {move || if is_narrow.get() {
                                let (name, picture) = whole.with_value(|(_, named, nodes, _)| (named.clone(), first_picture(nodes)));
                                view! {
                                    <button type="button" class="dna-ribbon-group-button" aria-haspopup="true"
                                        aria-expanded=move || open.get().to_string()
                                        on:mousedown=move |event| event.prevent_default()
                                        on:click=move |_| flyout.update(|now| *now = if *now == Some(index) { None } else { Some(index) })>
                                        {picture}<span class="dna-ribbon-group-name">{name}</span>
                                    </button>
                                    {move || open.get().then(|| {
                                        // Towards the side with room: a group in the right half opens leftwards.
                                        let side = panel.get_untracked().zip(panel.get_untracked().and_then(|panel| panel.children().item(index as u32)))
                                            .and_then(|(panel, group)| Some((panel.get_bounding_client_rect(), group.get_bounding_client_rect())))
                                            .map_or("start", |(panel, group)| if group.left() - panel.left() > panel.width() / 2.0 { "end" } else { "start" });
                                        // It closes when a command has run: after a press that leaves no menu open and
                                        // no box being typed in.
                                        let ran = move |_| request_animation_frame(move || {
                                            let Some(group) = panel.try_get_untracked().flatten().and_then(|panel| panel.children().item(index as u32)) else { return };
                                            let menu = group.query_selector("[data-open=true]").ok().flatten().is_some();
                                            let typing = document().active_element()
                                                .is_some_and(|active| group.contains(Some(&active)) && matches!(active.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA"));
                                            if !menu && !typing && flyout.get_untracked() == Some(index) {
                                                flyout.set(None);
                                            }
                                        });
                                        view! { <div class="dna-ribbon-flyout" data-side=side on:click=ran>{full()}</div> }
                                    })}
                                }.into_any()
                            } else {
                                full().into_any()
                            }}
                        </div>
                    }
                }).collect_view();
                Some(view! { <div class="dna-ribbon-panel" role="tabpanel" aria-label=tab.label.clone() data-crowded=move || crowded.get().to_string() node_ref=panel>{groups}</div> })
            }).flatten()}
        </div>
    }
    .into_any()
}

/// The picture of a group drawn as one button: that of its first command that has one.
fn first_picture(nodes: &[CommandNode]) -> Option<AnyView> {
    nodes.iter().find_map(|node| node.icon.as_deref().and_then(crate::icons::picture).map(|inside| view! {
        <svg class="dna-bar-icon" viewBox="0 0 16 16" aria-hidden="true" inner_html=inside></svg>
    }.into_any()).or_else(|| first_picture(&node.children)))
}

fn mount_ribbon(part: PartContext) -> AnyView {
    let tabs = part.props.get("tabs").cloned().and_then(|tabs| serde_json::from_value(tabs).ok()).unwrap_or_default();
    ribbon(part.session, part.id, tabs, Signal::stored(false), Callback::new(|()| ()))
}

/// Registers the menu bar, the toolbar, the ribbon and the ribbon group with the kit's own blocks.
pub(crate) fn install_blocks(blocks: &mut crate::view::InstalledBlocks) {
    let [menu, toolbar] = block_specs();
    blocks.install(menu, |part| mount(BarKind::Menu, part));
    blocks.install(toolbar, |part| mount(BarKind::Toolbar, part));
    blocks.install(ribbon_group_spec(), mount_ribbon_group);
    blocks.install(ribbon_spec(), mount_ribbon);
}

#[cfg(test)]
mod tests {
    use super::*;
    use dna_skin_runtime::blocks::Placement;

    #[test]
    fn dc_coi23__only_a_split_that_says_so_repeats_its_last_entry() {
        let tabs = profile_tabs("excel-365-win-en-us").unwrap();
        let home = &tabs.iter().find(|tab| tab.label == "Home").unwrap().items;
        let split = |id: &str| remembering(home, id).map(|split| split.label.clone());
        assert_eq!(split("h-b-a").as_deref(), Some("Borders"));
        assert_eq!(split("h-b-m"), None, "a dialog is opened again from the menu");
        let sum = find(home, "TabHome.GroupEditingExcel.AutoSumMenu").unwrap();
        assert_eq!(sum.children.iter().filter(|child| child.command.is_some()).count(), 6);
        assert!(find(home, "h-b-m").is_some());
        assert!(sum.children.iter().all(|child| split(&child.id).is_none()));
    }

    #[test]
    fn dc_coi23__more_colors_stands_after_the_colors() {
        for place in ["TabHome.GroupFont.CellFillColorPicker", "TabHome.GroupFont.FontColorPicker", "h-o-t", "h-b-i"] {
            let menu = resolved_node(place);
            let more: Vec<_> = menu.children.iter().enumerate().filter(|(_, child)| child.label.starts_with("More Colors")).map(|(at, _)| at).collect();
            assert_eq!(more, [menu.children.len() - 1], "{place}");
        }
    }

    #[test]
    fn dc_coi23__the_number_format_box_names_a_format() {
        let node = resolved_node("TabHome.GroupNumber.NumberFormatGallery");
        let shown = |code: &str| shown_value(&node, &StateValue::Text(code.into()));
        assert_eq!([shown("General"), shown("0.00%"), shown("#,##0.0"), shown("0.00;x"), shown("m/d/yyyy")],
            ["General", "Percentage", "Number", "Custom", "Short Date"]);
    }

    fn resolved_node(place: &str) -> CommandNode {
        let tabs = profile_tabs("excel-365-win-en-us").unwrap();
        tabs.iter().find_map(|tab| find(&tab.items, place)).unwrap().clone()
    }

    #[test]
    fn dc_xsjc1__a_menu_is_unbuilt_when_none_of_its_entries_runs() {
        let missing = |id: &str| {
            let mut node = CommandNode::of(id, NodeKind::Button, "x");
            node.unavailable = Some(dna_skin_runtime::nodes::Unavailable { owner: "dc-x".into(), reason: "Not modelled yet".into() });
            node
        };
        let mut menu = CommandNode::of("menu", NodeKind::Menu, "x");
        menu.children = vec![missing("a"), missing("b")];
        assert!(is_unbuilt(&missing("a")) && is_unbuilt(&menu));
        menu.children.push(CommandNode::of("c", NodeKind::Button, "x"));
        assert!(!is_unbuilt(&menu));
    }

    #[test]
    fn dc_xsjc1__a_tall_buttons_name_stands_in_two_lines() {
        assert_eq!(tall_lines("Conditional Formatting"), ("Conditional ", Some("Formatting")));
        assert_eq!(tall_lines("Sort & Filter"), ("Sort & ", Some("Filter")));
        assert_eq!(tall_lines("Page Break Preview"), ("Page Break ", Some("Preview")));
        assert_eq!(tall_lines("Paste"), ("Paste", None));
        assert_eq!((face("Selection Pane..."), face("Paste")), ("Selection Pane", "Paste"));
    }

    #[test]
    fn dc_xsjc1__a_group_stands_in_blocks_of_one_two_or_three_lines() {
        use NodeLine::{Corner, FirstOfThree, FirstOfTwo, SecondOfThree, SecondOfTwo, Tall, ThirdOfThree};
        let named = |lines: &[Option<NodeLine>]| {
            let nodes = lines.iter().enumerate().map(|(index, line)| {
                let mut node = CommandNode::of(&index.to_string(), NodeKind::Button, "x");
                node.line = *line;
                node
            });
            blocks_of(nodes.collect())
                .iter()
                .map(|block| {
                    let ids = |line: &Vec<CommandNode>| line.iter().map(|node| node.id.clone()).collect::<String>();
                    format!("{} {}", block.form, block.lines.iter().map(ids).collect::<Vec<_>>().join("/"))
                })
                .collect::<Vec<_>>()
        };
        // The clipboard group: a tall button, a column of three and the corner.
        assert_eq!(named(&[Some(Tall), Some(FirstOfThree), Some(SecondOfThree), Some(ThirdOfThree), Some(Corner)]), ["tall 0", "three 1/2/3", "corner 4"]);
        // A toolbar of two lines, and the next one beside it.
        assert_eq!(named(&[Some(FirstOfTwo), Some(FirstOfTwo), Some(SecondOfTwo), Some(FirstOfTwo)]), ["two 01/2", "two 3"]);
        // Tall buttons each have their own block; a second column begins where the lines go up again.
        assert_eq!(named(&[Some(Tall), Some(Tall), Some(FirstOfThree), Some(SecondOfThree), Some(FirstOfThree)]), ["tall 0", "tall 1", "three 2/3", "three 4"]);
        // A group of a view's own that names no lines is one line.
        assert_eq!(named(&[None, None]), ["plain 01"]);
        assert_eq!(named(&[]), [""; 0]);
    }

    fn faults(root: Value) -> Vec<String> {
        let page: calc_skin::Page =
            serde_json::from_value(json!({ "schema": "dna.page/1", "title": "Bars", "root": root })).expect("a page");
        crate::Registry::default()
            .blocks()
            .page_faults(&page, Placement::page())
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__the_bar_blocks_are_installed_and_their_examples_pass_the_check() {
        let blocks = crate::Registry::default().blocks();
        for spec in block_specs() {
            assert_eq!(blocks.get(&spec.id), Some(&spec));
            assert_eq!(faults(spec.example.clone()), [""; 0], "{}", spec.id);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_asxai__a_ribbon_group_is_a_block_that_draws_the_profiles_places() {
        let blocks = crate::Registry::default().blocks();
        let spec = ribbon_group_spec();
        assert_eq!(blocks.get("ribbon-group"), Some(&spec));
        assert_eq!(faults(spec.example.clone()), [""; 0]);
        let part = |props: Value| json!({ "kind": "part", "id": "font", "component": "ribbon-group", "props": props });
        assert_eq!(faults(part(json!({}))), ["root.props · Page part font needs the group property"]);
        let (label, nodes) = ribbon_group(None, "home-font").unwrap();
        let shown: Vec<_> = nodes.iter().map(|node| (node.label.as_str(), node.command.as_deref())).collect();
        assert_eq!(label, "Font");
        assert_eq!(shown, [
            ("Font", Some("grid.font-name")),
            ("Font Size", Some("grid.font-size")),
            ("Increase Font Size", Some("grid.increase-font-size")),
            ("Decrease Font Size", Some("grid.decrease-font-size")),
            ("Bold", Some("grid.bold")),
            ("Italic", Some("grid.italic")),
            ("Underline", Some("grid.underline")),
            ("Borders", Some("grid.bottom-border")),
            ("Fill Color", Some("grid.fill-color")),
            ("Font Color", Some("grid.font-color")),
            ("Format Cell Font", Some("classic.format-cells-font")),
        ]);
        assert_eq!(ribbon_group(None, "home-fonts").unwrap_err(), "The profile excel-365-win-en-us has no place home-fonts");
        assert_eq!(ribbon_group(Some("excel-2003"), "home-font").unwrap_err(), "There is no ribbon profile excel-2003");
        assert_eq!(ribbon_group(None, "h-1").unwrap_err(), "Bold holds nothing to show");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5uh3__a_page_with_a_bad_menu_is_refused_at_the_node() {
        let menu = |nodes: Value| json!({ "kind": "part", "id": "main", "component": "menu-bar", "props": { "nodes": nodes } });
        // Two entries of one menu underline the same letter.
        assert_eq!(
            faults(menu(json!([{ "id": "edit", "kind": "menu", "label": "Edit", "children": [
                { "id": "edit.cut", "kind": "button", "label": "Cut", "mnemonic": "t", "command": "edit.cut" },
                { "id": "edit.paste", "kind": "button", "label": "Paste", "mnemonic": "t", "command": "edit.paste" },
            ] }]))),
            ["root.props.nodes[0].children[1].mnemonic · Page part main · Node edit.paste · t is already taken beside it"]
        );
        assert_eq!(
            faults(menu(json!([{ "id": "edit", "kind": "carousel", "label": "Edit" }]))).len(),
            1,
            "a node of no known kind does not read as nodes"
        );
        assert_eq!(faults(menu(json!("File Edit"))), ["root.props.nodes · Page part main · nodes must be array"]);
        assert_eq!(
            faults(json!({ "kind": "part", "id": "main", "component": "toolbar" })),
            ["root.props · Page part main needs the nodes property"]
        );
    }
}
