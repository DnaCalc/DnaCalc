//! A ribbon tab as one CalcForms form. The commands, their states, the menus and the keys stay with the bar
//! ([`super::command_bar`]); [`layout`] says where the controls stand. This makes the form from both and hands
//! what the person did to it back to the bar. A toolbar is one line of the same controls ([`toolbar`]).

mod layout;

use crate::command_bar::{Bar, is_unbuilt, menu_of, menu_open, shown_value};
use dna_forms::{Arrow, Control, Event, Face, Form, FormView, Handle, Kind, Place, Value as Shown};
use dna_skin_runtime::commands::{KeyInput, Reading};
use dna_skin_runtime::nodes::{Appearance, CommandNode, NodeKind, NodeLine};
use dna_skin_runtime::ribbon::fit::Plan;
use layout::{HEIGHT, LINE, Laid, Part, Shape};
use leptos::prelude::*;
use leptos::web_sys;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// CSS pixels to points.
pub(crate) const POINT: f64 = 0.75;
pub(crate) const PICTURE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 16 16" fill="none" stroke="currentColor""#;
/// The arrow into a corner, for the small button beside a group's name.
const CORNER: &str = r#"<path d="M4 11V4h7 M7.5 7.5l5 5 M12.5 8v4.5H8"/>"#;

/// One group of a tab: how many of the bar's nodes, in their order, are its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub label: String,
    pub count: usize,
}

/// What gives way when the tab is too wide, and how much room there is.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    pub plan: StoredValue<Plan>,
    /// The width there is, in CSS pixels. Nothing gives way in a room of 0, which is not measured yet.
    pub width: Signal<f64>,
    /// A window without room for three lines.
    pub low: Signal<bool>,
    /// The group that is one button and stands open below it.
    pub flyout: RwSignal<Option<usize>>,
    /// One line of controls without a group around them, which never gives way.
    pub toolbar: bool,
}

impl Room {
    /// For one group by itself, which never gives way.
    pub fn enough() -> Self {
        Self {
            plan: StoredValue::new(Plan::of(&[String::new()], Some(&[]))),
            width: Signal::stored(0.),
            low: Signal::stored(false),
            flyout: RwSignal::new(None),
            toolbar: false,
        }
    }
}

/// A group as it is drawn: in full or in a reduced form, or as one button.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    form: String,
    button: bool,
    laid: Laid,
    at: Place,
}

fn text_width(text: &str) -> f64 {
    dna_forms::text_size(text, false, None).0
}

/// Where each group stands, and the form's size.
fn arrange(groups: &[Group], nodes: &[CommandNode], room: Room) -> (Vec<Drawn>, f64, f64) {
    let (width, low) = (room.width.get() * POINT, room.low.get());
    let mut rest = nodes;
    let parts: Vec<&[CommandNode]> = groups
        .iter()
        .map(|group| {
            let (own, after) = rest.split_at(group.count.min(rest.len()));
            rest = after;
            own
        })
        .collect();
    let button = |at: usize| 8. + if low {
        layout::low_width(&groups[at].label, &text_width)
    } else {
        layout::large_width(&layout::two_lines(&groups[at].label), true, &text_width)
    };
    let lay = |at: usize, form: &str| layout::group(&groups[at].label, parts[at], form, low, &text_width);
    let (forms, buttons): (Vec<String>, Vec<bool>) = room.plan.with_value(|plan| {
        // A command that stands alone on the tab has no name to put on a button in its place.
        let is_button = |at: usize, level: usize| plan.is_button(at, level) && !groups[at].label.is_empty();
        let mut wide = |at: usize, level: usize| {
            if is_button(at, level) { button(at) } else { lay(at, plan.form(at, level)).width }
        };
        let levels = if width > 0. { plan.levels(width, &mut wide) } else { vec![0; groups.len()] };
        levels.iter().enumerate().map(|(at, level)| (plan.form(at, *level).to_owned(), is_button(at, *level))).unzip()
    });
    let height = if low { LINE + 3. } else { HEIGHT };
    let (mut x, mut y, mut widest) = (0f64, 0., 0f64);
    let drawn = forms.into_iter().zip(buttons).enumerate().map(|(at, (form, button_only))| {
        let laid = if button_only { Laid { width: button(at), parts: Vec::new() } } else { lay(at, &form) };
        // Every step is taken and the tab is still too wide: it goes on in another row.
        if x > 0. && width > 0. && x + laid.width > width + 0.5 {
            (x, y) = (0., y + height);
        }
        let place = Place { x, y, w: laid.width, h: height };
        x += laid.width;
        widest = widest.max(x);
        Drawn { form, button: button_only, laid, at: place }
    }).collect();
    (drawn, widest.max(width), y + height)
}

fn mark(name: &str, value: impl Into<String>) -> (String, String) {
    (name.into(), value.into())
}

/// The picture of a node as an SVG file. `color` is the one that a color button would apply.
pub(crate) fn picture(node: &CommandNode, color: Option<&str>, on: bool) -> Option<Arc<str>> {
    let name = node.icon.as_deref()?;
    // An add-in brings its own.
    if name.starts_with("data:image/") && !name.contains(['"', '<', '&']) {
        return Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><image href="{name}" width="32" height="32"/></svg>"#).into());
    }
    let inside = crate::shapes::picture(name).map(|inside| inside.to_string()).or_else(|| crate::icons::picture(name).map(str::to_owned))?;
    let chosen = format!(r#"stroke="{}""#, color.unwrap_or("currentColor"));
    let tick = if on { "" } else { r#"stroke="none""# };
    let inside = inside.replace(r#"class="dna-bar-chosen""#, &chosen).replace(r#"class="dna-bar-tick""#, tick);
    Some(format!("{PICTURE}>{inside}</svg>").into())
}

fn first_picture(nodes: &[CommandNode]) -> Option<Arc<str>> {
    nodes.iter().find_map(|node| picture(node, None, false).or_else(|| first_picture(&node.children)))
}

/// The control of one node, without its place.
fn control(bar: Bar, node: &CommandNode, look: &Appearance, part: Option<&Part>, typed: &BTreeMap<String, String>) -> Control {
    let shortcut = node.command.as_ref().and_then(|command| bar.shortcuts.with_value(|all| all.get(command).cloned()));
    let mut marks = vec![mark("data-node", &node.id)];
    marks.extend(node.command.as_ref().map(|command| mark("data-command", command)));
    marks.extend(is_unbuilt(node).then(|| mark("data-unbuilt", "true")));
    let label = look.caption.map_or_else(|| node.label.clone(), str::to_owned);
    if node.kind == NodeKind::Separator {
        return Control { marks: Vec::new(), ..Control::new(&node.id, Kind::RibbonGroup, Place::default()) };
    }
    if matches!(node.kind, NodeKind::Combo | NodeKind::List) {
        let now = match &look.value {
            Reading::Known(value) => shown_value(node, value),
            // The selected cells differ, or the answer is on its way.
            _ => String::new(),
        };
        marks.push(mark("aria-label", &label));
        // What the card on its corner says, for who doesn't see it.
        if node.command.as_deref() == Some("grid.font-name") && crate::notice::shown(crate::fonts::NOTICE) {
            marks.extend(crate::fonts::gap(&now).map(|gap| mark("aria-description", format!("{}. Press F1 for the choices.", gap.title))));
        }
        return Control {
            value: Shown::Text(typed.get(&node.id).cloned().unwrap_or(now)),
            tip: look.reason.clone().unwrap_or(label),
            enabled: look.enabled,
            marks,
            ..Control::new(&node.id, Kind::Combo, Place::default())
        };
    }
    let (opens, split) = (node.opens(), node.kind == NodeKind::Split);
    let corner = node.line == Some(NodeLine::Corner);
    let on = match look.checked {
        Reading::Known(on) => Some(on),
        _ => None,
    };
    let caption = match part.map(|part| &part.shape) {
        Some(Shape::Large { caption } | Shape::Small { caption }) => caption.clone(),
        _ => String::new(),
    };
    let faced = bar.faced(node);
    let color = split.then(|| bar.args(node).as_str().and_then(crate::command_bar::color_shown)).flatten();
    let tick = node.icon.as_deref() == Some("check-box");
    let open = opens && menu_open(bar, &node.id);
    if caption.is_empty() {
        marks.push(mark("aria-label", &label));
    }
    if node.kind == NodeKind::Toggle || split {
        marks.extend(match look.checked {
            Reading::Known(on) => Some(mark("aria-pressed", on.to_string())),
            Reading::Mixed => Some(mark("aria-pressed", "mixed")),
            _ => None,
        });
    }
    if opens && !split {
        marks.push(mark("aria-haspopup", "menu"));
        marks.push(mark("aria-expanded", open.to_string()));
    }
    marks.extend(shortcut.as_ref().map(|chord| mark("aria-keyshortcuts", chord)));
    let tip = look.reason.clone().or_else(|| caption.is_empty().then(|| match &shortcut {
        Some(chord) => format!("{} ({chord})", faced.label),
        None => faced.label.clone(),
    }));
    let arrow_marks = if split {
        vec![
            mark("data-node-open", &node.id),
            mark("aria-haspopup", "menu"),
            mark("aria-expanded", open.to_string()),
            mark("aria-label", format!("{} options", node.label)),
        ]
    } else {
        Vec::new()
    };
    Control {
        caption,
        tip: tip.unwrap_or_default(),
        enabled: look.enabled,
        picture: if corner {
            Some(format!("{PICTURE}>{CORNER}</svg>").into())
        } else {
            picture(&faced, color.as_deref(), on == Some(true)).or_else(|| picture(node, color.as_deref(), on == Some(true)))
        },
        value: Shown::Face(Face { on: on.filter(|_| !tick), open, mark: None }),
        marks,
        arrow_marks,
        ..Control::new(&node.id, face_kind(node, part), Place::default())
    }
}

fn face_kind(node: &CommandNode, part: Option<&Part>) -> Kind {
    let arrow = match node.kind {
        NodeKind::Split => Arrow::Split,
        // The picture is an arrow already.
        _ if layout::is_arrow(node) => Arrow::None,
        _ if node.opens() => Arrow::Whole,
        _ => Arrow::None,
    };
    Kind::RibbonButton { large: matches!(part, Some(Part { shape: Shape::Large { .. }, .. })), arrow }
}

const GROUP: &str = "group:";
const GROUP_BUTTON: &str = "group-button:";
const NAME: &str = "name:";

/// The whole tab. The controls and their order never change with the window's width, so a group that gives way
/// needs no new form: what is not drawn now is there and unseen.
pub(crate) fn form(bar: Bar, title: &str, groups: &[Group], room: Room, typed: &BTreeMap<String, String>) -> (Form, Vec<Drawn>) {
    let tree = bar.shown.get();
    let looks: Vec<Appearance> = tree.iter().map(|node| bar.look(node)).collect();
    // The names that commands have now, and only the controls that are not left out now.
    let mut counts: Vec<Group> = groups.to_vec();
    let mut shown: Vec<CommandNode> = Vec::new();
    let mut rest = tree.iter().zip(&looks);
    for group in &mut counts {
        for (node, look) in rest.by_ref().take(std::mem::take(&mut group.count)) {
            if look.hidden || room.low.get() && !room.toolbar && is_unbuilt(node) {
                continue;
            }
            // Of a menu, only that there is one counts here.
            shown.push(CommandNode {
                label: look.caption.map_or_else(|| node.label.clone(), str::to_owned),
                children: node.children.first().cloned().into_iter().collect(),
                ..node.clone()
            });
            group.count += 1;
        }
    }
    let (drawn, width, height) = arrange(&counts, &shown, room);
    let mut controls = Vec::new();
    let mut nodes = tree.iter().zip(&looks);
    for (index, (group, drawn)) in groups.iter().zip(&drawn).enumerate() {
        if room.toolbar {
            for (node, look) in nodes.by_ref().take(group.count) {
                let part = drawn.laid.parts.iter().find(|part| part.id == node.id);
                let mut control = control(bar, node, look, part, typed);
                control.place = part.map_or(Place { w: 12., h: 12., ..Place::default() }, |part| part.place);
                control.shown = part.is_some();
                controls.push(control);
            }
            continue;
        }
        let id = format!("{GROUP}{index}");
        controls.push(Control {
            caption: if room.low.get() || drawn.button { String::new() } else { group.label.clone() },
            shown: counts[index].count > 0,
            marks: vec![
                mark("class", "dna-form-group dna-ribbon-group"),
                mark("data-dnacalc", "ribbon-group"),
                mark("data-group", &group.label),
                mark("data-narrow", drawn.button.to_string()),
                mark("data-form", &drawn.form),
                mark("aria-label", &group.label),
            ],
            ..Control::new(&id, Kind::RibbonGroup, drawn.at)
        });
        let own: Vec<_> = nodes.by_ref().take(group.count).collect();
        let open = room.flyout.get() == Some(index);
        controls.push(Control {
            parent: Some(id.clone()),
            caption: if room.low.get() { group.label.clone() } else { layout::two_lines(&group.label) },
            picture: own.iter().find_map(|(node, _)| first_picture(std::slice::from_ref(node))),
            shown: drawn.button,
            value: Shown::Face(Face { on: None, open, mark: None }),
            marks: vec![
                mark("class", "dna-ribbon-group-button"),
                mark("aria-haspopup", "true"),
                mark("aria-expanded", open.to_string()),
            ],
            ..Control::new(
                format!("{GROUP_BUTTON}{index}"),
                Kind::RibbonButton { large: !room.low.get(), arrow: Arrow::Whole },
                Place { x: 4., y: if room.low.get() { 1.5 } else { 0. }, w: drawn.at.w - 8., h: drawn.at.h - if room.low.get() { 3. } else { 15. } },
            )
        });
        for (node, look) in own {
            let of = |name: bool| drawn.laid.parts.iter().find(|part| part.id == node.id && name == matches!(part.shape, Shape::Name { .. }));
            if matches!(node.kind, NodeKind::Combo | NodeKind::List) && node.line.is_some_and(|line| {
                matches!(line, NodeLine::FirstOfThree | NodeLine::SecondOfThree | NodeLine::ThirdOfThree)
            }) {
                let part = of(true);
                controls.push(Control {
                    parent: Some(id.clone()),
                    caption: node.label.clone(),
                    shown: part.is_some(),
                    marks: vec![mark("aria-hidden", "true")],
                    ..Control::new(format!("{NAME}{}", node.id), Kind::Label { wrap: false }, part.map_or(Place::default(), |part| part.place))
                });
            }
            let part = of(false);
            let mut control = control(bar, node, look, part, typed);
            control.place = part.map_or(Place { w: 12., h: 12., ..Place::default() }, |part| part.place);
            control.shown = part.is_some();
            control.parent = Some(id.clone());
            if !control.shown {
                // In an open group the same node is drawn once more, and only that one is to be found.
                (control.marks, control.arrow_marks) = Default::default();
            }
            controls.push(control);
        }
    }
    (Form { title: title.to_owned(), width, height, controls }, drawn)
}

/// Draws a toolbar: the bar's nodes side by side.
pub(crate) fn toolbar(bar: Bar, title: String, kept: String) -> AnyView {
    let room = Room { low: Signal::stored(true), toolbar: true, ..Room::enough() };
    let nodes = Memo::new(move |_| bar.shown.with(Vec::len));
    (move || {
        let group = Group { label: String::new(), count: nodes.get() };
        view(bar, title.clone(), vec![group], room, kept.clone(), |_| ().into_any())
    })
    .into_any()
}

/// How wide each of a toolbar's nodes is, in CSS pixels, once texts can be measured.
pub(crate) fn toolbar_widths(nodes: &[CommandNode]) -> Option<Vec<i32>> {
    // The first and the last have the bar's edges beside them.
    let edges = layout::group("", &[], "", true, &text_width).width;
    let last = nodes.len().saturating_sub(1);
    dna_forms::ready().then(|| nodes.iter().enumerate().map(|(at, node)| {
        let own = layout::group("", std::slice::from_ref(node), "", true, &text_width).width - edges;
        let beside = [0, last].iter().filter(|edge| **edge == at).count() as f64 * edges / 2.;
        ((own + beside) / POINT).ceil() as i32
    }).collect())
}

/// The boxes to type in of a form of a bar: what is typed and not entered yet, and what their keys do.
#[derive(Clone, Copy)]
pub(crate) struct Boxes {
    bar: Bar,
    typed: RwSignal<BTreeMap<String, String>>,
    /// The bar's node of that name.
    node: Callback<String, Option<CommandNode>>,
}

impl Boxes {
    pub fn new(bar: Bar, node: Callback<String, Option<CommandNode>>) -> Self {
        Self { bar, typed: RwSignal::new(BTreeMap::new()), node }
    }

    /// The box of one node, without its place.
    pub fn control(self, node: &CommandNode) -> Control {
        self.typed.with(|typed| control(self.bar, node, &self.bar.look(node), None, typed))
    }

    fn put(self, id: String, text: String) {
        self.typed.try_update(|typed| drop(typed.insert(id, text)));
    }

    /// Does nothing once the form is gone: the page tells of the focus that a closed menu lost afterwards.
    fn take_back(self, id: &str) {
        if self.typed.try_with_untracked(|typed| typed.contains_key(id)) == Some(true) {
            self.typed.try_update(|typed| drop(typed.remove(id)));
        }
    }

    /// Runs a box's command with the choice of that name, or with the text as it is.
    fn enter(self, id: &str, text: &str) {
        let Some(node) = self.node.run(id.to_owned()) else { return };
        let wanted = text.trim();
        let value = node.choices.iter().find(|choice| choice.label.eq_ignore_ascii_case(wanted)).map(|choice| choice.value.clone());
        self.take_back(id);
        let free = (node.kind == NodeKind::Combo).then(|| Value::String(text.to_owned()));
        if let Some(value) = value.or(free) {
            self.bar.choose.run((id.to_owned(), value));
        }
    }

    /// Keeps what was typed. Gives whether the event was that.
    pub fn hear(self, event: &Event) -> bool {
        let Event::Changed { id, value: Shown::Text(text) } = event else { return false };
        self.put(id.clone(), text.clone());
        true
    }

    /// The keys in a box: Enter applies what is in it, the arrows walk its choices, Escape leaves it.
    pub fn key(self, input: &KeyInput, id: Option<String>, form: Signal<Form>) -> bool {
        if input.composing || input.alt || input.ctrl || input.meta {
            return false;
        }
        let Some(id) = id else { return false };
        let Some(node) = self.node.run(id.clone()).filter(|node| matches!(node.kind, NodeKind::Combo | NodeKind::List)) else { return false };
        let now = form.with_untracked(|form| match &form.controls.iter().find(|control| control.id == id)?.value {
            Shown::Text(text) => Some(text.clone()),
            _ => None,
        }).unwrap_or_default();
        match input.key.as_str() {
            "Enter" => self.enter(&id, &now),
            "Escape" => {
                self.take_back(&id);
                self.bar.leave.run(());
            }
            key @ ("ArrowDown" | "ArrowUp") => {
                let at = node.choices.iter().position(|choice| choice.label == now);
                let to = match (at, key) {
                    (Some(at), "ArrowDown") => at + 1,
                    (Some(at), _) => at.wrapping_sub(1),
                    (None, _) => 0,
                };
                if let Some(choice) = node.choices.get(to) {
                    self.put(id, choice.label.clone());
                }
            }
            _ => return false,
        }
        true
    }

    /// A box that is left shows what the selection has.
    pub fn left(self, event: &leptos::ev::FocusEvent) {
        if let Some(id) = boxed(event) {
            self.take_back(&id);
        }
    }

    /// The lists of the boxes of a form, over their arrows. `place` says where a control stands, in CSS pixels.
    pub fn lists(self, form: Signal<Form>, place: impl Fn(&str) -> Option<[f64; 4]> + Copy + Send + Sync + 'static) -> impl IntoView {
        let shown = Memo::new(move |_| form.with(|form| form.controls.iter()
            .filter(|control| control.kind == Kind::Combo && control.shown && control.enabled)
            .map(|control| control.id.clone()).collect::<Vec<_>>()));
        let side = move |id: String, at: usize| move || place(&id).map(|place| format!("{}px", place[at]));
        let list = move |id: String| {
            let node = self.node.run(id.clone())?;
            let picked = id.clone();
            let own = id.clone();
            // The workbook fills some of the lists, such as the parts of the selected chart.
            let labels = Memo::new(move |_| {
                self.bar.shown.track();
                self.node.run(own.clone()).map(|node| node.choices.into_iter().map(|choice| choice.label).collect::<Vec<_>>()).unwrap_or_default()
            });
            let empty = Memo::new(move |_| labels.with(Vec::is_empty));
            let name = StoredValue::new((id, picked, format!("{} choices", node.label)));
            Some(move || (!empty.get()).then(|| { let (id, picked, title) = name.get_value(); view! {
                <select class="dna-ribbon-choices" data-node-choices=id.clone() tabindex="-1" aria-label=title
                    style:left={let id = id.clone(); move || place(&id).map(|[x, _, w, _]| format!("{}px", x + w - 16.))}
                    style:top=side(id.clone(), 1) style:height=side(id, 3)
                    on:change=move |event| {
                        let field: web_sys::HtmlSelectElement = event_target(&event);
                        let label = field.value();
                        // The same choice can be made again.
                        field.set_selected_index(-1);
                        if !label.is_empty() {
                            self.enter(&picked, &label);
                        }
                    }>
                    <option value="" selected=true hidden=true></option>
                    {move || labels.get().into_iter().map(|label| view! { <option value=label.clone()>{label.clone()}</option> }).collect_view()}
                </select>
            }}))
        };
        view! { <For each=move || shown.get() key=|id| id.clone() children=list /> }
    }
}

/// The node whose box the event is about.
fn boxed(event: &leptos::ev::FocusEvent) -> Option<String> {
    use leptos::wasm_bindgen::JsCast;
    event.target()?.dyn_into::<web_sys::Element>().ok()?.get_attribute("data-node")
}

/// Draws the groups of a bar's nodes. `kept` is the name under which the form waits while another tab is shown.
pub(crate) fn view(bar: Bar, title: String, groups: Vec<Group>, room: Room, kept: String, full: impl Fn(usize) -> AnyView + Send + Sync + 'static) -> AnyView {
    let node = move |id: &str| bar.shown.with_untracked(|tree| tree.iter().find(|node| node.id == id).cloned());
    let boxes = Boxes::new(bar, Callback::new(move |id: String| node(&id)));
    let groups = StoredValue::new(groups);
    let made = Memo::new(move |_| {
        if !dna_forms::ready() {
            return (Form::default(), Vec::new());
        }
        groups.with_value(|groups| boxes.typed.with(|typed| form(bar, &title, groups, room, typed)))
    });
    let broken = RwSignal::new(None::<String>);
    crate::dialog::canvas::warm_after(std::time::Duration::from_millis(20), move |reason| {
        let _ = broken.try_set(Some(reason));
    });
    // How often the pointer has clicked in a row: some commands stay on after the second click.
    let clicks = StoredValue::new(0);
    // The font box shows a font that this computer may not have.
    let font_box = Memo::new(move |_| bar.shown.with(|tree| tree.iter().find(|node| node.command.as_deref() == Some("grid.font-name")).map(|node| node.id.clone())));
    let gap = Memo::new(move |_| {
        let id = font_box.get().filter(|_| crate::notice::shown(crate::fonts::NOTICE))?;
        let name = made.with(|(form, _)| match &form.controls.iter().find(|control| control.id == id)?.value {
            Shown::Text(name) => Some(name.clone()),
            _ => None,
        })?;
        // Not while another name is being typed.
        boxes.typed.with(|typed| !typed.contains_key(&id)).then(|| crate::fonts::gap(&name)).flatten()
    });
    let panel = crate::notice::Panel::new();
    let on_event = Callback::new(move |event: Event| match event {
        event if boxes.hear(&event) => {}
        Event::Pressed { id } if node(&id).is_some_and(|node| layout::is_arrow(&node)) => bar.flip(&id),
        Event::Pressed { id } => {
            let clicks = clicks.try_update_value(std::mem::take).unwrap_or_default();
            if !node(&id).is_some_and(|node| bar.clicked_again(&node, clicks)) {
                bar.invoke.run(id);
            }
        }
        Event::Unfolded { id } => match id.strip_prefix(GROUP_BUTTON).and_then(|at| at.parse().ok()) {
            Some(at) => room.flyout.update(|now| *now = if *now == Some(at) { None } else { Some(at) }),
            None => bar.flip(&id),
        },
        _ => {}
    });
    let shown = Memo::new(move |_| made.with(|(form, _)| form.clone()));
    let on_key = Callback::new(move |(input, id): (KeyInput, Option<String>)| {
        input.key == "F1" && id.is_some() && id == font_box.get_untracked() && panel.enter() || boxes.key(&input, id, shown.into())
    });
    // Where a control stands, for what the page draws over the form: menus, open groups and the lists of boxes.
    let place = move |id: &str| {
        made.with(|(form, _)| {
            let control = form.controls.iter().find(|control| control.id == id && control.shown)?;
            let group = control.parent.as_deref().and_then(|id| form.controls.iter().find(|group| group.id == id)).map_or(Place::default(), |group| group.place);
            Some([control.place.x + group.x, control.place.y + group.y, control.place.w, control.place.h].map(|side| side / POINT))
        })
    };
    let side = move |id: String, at: usize| move || place(&id).map(|place| format!("{}px", place[at]));
    let anchored = move |id: String, class: &'static str, content: AnyView| view! {
        <div class=class data-open="true" style:left=side(id.clone(), 0) style:top=side(id.clone(), 1)
            style:width=side(id.clone(), 2) style:height=side(id, 3)>{content}</div>
    };
    // The whole node: the workbook fills some menus while they stand open.
    let open = Memo::new(move |_| bar.shown.with(|tree| tree.iter().find(|node| node.opens() && menu_open(bar, &node.id)).cloned()));
    let full = StoredValue::new(full);
    // A group that has room again needs its flyout no more.
    let flyout = Memo::new(move |_| room.flyout.get().filter(|at| place(&format!("{GROUP_BUTTON}{at}")).is_some()));
    let ready = Memo::new(move |_| made.with(|(form, _)| !form.controls.is_empty()));
    view! {
        <div on:mousedown=move |event| clicks.set_value(event.detail()) class="dna-ribbon-form"
            on:pointerdown:capture=move |_: leptos::ev::PointerEvent| panel.pressed()
            on:focusin=move |event| if font_box.with_untracked(|id| id.is_some() && *id == boxed(&event)) { panel.reached() }
            on:focusout=move |event| {
                if font_box.with_untracked(|id| id.is_some() && *id == boxed(&event)) { panel.leave() }
                boxes.left(&event);
            }>
            <Show when=move || ready.get()>
                <FormView form=shown handle=Handle::default() on_event=on_event on_key=on_key quiet=true keep=kept.clone()/>
            </Show>
            {boxes.lists(shown.into(), move |id| place(id))}
            {crate::notice::card(panel, gap, move || font_box.get().and_then(|id| place(&id)), bar.leave, Some(Callback::new(move |()| bar.compatibility())), || ().into_any())}
            {move || open.get().map(|node| anchored(node.id.clone(), "dna-bar-entry dna-ribbon-anchor", menu_of(bar, &node)))}
            {move || flyout.get().map(|at| {
                let middle = room.width.get_untracked() / 2.;
                let id = format!("{GROUP_BUTTON}{at}");
                // Towards the side with room: a group in the right half opens leftwards.
                let side = if untrack(|| place(&id)).is_some_and(|place| place[0] > middle) { "end" } else { "start" };
                anchored(id, "dna-ribbon-anchor", view! {
                    <div class="dna-ribbon-flyout" data-side=side>{full.with_value(|full| full(at))}</div>
                }.into_any())
            })}
            {move || broken.get().map(|text| view! { <p class="dna-dialog-message" role="alert">{text}</p> })}
        </div>
    }
    .into_any()
}
