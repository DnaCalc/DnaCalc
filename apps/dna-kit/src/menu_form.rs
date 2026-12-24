//! An open menu as a CalcForms form. Its owner, such as a bar ([`super::command_bar`]), keeps what is open and
//! where the keys are, and runs what is chosen. The keys are on the page element of a row, whose row is then
//! marked; the form tells the owner what the pointer does.

use crate::command_bar::{Bar, is_unbuilt, menu_of};
use crate::ribbon_form::{POINT, picture};
use crate::{samples, style_gallery};
use dna_forms::{Captions, Control, Form, FormView, Handle, Kind, Place};
pub use dna_forms::{Event, MenuItem, MenuRow};
use dna_skin_runtime::commands::Reading;
use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys};

fn mark(name: &str, value: impl Into<String>) -> (String, String) {
    (name.into(), value.into())
}

fn row(bar: Bar, node: &CommandNode, open: bool) -> Option<Row> {
    if node.kind == NodeKind::Separator {
        return Some(if node.label.is_empty() { MenuRow::Line } else { MenuRow::Heading(node.label.clone()) }.into());
    }
    let look = bar.look(node);
    if look.hidden {
        return None;
    }
    let shortcut = node.command.as_ref().and_then(|command| bar.shortcuts.with_value(|all| all.get(command).cloned()));
    let toggle = node.kind == NodeKind::Toggle;
    let checked = match look.checked {
        Reading::Known(on) => Some(if on { "true" } else { "false" }),
        Reading::Mixed => Some("mixed"),
        _ => None,
    };
    let mut marks = vec![mark("data-node", &node.id), mark("role", if toggle { "menuitemcheckbox" } else { "menuitem" })];
    marks.extend(node.command.as_ref().map(|command| mark("data-command", command)));
    marks.extend(is_unbuilt(node).then(|| mark("data-unbuilt", "true")));
    marks.extend(checked.filter(|_| toggle).map(|checked| mark("aria-checked", checked)));
    marks.push(mark("aria-disabled", (!look.enabled).to_string()));
    let caption = look.caption.map_or_else(|| node.label.clone(), str::to_owned);
    let sample = samples::of(node);
    let blend = node.icon.as_deref().and_then(samples::blend);
    marks.push(mark("title", look.reason.unwrap_or_else(|| if sample.is_some() { caption.clone() } else { String::new() })));
    let chosen = node.icon.as_deref().is_some_and(style_gallery::is_chosen);
    marks.extend(chosen.then(|| mark("data-chosen", "true")));
    marks.extend(sample.as_ref().map(|sample| sample.word).or(blend.as_ref().map(|_| "blend")).map(|word| mark(PICTURED, word)));
    let own = sample.map(|sample| (sample.svg, sample.size));
    let size = own.as_ref().map(|own| own.1);
    let item = MenuItem {
        key: node.mnemonic,
        shortcut: shortcut.unwrap_or_default(),
        picture: own.map(|own| own.0.into()).or(blend.map(Into::into)).or_else(|| picture(node, None, checked == Some("true"))),
        enabled: look.enabled,
        checked: chosen || toggle && checked == Some("true"),
        submenu: node.opens().then_some(open),
        marks,
        ..MenuItem::new(&node.id, caption)
    };
    Some(match size {
        Some(size) => Row { row: MenuRow::Picture(item), size: Some(size) },
        None => MenuRow::Item(item).into(),
    })
}

/// The mark of an entry with a picture of what it offers, with a word for its kind.
const PICTURED: &str = "data-picture";

/// One row, with the size of its picture where the picture says it all.
struct Row {
    row: MenuRow,
    size: Option<(f64, f64)>,
}

impl From<MenuRow> for Row {
    fn from(row: MenuRow) -> Self {
        Self { row, size: None }
    }
}

const MENU: &str = "menu";

/// The form of a menu with these rows.
pub fn form(title: &str, rows: Vec<MenuRow>) -> Form {
    let window_height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(f64::INFINITY);
    let (width, height) = dna_forms::menu_size(&rows);
    // One that is higher than the window scrolls.
    let height = height.min((window_height * 0.85 * POINT).floor());
    Form {
        title: title.to_owned(),
        width,
        height,
        controls: vec![Control {
            menu: rows,
            marks: vec![mark("aria-label", title)],
            ..Control::new(MENU, Kind::Menu, Place { x: 0., y: 0., w: width, h: height })
        }],
    }
}

/// How many pictures of this size stand side by side.
fn columns(size: (f64, f64), across: usize) -> usize {
    match size {
        style_gallery::CELL => 6,
        style_gallery::TABLE => 7,
        (width, _) if width > 40. => 1,
        (width, _) if width > 12. => 12,
        _ => across,
    }
}

/// The form of a menu that can have pictures too: they stand in galleries between the rows. `across`: how many
/// colors stand side by side.
fn pictured_form(title: &str, rows: Vec<Row>, across: usize) -> Form {
    /// The room around a picture in a gallery.
    const AROUND: f64 = 4.5;
    if rows.iter().all(|row| row.size.is_none()) {
        return form(title, rows.into_iter().map(|row| row.row).collect());
    }
    // A heading or a line goes along with what follows it.
    let mut parts: Vec<(Option<(f64, f64)>, Vec<MenuRow>)> = Vec::new();
    let mut waiting = Vec::new();
    for Row { row, size } in rows {
        waiting.push(row);
        if matches!(waiting.last(), Some(MenuRow::Heading(_) | MenuRow::Line)) {
            continue;
        }
        match parts.last_mut().filter(|part| part.0 == size) {
            Some(part) => part.1.append(&mut waiting),
            None => {
                // The edge between two parts is a line already.
                if !parts.is_empty() && waiting.first() == Some(&MenuRow::Line) {
                    waiting.remove(0);
                }
                parts.push((size, std::mem::take(&mut waiting)));
            }
        }
    }
    let sized = |(size, rows): &(Option<(f64, f64)>, Vec<MenuRow>)| match *size {
        Some(size) => dna_forms::gallery_size(rows, columns(size, across), size.0 + AROUND, size.1 + AROUND),
        None => dna_forms::menu_size(rows),
    };
    let sizes: Vec<_> = parts.iter().map(sized).collect();
    let window_height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(f64::INFINITY);
    let most = (window_height * 0.85 * POINT).floor();
    let over = (sizes.iter().map(|size| size.1).sum::<f64>() - most).max(0.);
    // The highest gallery gives up what the window hasn't got, and scrolls.
    let highest = (0..parts.len()).filter(|at| parts[*at].0.is_some()).max_by(|a, b| sizes[*a].1.total_cmp(&sizes[*b].1));
    let bar = if over > 0. { dna_forms::SCROLL_BAR } else { 0. };
    let width = parts.iter().zip(&sizes).map(|(part, size)| size.0 + if part.0.is_some() { bar } else { 0. }).fold(0., f64::max);
    let mut top = 0.;
    let controls = parts.into_iter().zip(sizes).enumerate().map(|(at, ((size, rows), (_, height)))| {
        let height = if Some(at) == highest { (height - over).max(48.) } else { height };
        let kind = size.map_or(Kind::Menu, |size| Kind::Gallery {
            columns: columns(size, across), width: size.0 + AROUND, height: size.1 + AROUND, captions: Captions::None,
        });
        let place = Place { x: 0., y: top, w: width, h: height };
        // Two edges next to each other are one line.
        top += height - 0.75;
        Control { menu: rows, marks: vec![mark("aria-label", title)], ..Control::new(format!("{MENU} {at}"), kind, place) }
    }).collect();
    Form { title: title.to_owned(), width, height: top + 0.75, controls }
}

/// The arrow keys among pictures go to the next one in that direction. Gives whether the key was one of these.
pub(crate) fn step_picture(event: &leptos::ev::KeyboardEvent) -> bool {
    let Some(from) = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) else { return false };
    let Ok(Some(menu)) = from.closest(".dna-bar-menu[data-form]") else { return false };
    if !matches!(menu.query_selector(&format!(":scope > * [{PICTURED}]")), Ok(Some(_))) {
        return false;
    }
    let Ok(found) = menu.query_selector_all("[data-node]") else { return false };
    let all: Vec<web_sys::HtmlElement> = (0..found.length()).filter_map(|at| found.item(at)?.dyn_into().ok()).collect();
    // What is in a submenu is another menu's.
    let all: Vec<_> = all.into_iter().filter(|entry| entry.closest(".dna-bar-menu").ok().flatten().as_ref() == Some(&menu)).collect();
    let Some(at) = all.iter().position(|entry| **entry == from) else { return false };
    let place = |entry: &web_sys::Element| {
        let place = entry.get_bounding_client_rect();
        (place.top(), place.left() + place.width() / 2.)
    };
    let to = match event.key().as_str() {
        "ArrowRight" if from.has_attribute(PICTURED) => all.get(at + 1),
        "ArrowLeft" if from.has_attribute(PICTURED) => at.checked_sub(1).and_then(|at| all.get(at)),
        key @ ("ArrowDown" | "ArrowUp") => {
            let (top, middle) = place(&from);
            let away = |entry: &&web_sys::HtmlElement| {
                let down = place(entry).0 - top;
                Some(if key == "ArrowDown" { down } else { -down }).filter(|away| *away > 0.5)
            };
            let nearest = all.iter().filter_map(|entry| away(&entry)).fold(f64::INFINITY, f64::min);
            let line = all.iter().filter(|entry| away(entry).is_some_and(|away| away < nearest + 0.5));
            line.min_by(|a, b| (place(a).1 - middle).abs().total_cmp(&(place(b).1 - middle).abs()))
        }
        _ => return false,
    };
    let Some(to) = to else { return false };
    let _ = to.focus();
    event.prevent_default();
    event.stop_propagation();
    true
}

/// Draws it, as soon as the forms library is there.
pub fn drawn(form: Signal<Form>, on_event: Callback<Event>) -> impl IntoView {
    crate::dialog::canvas::warm_after(std::time::Duration::ZERO, |_| {});
    let ready = Memo::new(|_| dna_forms::ready());
    view! {
        <Show when=move || ready.get()><FormView form=form handle=Handle::default() on_event=on_event quiet=true/></Show>
    }
}

/// The inside of the open menu of `node`, with the submenu that is open beside it.
pub(crate) fn view(bar: Bar, node: &CommandNode) -> AnyView {
    let title = node.label.clone();
    // Excel's ten colors in a line in the ribbon.
    let across = if bar.kind.grouped() { 10 } else { 8 };
    let menu = node.id.clone();
    let children = StoredValue::new(node.children.clone());
    // How many menus are open down to this one, the row in it that is chosen, and whether that one's menu is open.
    let place = {
        let menu = menu.clone();
        Memo::new(move |_| bar.shown.with(|tree| bar.nav.with(|nav| {
            let depth = nav.open_path(tree).iter().position(|open| *open == menu)?;
            Some((depth + 1, *nav.open.get(depth)?, nav.open.len() > depth + 1))
        })))
    };
    let open = Memo::new(move |_| place.get().filter(|place| place.2).and_then(|(_, at, _)| children.with_value(|children| children.get(at).cloned())));
    let shown = Memo::new(move |_| {
        let open = open.with(|open| open.as_ref().map(|node| node.id.clone()));
        let mut rows: Vec<Row> = Vec::new();
        children.with_value(|children| for child in children {
            let Some(row) = row(bar, child, open.as_ref() == Some(&child.id)) else { continue };
            // What is left out now takes a line beside it along.
            if row.row != MenuRow::Line || rows.last().is_some_and(|last| last.row != MenuRow::Line) {
                rows.push(row);
            }
        });
        if rows.last().is_some_and(|last| last.row == MenuRow::Line) {
            rows.pop();
        }
        pictured_form(&title, rows, across)
    });
    // Where the row with the open submenu stands. The menu says so when the pointer or a click opened it.
    let top = RwSignal::new(None::<(String, f64)>);
    let on_event = Callback::new(move |event: Event| match event {
        Event::Chosen { row, .. } => bar.invoke.run(row),
        Event::Submenu { id, row, top: at, .. } => {
            let part = shown.with_untracked(|form| form.controls.iter().find(|control| control.id == id).map(|control| control.place.y));
            let at = at + part.unwrap_or_default();
            top.set(Some((row.clone(), at)));
            if open.with_untracked(|open| open.as_ref().is_none_or(|open| open.id != row)) {
                bar.flip(&row);
            }
        }
        Event::SubmenuLeft { .. } => {
            if let Some((depth, ..)) = place.get_untracked() {
                bar.nav.update(|nav| nav.open.truncate(depth));
            }
        }
        _ => {}
    });
    let height = move |id: &str| {
        let at = top.with(|top| top.as_ref().filter(|top| top.0 == id).map(|top| top.1)).or_else(|| shown.with(|form| {
            form.controls.iter().find_map(|control| {
                let at = control.menu.iter().position(|row| matches!(row, MenuRow::Item(item) if item.id == id))?;
                Some(control.place.y + dna_forms::menu_row_top(&control.menu, at))
            })
        }));
        format!("{}px", at.unwrap_or_default() / POINT)
    };
    view! {
        {drawn(shown.into(), on_event)}
        {move || open.get().map(|node| {
            let id = node.id.clone();
            view! { <div class="dna-bar-entry dna-menu-anchor" data-open="true" style:top=move || height(&id)>{menu_of(bar, &node)}</div> }
        })}
    }
    .into_any()
}
