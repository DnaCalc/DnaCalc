use super::*;
use std::cell::RefCell;
use std::rc::Rc;

fn id(id: &str) -> ViewId {
    ViewId(id.into())
}

fn view(slug: &str) -> ViewManifest {
    let source = include_str!("../../tests/views/page-only.json");
    let mut view = crate::view::parse(source).unwrap();
    view.id = id(slug);
    view
}

fn chosen(views: &[&str]) -> Arrangement {
    Arrangement::chosen(views.iter().map(|view| id(view)).collect(), id(views[0]))
}

fn deployment(arrangement: Arrangement, locked: bool) -> Deployment {
    Deployment { schema: DeploymentSchema::V1, revision: "7".into(), arrangement: Some(arrangement), locked, bundled_views: Vec::new(), built_in: Vec::new() }
}

fn own(arrangement: Arrangement, deployment: Option<&str>) -> Workspace {
    Workspace { revision: 3, arrangement: Some(arrangement), deployment: deployment.map(str::to_owned), ..Workspace::default() }
}

fn decide(deployment: Option<&Deployment>, workspace: Option<&Workspace>) -> WindowArrangement {
    let stages: Vec<ViewId> = Arrangement::BUILT_IN.iter().map(|view| id(view)).collect();
    let custom = |view: &ViewManifest| if view.id.0.ends_with("broken") { Err("It cannot open".into()) } else { Ok(()) };
    resolve(deployment, workspace, &Registered { stages: &stages, tools: &["explorer.dock"], custom: &custom })
}

fn offered(now: &WindowArrangement) -> Vec<&str> {
    now.resolved.stages().map(|view| view.0.as_str()).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_default_offers_every_installed_tool_and_a_persons_choice_only_its_own() {
    let stages = [id("classic")];
    let registered = Registered { stages: &stages, tools: &["explorer.dock", "table.row-panel"], custom: &|_| Ok(()) };
    assert_eq!(resolve(None, None, &registered).resolved.tools, ["explorer.dock", "table.row-panel"]);
    let mine = own(Arrangement { tools: vec!["explorer.dock".into()], ..chosen(&["classic"]) }, None);
    assert_eq!(resolve(None, Some(&mine), &registered).resolved.tools, ["explorer.dock"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__the_installation_comes_first_then_the_person_then_default() {
    let locked = deployment(Arrangement::app_only(), true);
    let open = deployment(chosen(&["map", "classic"]), false);
    let bare = Deployment { arrangement: None, ..open.clone() };
    let mine = own(chosen(&["notebook", "inspector"]), None);
    let amended = own(chosen(&["notebook", "inspector"]), Some("7"));
    let stale = own(chosen(&["notebook", "inspector"]), Some("6"));
    // Inspector is a panel only: the default list of views leaves it out.
    let default = vec!["classic", "notebook", "map", "app", "forms"];
    let theirs = vec!["notebook", "inspector"];
    let given = vec!["map", "classic"];
    for (deployment, workspace, source, views) in [
        (None, None, Source::Default, default.clone()),
        (None, Some(&Workspace::default()), Source::Default, default.clone()),
        (None, Some(&mine), Source::Personal, theirs.clone()),
        // An installation that went away leaves the person their choice.
        (None, Some(&amended), Source::Personal, theirs.clone()),
        (Some(&bare), None, Source::Default, default),
        (Some(&bare), Some(&mine), Source::Personal, theirs.clone()),
        (Some(&open), None, Source::Installation, given.clone()),
        // Settings from somewhere else, or made for an earlier state of the installation, do not count.
        (Some(&open), Some(&mine), Source::Installation, given.clone()),
        (Some(&open), Some(&stale), Source::Installation, given),
        (Some(&open), Some(&amended), Source::Personal, theirs),
        (Some(&locked), None, Source::Installation, vec!["app"]),
        (Some(&locked), Some(&mine), Source::Installation, vec!["app"]),
        (Some(&locked), Some(&amended), Source::Installation, vec!["app"]),
    ] {
        let now = decide(deployment, workspace);
        assert_eq!((now.source, offered(&now)), (source, views.clone()), "{deployment:?} {workspace:?}");
        assert_eq!(now.resolved.first.as_ref().map(|view| view.0.as_str()), Some(views[0]));
        assert_eq!(now.can_amend(), !deployment.is_some_and(|given| given.locked));
        assert_eq!(now.notes, Vec::<String>::new());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__a_lock_cannot_be_widened_or_left() {
    // The person's own views are not offered, even where the installation takes in every installed view.
    let mut everything = chosen(&["classic", "map"]);
    everything.include_installed = true;
    let mut locked = deployment(everything, true);
    locked.bundled_views = vec![view("custom.theirs")];
    let mut mine = own(chosen(&["notebook"]), Some("7"));
    mine.views = vec![view("custom.mine"), view("custom.theirs")];
    let now = decide(Some(&locked), Some(&mine));
    assert_eq!(offered(&now), ["classic", "map", "custom.theirs"]);
    assert!(!now.resolved.can_configure && !now.can_amend() && !now.resolved.recovery);
    // Unlocked, both are there, and the installation keeps its own ID.
    locked.locked = false;
    let now = decide(Some(&locked), Some(&Workspace { arrangement: None, ..mine.clone() }));
    assert_eq!(offered(&now), ["classic", "map", "custom.theirs", "custom.mine"]);
    assert_eq!(now.notes, ["custom.theirs · The installation has a view with this ID, so yours is not offered"]);
    // Nothing the lock allows can open: nothing opens, whatever the person saved.
    let mut gone = deployment(chosen(&["custom.broken", "custom.gone"]), true);
    gone.bundled_views = vec![view("custom.broken")];
    let now = decide(Some(&gone), Some(&mine));
    assert_eq!((now.resolved.first.clone(), offered(&now)), (None, Vec::new()));
    assert!(now.notes.iter().any(|note| note == "custom.broken · It cannot open"), "{:?}", now.notes);
    // Without the lock the window opens on Classic and can be arranged.
    gone.locked = false;
    let now = decide(Some(&gone), None);
    assert_eq!(now.resolved.first, Some(id("classic")));
    assert!(now.resolved.can_configure);
    // A statement that cannot be read might have been a lock.
    let now = refused("line 1".into());
    assert_eq!((now.resolved.first.clone(), now.can_amend(), now.notes.clone()), (None, false, vec!["line 1".to_owned()]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__a_view_that_is_gone_keeps_its_place_in_the_settings() {
    let mut mine = own(chosen(&["custom.gone", "custom.broken", "map"]), None);
    mine.views = vec![view("custom.broken"), view("classic")];
    let now = decide(None, Some(&mine));
    assert_eq!((now.resolved.first.clone(), offered(&now)), (Some(id("map")), vec!["map"]));
    assert_eq!(now.resolved.entries.len(), 3);
    assert_eq!(now.arrangement, *mine.arrangement.as_ref().unwrap());
    assert!(now.notes.contains(&"classic · A built-in view has this ID".to_owned()), "{:?}", now.notes);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__a_deployment_is_read_whole_or_refused() {
    let source = serde_json::to_string(&deployment(Arrangement::app_only(), true)).unwrap();
    assert_eq!(started_with(&[]), Ok(None));
    assert_eq!(started_with(std::slice::from_ref(&source)), Ok(Some(deployment(Arrangement::app_only(), true))));
    assert!(started_with(&[source.clone(), source.clone()]).is_err());
    for (from, to, fault) in [
        ("\"locked\":true", "\"locked\":\"yes\"", "locked"),
        ("\"locked\":true", "\"Locked\":true", "Locked"),
        ("\"locked\":true", "\"locked\":true,\"locked\":false", "locked"),
        ("\"revision\":\"7\"", "\"revision\":\" \"", "revision"),
        ("dna.deployment/1", "dna.deployment/2", "schema"),
        ("\"views\":[\"app\"]", "\"views\":[]", "arrangement.views"),
        ("\"views\":[\"app\"]", "\"views\":[\"app\"],\"unlock\":true", "arrangement"),
    ] {
        let changed = source.replacen(from, to, 1);
        assert_ne!(changed, source);
        let reason = Deployment::parse(&changed).unwrap_err();
        assert!(reason.contains(fault), "{to}: {reason}");
    }
    let block = page_block(r#"{"revision":"</script>"}"#);
    assert_eq!(block.matches("</script>").count(), 1, "{block}");
}

/// A store two windows share, which can be made to fail.
#[derive(Clone, Default)]
struct Shared {
    text: Rc<RefCell<Option<String>>>,
    fails: Rc<RefCell<Option<&'static str>>>,
}

impl SettingsStore for Shared {
    fn read(&self) -> Result<Option<String>, String> {
        match *self.fails.borrow() {
            Some("read") => Err("no store".into()),
            _ => Ok(self.text.borrow().clone()),
        }
    }

    fn write(&self, source: &str) -> Result<(), String> {
        if self.fails.borrow().is_some() {
            return Err("full".into());
        }
        self.text.replace(Some(source.into()));
        Ok(())
    }
}

impl Shared {
    fn window(&self) -> Settings {
        Settings::open(Some(Box::new(self.clone())))
    }

    fn holds(&self) -> Option<Workspace> {
        self.text.borrow().as_deref().map(|source| Workspace::parse(source).unwrap())
    }
}

fn first(settings: &Settings) -> Option<String> {
    settings.current()?.arrangement.as_ref().map(|arrangement| arrangement.first.0.clone())
}

fn pick(settings: &mut Settings, view: &str) {
    settings.change(|workspace| workspace.arrangement = Some(chosen(&[view])));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__two_windows_never_overwrite_each_other_unasked() {
    let store = Shared::default();
    let (mut one, mut two) = (store.window(), store.window());
    pick(&mut one, "map");
    assert_eq!((one.condition(), one.unsaved()), (&Condition::Saved, false));
    assert_eq!(store.window().current(), one.current(), "a new start reads what was saved");
    // The second window had not heard of it.
    pick(&mut two, "app");
    assert_eq!((two.condition(), first(&two).as_deref()), (&Condition::Conflict, Some("app")));
    assert_eq!(first(&store.window()).as_deref(), Some("map"));
    two.reload();
    assert_eq!((two.condition(), first(&two).as_deref()), (&Condition::Saved, Some("map")));
    pick(&mut two, "app");
    one.changed_elsewhere();
    assert_eq!((one.condition(), first(&one).as_deref()), (&Condition::Saved, Some("app")));
    // Keeping one's own is a choice.
    pick(&mut two, "notebook");
    pick(&mut one, "map");
    assert_eq!(one.condition(), &Condition::Conflict);
    one.save(true);
    assert_eq!((one.condition(), store.holds()), (&Condition::Saved, one.current().cloned()));
    // A reset is a save as any other: the other window does not take it for nothing.
    one.reset().unwrap();
    pick(&mut two, "app");
    assert_eq!(two.condition(), &Condition::Conflict);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__a_store_that_fails_loses_nothing() {
    let store = Shared::default();
    let mut window = store.window();
    pick(&mut window, "map");
    let saved = store.holds();
    for fails in ["write", "read"] {
        store.fails.replace(Some(fails));
        pick(&mut window, "app");
        assert!(matches!(window.condition(), Condition::Unavailable(_)) && window.unsaved());
        assert_eq!(first(&window).as_deref(), Some("app"), "the change holds in this window");
        assert_eq!(store.text.borrow().as_deref().map(|source| Workspace::parse(source).unwrap()), saved);
        window.reload();
        assert_eq!(window.unsaved(), fails == "read", "what cannot be read replaces nothing");
    }
    // Another window saved meanwhile, and the change here is not dropped for it.
    window.changed_elsewhere();
    assert_eq!((window.condition(), first(&window).as_deref()), (&Condition::Conflict, Some("app")));
    store.fails.replace(None);
    window.save(false);
    assert_eq!((window.condition(), first(&store.window()).as_deref()), (&Condition::Saved, Some("app")));
    // A start without a store follows Default and can still be arranged.
    store.fails.replace(Some("read"));
    let mut window = store.window();
    assert!(window.current().is_none() && matches!(window.condition(), Condition::Unavailable(_)) && !window.unsaved());
    pick(&mut window, "map");
    assert_eq!(first(&window).as_deref(), Some("map"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__settings_that_cannot_be_read_stay_until_the_person_decides() {
    let good = Workspace { views: vec![view("custom.kept")], ..own(chosen(&["map"]), None) };
    let broken = {
        let mut value = serde_json::to_value(&good).unwrap();
        let mut wrong = value["views"][0].clone();
        wrong["id"] = "custom.wrong".into();
        wrong["schema"] = "dna.view/9".into();
        value["views"].as_array_mut().unwrap().push(wrong);
        value["extra"] = 1.into();
        value.to_string()
    };
    let store = Shared::default();
    store.text.replace(Some(broken.clone()));
    let mut window = store.window();
    assert!(matches!(window.condition(), Condition::Unreadable(unread) if !unread.newer));
    pick(&mut window, "app");
    assert_eq!(store.text.borrow().as_deref(), Some(broken.as_str()), "a change does not replace them");
    let lost = window.repair().unwrap();
    assert_eq!(lost.len(), 2, "{lost:?}");
    let kept = store.holds().unwrap();
    assert_eq!((kept.views.len(), kept.arrangement.clone()), (1, good.arrangement.clone()));
    assert!(kept.revision > good.revision);

    // Settings of a later version are not repaired, only reset. So is text that is no document at all.
    for (text, newer) in [(r#"{"schema":"dna.workspace/2","future":true}"#, true), ("{", false), ("[]", false)] {
        store.text.replace(Some(text.into()));
        let mut window = store.window();
        assert!(matches!(window.condition(), Condition::Unreadable(unread) if unread.newer == newer), "{text}");
        assert!(window.repair().is_err());
        assert_eq!(store.text.borrow().as_deref(), Some(text));
        window.reset().unwrap();
        assert_eq!((window.condition(), first(&store.window())), (&Condition::Saved, None));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_95izh__what_is_saved_names_only_what_is_there() {
    let stages = [id("classic"), id("map")];
    let custom = |_: &ViewManifest| Err::<(), _>("It cannot open now".into());
    let registered = Registered { stages: &stages, tools: &[], custom: &custom };
    let mut mine = own(chosen(&["classic", "custom.mine"]), None);
    let fault = check(&mine, None, &registered).unwrap_err();
    assert_eq!(fault, "arrangement.views[1] · No installed view is called custom.mine");
    // A view that is there and cannot open now may be kept.
    mine.views = vec![view("custom.mine")];
    assert_eq!(check(&mine, None, &registered), Ok(()));
}

#[test]
fn dc_1vsn6_7__a_deployment_is_checked_with_its_views_before_it_ships() {
    use crate::blocks::{BlockSpec, Blocks, Region};
    let mut blocks = Blocks::standard();
    let mut page = BlockSpec::new("page", "Page", &[Region::Stage]).example(serde_json::json!({}), serde_json::json!({ "page": "home" }));
    page.props_schema = crate::blocks::props(&[("page", "string")], &["page"]);
    blocks.register(page).unwrap();
    let known = crate::view::Known::blocks(&blocks);
    let source = |views: &str, bundled: &ViewManifest| {
        format!(
            r#"{{"schema":"dna.deployment/1","revision":"r1","arrangement":{{"schema":"dna.arrangement/1","id":"desk","name":"Desk","views":{views},"first":"classic","switch":true,"configure":false}},"bundled_views":[{}]}}"#,
            serde_json::to_string(bundled).unwrap()
        )
    };
    let good = view("custom.desk");
    let read = deployment_faults(&source(r#"["classic","custom.desk"]"#, &good), known).expect("a deployment that names its own view");
    assert_eq!(read.bundled_views.len(), 1);

    let faults = deployment_faults(&source(r#"["classic","custom.dask"]"#, &good), known).unwrap_err();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].path, "arrangement.views[1]");
    assert!(faults[0].reason.contains("custom.desk"), "{}", faults[0].reason);

    let mut broken = good.clone();
    broken.id = id("desk");
    let faults = deployment_faults(&source(r#"["classic"]"#, &broken), known).unwrap_err();
    assert!(faults.iter().all(|fault| fault.path.starts_with("bundled_views[0]")), "{faults:?}");

    let faults = deployment_faults(r#"{"schema":"dna.deployment/1","revision":" "}"#, known).unwrap_err();
    assert_eq!(faults[0].path, "revision");
}
