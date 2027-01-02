//! The pages of an App. An App with several pages is one `dna.page/1` document whose root is `tabs`: each tab is a
//! page with a name, and the menu under the App's name goes from one to another. The App and its builder show the
//! same page, which belongs to the window and is not written in the workbook.

use super::{State, argument, button, controls, preview_page};
use calc_skin::{Page, PageNode, PageTab, ViewId, WorkbookId};
use dna_kit::commands::Args;
use dna_kit::page::{GO_TO_PAGE, PagesOpen};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use std::collections::BTreeMap;

const NONE: &str = "This App has one page.";

#[derive(Clone, Copy, Default)]
struct Open(RwSignal<Option<(WorkbookId, usize)>>);

fn at(session: Session) -> usize {
    let workbook = session.stamp().map(|stamp| stamp.workbook);
    session.local::<Open>().0.get().filter(|(own, _)| Some(*own) == workbook).map_or(0, |(_, at)| at)
}

pub(super) fn go(session: Session, to: usize) {
    let workbook = untrack(|| session.stamp()).map(|stamp| stamp.workbook);
    session.local::<Open>().0.set(workbook.map(|workbook| (workbook, to)));
}

pub(super) fn open(session: Session) -> PagesOpen {
    PagesOpen { at: Signal::derive(move || at(session)), go: Callback::new(move |to| go(session, to)) }
}

/// The pages, in the order of the menu. An App that is one page has none.
pub(super) fn tabs(page: &Page) -> &[PageTab] {
    match &page.root {
        PageNode::Tabs { tabs } => tabs,
        _ => &[],
    }
}

fn tabs_mut(page: &mut Page) -> Result<&mut Vec<PageTab>, String> {
    match &mut page.root {
        PageNode::Tabs { tabs } => Ok(tabs),
        _ => Err(NONE.into()),
    }
}

fn index(page: &Page, at: usize) -> usize {
    at.min(tabs(page).len().saturating_sub(1))
}

/// The page that shows, as an App with that page alone. Its title says both names.
pub(super) fn shown(session: Session, page: &Page) -> Page {
    match tabs(page).get(index(page, at(session))) {
        Some(tab) => Page { title: format!("{} · {}", page.title, tab.label), root: tab.body.clone(), ..page.clone() },
        None => page.clone(),
    }
}

/// Where a part is added: the page that shows.
pub(super) fn body(session: Session, page: &mut Page) -> &mut PageNode {
    let at = index(page, untrack(|| at(session)));
    if tabs(page).is_empty() {
        return &mut page.root;
    }
    let PageNode::Tabs { tabs } = &mut page.root else { unreachable!("an App with pages") };
    &mut tabs[at].body
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The page with this name.
fn named(page: &Page, name: &str) -> Option<usize> {
    tabs(page).iter().position(|tab| same(&tab.label, name))
}

fn free_name(page: &Page) -> String {
    (tabs(page).len().max(1) + 1..).map(|number| format!("Page {number}"))
        .find(|name| named(page, name).is_none()).expect("a free page name")
}

/// Changes every button that goes to a page.
fn for_each_link(node: &mut PageNode, change: &mut impl FnMut(&mut BTreeMap<String, serde_json::Value>)) {
    match node {
        PageNode::Stack { children } | PageNode::Row { children } | PageNode::Grid { children, .. } | PageNode::Section { children, .. } => {
            children.iter_mut().for_each(|child| for_each_link(child, change));
        }
        PageNode::Tabs { tabs } => tabs.iter_mut().for_each(|tab| for_each_link(&mut tab.body, change)),
        PageNode::Part { component, props, .. } => if component == "page-link" { change(props) },
    }
}

fn add(page: &mut Page, name: Option<&str>) -> Result<usize, String> {
    let empty = || PageNode::Stack { children: Vec::new() };
    let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) if named(page, name).is_some() => return Err(format!("This App has a page {name}.")),
        Some(name) => name.to_owned(),
        None => free_name(page),
    };
    if !matches!(page.root, PageNode::Tabs { .. }) {
        let first = if same(&name, "Page 1") { "Page 2" } else { "Page 1" };
        let body = std::mem::replace(&mut page.root, empty());
        page.root = PageNode::Tabs { tabs: vec![PageTab { label: first.into(), body }] };
    }
    let tabs = tabs_mut(page)?;
    tabs.push(PageTab { label: name, body: empty() });
    Ok(tabs.len() - 1)
}

/// A page with these parts under this name, or the name with a number where the App has one of that name. An App without parts becomes it.
pub(super) fn add_with(page: &mut Page, name: &str, parts: Vec<PageNode>) -> Result<usize, String> {
    let name = std::iter::once(name.to_owned()).chain((2..).map(|number| format!("{name} {number}")))
        .find(|name| named(page, name).is_none()).expect("a free page name");
    let at = add(page, Some(&name))?;
    tabs_mut(page)?[at].body = PageNode::Stack { children: parts };
    Ok(at)
}

fn rename(page: &mut Page, at: usize, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the page a name.".into());
    }
    if named(page, name).is_some_and(|other| other != at) {
        return Err(format!("This App has a page {name}."));
    }
    let tab = tabs_mut(page)?.get_mut(at).ok_or(NONE)?;
    let before = std::mem::replace(&mut tab.label, name.to_owned());
    for_each_link(&mut page.root, &mut |props| {
        if props.get("page").and_then(|page| page.as_str()).is_some_and(|page| same(page, &before)) {
            props.insert("page".into(), name.into());
        }
    });
    Ok(())
}

fn shift(page: &mut Page, at: usize, by: isize) -> Result<usize, String> {
    let tabs = tabs_mut(page)?;
    let to = at.checked_add_signed(by).filter(|to| *to < tabs.len()).ok_or("The page is already at that end of the menu.")?;
    tabs.swap(at, to);
    Ok(to)
}

/// The last page that stays is the App itself, without a menu.
fn remove(page: &mut Page, at: usize) -> Result<usize, String> {
    let tabs = tabs_mut(page)?;
    if at < tabs.len() {
        tabs.remove(at);
    }
    if tabs.len() == 1 {
        page.root = tabs.remove(0).body;
        return Ok(0);
    }
    Ok(at.min(tabs.len() - 1))
}

/// A page edit in the builder. The window goes to the page that the edit gives.
fn edit(state: State, label: &str, change: impl FnOnce(&mut Page, usize) -> Result<usize, String>) -> Result<(), String> {
    let (mut page, _) = state.document()?;
    let own = index(&page, untrack(|| at(state.session)));
    let to = change(&mut page, own)?;
    state.patch(label, move |document| *document = page)?;
    go(state.session, to);
    Ok(())
}

/// What the App view shows, also while a page is tried on.
fn on_view(state: State) -> Result<Page, String> {
    match untrack(|| preview_page(state.session)) {
        Some(preview) => Ok(preview.page),
        None => Ok(state.document()?.0),
    }
}

pub(super) fn app_commands(state: State, view: &ViewId) -> Vec<ViewCommand> {
    let session = state.session;
    let step = move |id, label, chord, by: isize| ViewCommand::new(view, id, label, &[chord], move |_| {
        let page = on_view(state)?;
        let count = tabs(&page).len();
        if count < 2 {
            return Err(NONE.into());
        }
        // Like the sheets of a workbook, the pages end at both ends.
        if let Some(to) = index(&page, untrack(|| at(session))).checked_add_signed(by).filter(|to| *to < count) {
            go(session, to);
        }
        Ok(())
    }).when("!editing");
    vec![
        ViewCommand::new(view, GO_TO_PAGE, "Go to a page of the App", &[], move |invocation| {
            let page = on_view(state)?;
            let name = invocation.args.as_str().ok_or("Choose a page of the App.")?;
            go(session, named(&page, name).ok_or_else(|| format!("This App has no page {name}."))?);
            Ok(())
        }).args(Args::Any),
        step("app.next-page", "Next page of the App", "Ctrl+PageDown", 1),
        step("app.previous-page", "Previous page of the App", "Ctrl+PageUp", -1),
    ]
}

pub(super) fn builder_commands(state: State, view: &ViewId) -> Vec<ViewCommand> {
    let session = state.session;
    vec![
        ViewCommand::new(view, "forms.add-page", "Add a page to the App", &[], move |invocation| {
            edit(state, "Add a page to the App", |page, _| add(page, invocation.args.as_str()))
        }).args(Args::Any).when("writable"),
        ViewCommand::new(view, "forms.name-page", "Name this page of the App", &[], move |invocation| {
            let name = invocation.args.as_str().ok_or("Give the page a name.")?;
            edit(state, "Name a page of the App", |page, at| rename(page, at, name).map(|()| at))
        }).args(Args::Any).when("writable"),
        ViewCommand::new(view, "forms.move-page-earlier", "Move this page earlier in the menu", &[], move |_| {
            edit(state, "Move a page of the App", |page, at| shift(page, at, -1))
        }).when("writable"),
        ViewCommand::new(view, "forms.move-page-later", "Move this page later in the menu", &[], move |_| {
            edit(state, "Move a page of the App", |page, at| shift(page, at, 1))
        }).when("writable"),
        ViewCommand::new(view, "forms.remove-page", "Remove this page of the App", &[], move |_| {
            edit(state, "Remove a page of the App", remove)
        }).when("writable"),
        ViewCommand::new(view, "forms.part-to-page", "Move the part to another page", &[], move |invocation| {
            let name = invocation.args.as_str().ok_or("Choose a page of the App.")?.to_owned();
            let to = controls::to_page(state, |page| named(page, &name).ok_or_else(|| format!("This App has no page {name}.")))?;
            go(session, to);
            Ok(())
        }).args(Args::Any).when("writable"),
        ViewCommand::new(view, "forms.add-page-link", "Add a button that goes to a page", &[], move |invocation| {
            let name = invocation.args.as_str().ok_or("Choose a page of the App.")?;
            let (page, _) = state.document()?;
            let label = tabs(&page)[named(&page, name).ok_or_else(|| format!("This App has no page {name}."))?].label.clone();
            state.append_part("Add a button to the App", PageNode::Part {
                id: String::new(),
                component: "page-link".into(),
                bind: BTreeMap::new(),
                props: BTreeMap::from([("label".into(), label.clone().into()), ("page".into(), label.into())]),
            }, None)
        }).args(Args::Any).when("writable"),
    ]
}

/// The names of the pages other than the one that shows.
fn others(session: Session, page: &Page) -> Vec<String> {
    let own = index(page, untrack(|| at(session)));
    tabs(page).iter().enumerate().filter(|(index, _)| *index != own).map(|(_, tab)| tab.label.clone()).collect()
}

/// A list of the other pages. Choosing one runs the command with its name.
pub(super) fn choose_page(session: Session, page: &Page, command: &'static str, label: &'static str) -> impl IntoView + use<> {
    let names = others(session, page);
    (!names.is_empty()).then(|| view! {
        <label>{label}" "<select data-command=command on:change=move |event| {
            let name = event_target_value(&event);
            if !name.is_empty() {
                argument(session, command, name);
                event_target::<leptos::web_sys::HtmlSelectElement>(&event).set_value("");
            }
        }>
            <option value="">"Choose a page…"</option>
            {names.into_iter().map(|name| view! { <option value=name.clone()>{name.clone()}</option> }).collect_view()}
        </select></label>
    })
}

/// The page that shows, for its name and its place in the menu.
pub(super) fn card(session: Session, page: Page) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    move || {
        let own = tabs(&page).get(index(&page, at(session))).map(|tab| tab.label.clone());
        view! {
            <section class="dna-page-card" data-dnacalc="app-pages">
                <h2>"Pages"</h2>
                {match own {
                    None => view! { <p>"With more pages, the App gets a menu under its name. All pages work on this one workbook."</p> }.into_any(),
                    Some(name) => view! {
                        <form class="dna-page-tools" on:submit=move |event: leptos::ev::SubmitEvent| {
                            event.prevent_default();
                            if let Some(input) = field.get() { argument(session, "forms.name-page", input.value()); }
                        }>
                            <label>"Name of this page " <input node_ref=field required prop:value=name/></label>
                            <button type="submit" data-command="forms.name-page">"Save"</button>
                        </form>
                    }.into_any(),
                }}
                <div class="dna-page-tools">
                    {button(session, "forms.add-page", "Add a page")}
                    {(!tabs(&page).is_empty()).then(|| view! {
                        {button(session, "forms.move-page-earlier", "Move earlier")}
                        {button(session, "forms.move-page-later", "Move later")}
                        {button(session, "forms.remove-page", "Remove this page")}
                    })}
                </div>
                {choose_page(session, &page, "forms.add-page-link", "Add a button that goes to")}
            </section>
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{InputPolicy, PageSchema};

    fn part(id: &str) -> PageNode {
        PageNode::Part { id: id.into(), component: "value".into(), bind: BTreeMap::new(), props: BTreeMap::new() }
    }

    fn link(page: &str) -> PageNode {
        PageNode::Part {
            id: "go".into(), component: "page-link".into(), bind: BTreeMap::new(),
            props: BTreeMap::from([("page".into(), page.into())]),
        }
    }

    fn app(root: PageNode) -> Page {
        Page { schema: PageSchema::V1, title: "Loan".into(), input: InputPolicy::Live, root }
    }

    fn names(page: &Page) -> Vec<&str> {
        tabs(page).iter().map(|tab| tab.label.as_str()).collect()
    }

    #[test]
    fn an_app_of_one_page_gets_a_menu_with_its_second_and_loses_it_with_its_last() {
        let one = app(PageNode::Stack { children: vec![part("a")] });
        let mut page = one.clone();
        assert_eq!(add(&mut page, None), Ok(1));
        assert_eq!(names(&page), ["Page 1", "Page 2"]);
        assert_eq!(tabs(&page)[0].body, one.root);
        assert_eq!(add(&mut page, Some(" Schedule ")), Ok(2));
        assert!(add(&mut page, Some("schedule")).is_err());
        assert_eq!(remove(&mut page, 2), Ok(1));
        assert_eq!(remove(&mut page, 1), Ok(0));
        assert_eq!(page, one);
        assert!(shift(&mut page, 0, 1).is_err());
    }

    #[test]
    fn a_kept_page_gets_a_free_name_and_leaves_the_others() {
        let mut page = app(PageNode::Stack { children: vec![part("a")] });
        assert_eq!(add_with(&mut page, "Rent", vec![part("b")]), Ok(1));
        assert_eq!(add_with(&mut page, "Rent", vec![part("c")]), Ok(2));
        assert_eq!(names(&page), ["Page 1", "Rent", "Rent 2"]);
        assert_eq!(tabs(&page)[1].body, PageNode::Stack { children: vec![part("b")] });
    }

    #[test]
    fn a_button_follows_the_name_of_its_page() {
        let mut page = app(PageNode::Stack { children: vec![link("Page 2")] });
        add(&mut page, None).unwrap();
        rename(&mut page, 1, "Answers").unwrap();
        assert_eq!(tabs(&page)[0].body, PageNode::Stack { children: vec![link("Answers")] });
        assert!(rename(&mut page, 0, "answers").is_err());
        assert_eq!(rename(&mut page, 1, "ANSWERS"), Ok(()));
        assert_eq!(shift(&mut page, 1, -1), Ok(0));
        assert_eq!(names(&page), ["ANSWERS", "Page 1"]);
    }
}
