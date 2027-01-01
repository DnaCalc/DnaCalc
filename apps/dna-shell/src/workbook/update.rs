//! A newer version of DNA Calc: a button in the title bar when one is ready, and a line above the sheet that says what is
//! new and installs it. Only the desktop program updates itself. It looks, fetches and installs
//! (dna-calc-desktop, app/update.rs); what it knows comes as `window.__dnacalcUpdate`. In a browser there is none of this.
use super::command_button;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;

/// Opens and closes the line about updates.
pub(super) const OPEN: &str = "shell.updates";
const RESTART: &str = "shell.update-now";
const WHEN_CLOSED: &str = "shell.update-when-closed";
const LOOK: &str = "shell.look-for-updates";
const BY_ITSELF: &str = "shell.look-for-updates-by-itself";
const PAGE: &str = "shell.download-page";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct News {
    current: String,
    /// The newer version, and what is new in it.
    version: Option<String>,
    notes: Vec<String>,
    /// It is prepared, and only waits to be installed.
    ready: bool,
    when_closed: bool,
    off: bool,
    /// Somebody who looks after this computer has switched updates off.
    forbidden: bool,
    looking: bool,
    /// The person has asked to look.
    wanted: bool,
    said: Option<String>,
    problem: Option<String>,
}

fn read(told: &str) -> Option<News> {
    let told: serde_json::Value = serde_json::from_str(told).ok()?;
    let text = |name: &str| told[name].as_str().map(str::to_owned);
    let is = |name: &str| told[name].as_bool().unwrap_or(false);
    Some(News {
        current: text("current")?,
        version: text("version"),
        notes: told["notes"].as_array().into_iter().flatten().filter_map(|note| note.as_str().map(str::to_owned)).collect(),
        ready: is("ready"),
        when_closed: is("when_closed"),
        off: is("off"),
        forbidden: is("forbidden"),
        looking: is("looking"),
        wanted: is("wanted"),
        said: text("said"),
        problem: text("problem"),
    })
}

#[derive(Clone, Copy)]
struct Known {
    update: RwSignal<Option<News>>,
    open: RwSignal<bool>,
}

impl Default for Known {
    fn default() -> Self {
        Self { update: RwSignal::new(None), open: RwSignal::new(false) }
    }
}

fn known(session: Session) -> Known {
    session.local::<Known>()
}

/// Whether this DNA Calc updates itself.
pub(super) fn offered(session: Session) -> bool {
    known(session).update.with(Option::is_some)
}

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    let ask = move |id, title, message: &'static str| {
        ViewCommand::global(id, title, &[], move |_| {
            if !untrack(|| offered(session)) {
                return Err("This DNA Calc does not update itself.".into());
            }
            page::ask(message);
            Ok(())
        })
    };
    vec![
        ViewCommand::global(OPEN, "Updates of DNA Calc", &[], move |_| {
            if !untrack(|| offered(session)) {
                return Err("This DNA Calc does not update itself.".into());
            }
            known(session).open.update(|open| *open = !*open);
            Ok(())
        }),
        ask(RESTART, "Install the update now", "update.restart"),
        ask(WHEN_CLOSED, "Install the update when DNA Calc closes, or not", "update.when-closed"),
        ask(LOOK, "Look for an update", "update.look"),
        ViewCommand::global(BY_ITSELF, "Look for updates by itself, or not", &[], move |_| {
            let off = untrack(|| known(session).update.with(|update| update.as_ref().map(|update| update.off)));
            page::ask(if off.ok_or("This DNA Calc does not update itself.")? { "update.on" } else { "update.off" });
            Ok(())
        }),
        ask(PAGE, "Open the page with DNA Calc's downloads", "update.page"),
    ]
}

/// Listens to the program for as long as the workbook is mounted.
pub(super) fn listen(session: Session) {
    let known = known(session);
    let hear = move || {
        let Some(now) = page::told().and_then(|told| read(&told)) else { return };
        let before = known.update.get_untracked();
        if let Some(said) = now.said.clone().filter(|said| before.as_ref().and_then(|before| before.said.as_ref()) != Some(said)) {
            session.say(&said);
        }
        known.update.set(Some(now));
    };
    hear();
    let listener = window_event_listener_untyped("dnacalc-update", move |_| hear());
    on_cleanup(move || listener.remove());
}

/// The button in the title bar.
pub(super) fn button(session: Session) -> impl IntoView {
    let label = Memo::new(move |_| known(session).update.with(|update| {
        let update = update.as_ref()?;
        update.version.as_ref()?;
        Some(if update.when_closed { "Updates when you close" } else if update.ready { "Update ready" } else { "New version" })
    }));
    move || label.get().map(|label| view! {
        <button type="button" class="dna-update-ready" data-command=OPEN data-dnacalc="update-ready"
            aria-expanded=move || known(session).open.get().to_string()
            on:click=move |_| { let _ = session.command(OPEN); }>{label}</button>
    })
}

/// What the line says, before its buttons.
fn sentence(update: &News) -> String {
    match (&update.version, update.ready) {
        (Some(version), true) if update.when_closed => format!("DNA Calc {version} installs itself when you close DNA Calc."),
        // A build with the same version number, or files of this one that are not here yet.
        (Some(version), true) if *version == update.current => format!("An update of DNA Calc {version} is ready. Your workbooks open again after the update."),
        (Some(version), true) => format!("DNA Calc {version} is ready. Your workbooks open again after the update."),
        (Some(version), false) if *version == update.current => "DNA Calc moves to another folder, together with its IDE, and only its installer can do that. \
            Download and start it once. Your settings stay, and updates come by themselves again.".into(),
        (Some(version), false) => format!(
            "DNA Calc {version} is out. This DNA Calc is in a folder that it cannot change, so install the new version the way you installed this one."
        ),
        _ if update.forbidden => format!("This is DNA Calc {}. Updates are switched off on this computer.", update.current),
        _ if update.looking && update.wanted => "Looking for a newer DNA Calc…".into(),
        _ if update.problem.is_some() && update.wanted => match update.problem.as_deref().unwrap_or_default() {
            "offline" => "DNA Calc could not look for a newer version. Is this computer connected to the Internet?",
            "unsigned" => "What was offered as a newer version is not signed by the makers of DNA Calc, so it was left alone.",
            _ => "DNA Calc could not look for a newer version just now. Try again later.",
        }.into(),
        _ if update.wanted => format!("DNA Calc {} is the newest version.", update.current),
        _ if update.off => format!("This is DNA Calc {}. It does not look for newer versions by itself.", update.current),
        _ => format!("This is DNA Calc {}. It looks for newer versions by itself, and installs one only when you say so.", update.current),
    }
}

/// The line about updates, among what the window has to say above the sheet.
pub(super) fn bar(session: Session) -> impl IntoView {
    let known = known(session);
    move || known.update.get().filter(|_| known.open.get()).map(|update| {
        let (newer, notes) = (update.version.is_some(), update.notes.clone());
        view! {
            <aside class="dna-recovery" role="status" data-dnacalc="update">
                <span>
                    {sentence(&update)}
                    {(newer && !notes.is_empty()).then(|| view! {
                        <ul>{notes.into_iter().map(|note| view! { <li>{note}</li> }).collect_view()}</ul>
                    })}
                </span>
                {update.ready.then(|| command_button(session, RESTART, "Restart now"))}
                {update.ready.then(|| command_button(session, WHEN_CLOSED, if update.when_closed { "Don't install on closing" } else { "When I close DNA Calc" }))}
                {(newer && !update.ready).then(|| command_button(session, PAGE, "Open the download page"))}
                {(!newer && !update.forbidden).then(|| command_button(session, LOOK, "Look now"))}
                {(!newer && !update.forbidden).then(|| {
                    command_button(session, BY_ITSELF, if update.off { "Look by itself" } else { "Don't look by itself" })
                })}
                {command_button(session, OPEN, if newer { "Later" } else { "Close" })}
            </aside>
        }
    })
}

#[cfg(target_arch = "wasm32")]
mod page {
    use leptos::prelude::window;
    use leptos::wasm_bindgen::{JsCast, JsValue};
    use leptos::web_sys::js_sys::{Function, Reflect};

    pub(super) fn told() -> Option<String> {
        Reflect::get(&window(), &"__dnacalcUpdate".into()).ok()?.as_string()
    }

    pub(super) fn ask(message: &str) {
        let asked = || -> Result<JsValue, JsValue> {
            let desktop = Reflect::get(&window(), &"__dnacalcDesktop".into())?;
            Reflect::get(&desktop, &"command".into())?.dyn_into::<Function>()?.call1(&desktop, &message.into())
        };
        let _ = asked();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod page {
    pub(super) fn told() -> Option<String> {
        None
    }

    pub(super) fn ask(_: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_line_says_what_the_program_knows() {
        let says = |more: &str| sentence(&read(&format!("{{\"current\":\"0.2.0\"{more}}}")).unwrap());
        assert!(says("").contains("only when you say so"));
        assert!(says(",\"wanted\":true").contains("0.2.0 is the newest"));
        assert!(says(",\"wanted\":true,\"looking\":true").starts_with("Looking"));
        assert!(says(",\"wanted\":true,\"problem\":\"offline\"").contains("Internet"));
        assert!(says(",\"wanted\":true,\"problem\":\"unsigned\"").contains("not signed"));
        assert!(says(",\"wanted\":true,\"problem\":\"other\"").contains("Try again later"));
        assert!(says(",\"version\":\"0.3.0\",\"ready\":true,\"off\":true").contains("0.3.0 is ready"));
        assert!(says(",\"version\":\"0.2.0\",\"ready\":true").starts_with("An update of DNA Calc 0.2.0"));
        assert!(says(",\"version\":\"0.3.0\",\"ready\":true,\"when_closed\":true").contains("when you close"));
        assert!(says(",\"version\":\"0.3.0\"").contains("cannot change"));
        assert!(says(",\"version\":\"0.2.0\"").contains("its installer"));
        assert!(says(",\"forbidden\":true,\"off\":true").contains("switched off on this computer"));
        assert_eq!(read("{}"), None);
    }
}
