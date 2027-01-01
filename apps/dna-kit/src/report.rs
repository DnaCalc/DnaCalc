//! What a person tells us: that something is missing, or anything else. The report is a text, the person sees all of
//! it before it goes, and nothing goes without their click (dc-z3zg5).
use crate::Session;
use leptos::prelude::*;

/// Where a report goes: the text and nothing else, by one POST. A fork may have no such place; then nothing offers a report.
pub const ADDRESS: Option<&str> = calc_identity::THIS.reports;

/// Who gets it, as a sentence names them.
pub fn receiver() -> &'static str {
    ADDRESS.map_or("nobody", calc_identity::host)
}

/// Why a build without an address sends none.
pub const NOWHERE: &str = "This program has no place to send reports to.";

/// What a report starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// The Excel members that were asked for, as refusals name them.
    pub missing: Vec<String>,
    /// What asked for them: `a macro`.
    pub met_in: &'static str,
    /// The level of macro security, when a macro asked.
    pub level: Option<&'static str>,
}

/// A member as Excel's documentation spells it: `Workbook.CustomXMLParts` for `_Workbook.CustomXMLParts`. What follows
/// a colon is about this one call and may hold the person's own text, so it is left out.
pub fn member(named: &str) -> String {
    let named = named.split(':').next().unwrap_or(named).trim();
    named.strip_prefix('_').unwrap_or(named).to_owned()
}

/// The members, each once, as a sentence lists them.
pub fn members(missing: &[String]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for named in missing.iter().map(|named| member(named)).filter(|named| !named.is_empty()) {
        if !all.contains(&named) {
            all.push(named);
        }
    }
    all
}

/// What the person reads when a macro asked for something DNA Calc does not have.
pub fn says(missing: &[String]) -> Option<String> {
    let members = members(missing);
    let (last, before) = members.split_last()?;
    let named = if before.is_empty() { last.clone() } else { format!("{} and {last}", before.join(", ")) };
    Some(format!("This macro uses {named}, which Excel has and DNA Calc does not have yet."))
}

/// The whole text that is sent, no more and no less.
pub fn text(about: &About, runs_in: &str, doing: &str, note: &str, email: &str) -> String {
    let mut lines = Vec::new();
    let members = members(&about.missing);
    if members.is_empty() {
        lines.push("About DNA Calc".to_owned());
    }
    lines.extend(members.iter().map(|member| format!("Missing in DNA Calc: {member}")));
    if !about.met_in.is_empty() {
        lines.push(format!("Met in: {}", about.met_in));
    }
    lines.push(format!("DNA Calc: {runs_in}"));
    if let Some(level) = about.level {
        lines.push(format!("Macro security: {level}"));
    }
    if !email.trim().is_empty() {
        lines.push(format!("Email for a reply: {}", email.trim()));
    }
    if !note.trim().is_empty() {
        lines.push(String::new());
        lines.push(note.trim().to_owned());
    }
    if !doing.trim().is_empty() {
        lines.push(String::new());
        lines.push("What I was doing:".to_owned());
        lines.push(doing.trim().to_owned());
    }
    lines.join("\n")
}

/// What we think the person was doing, as the box offers it to them: the view, their last steps if they had them kept,
/// and the last message on show. They can change it, and it goes only if they add it.
pub fn doing(view: &str, steps: &[String], message: &str) -> String {
    let mut lines = vec![format!("View: {view}")];
    lines.extend(steps.iter().enumerate().map(|(at, step)| format!("{}. {step}", at + 1)));
    let message: String = message.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect();
    if !message.is_empty() {
        lines.push(format!("Last message: {message}"));
    }
    lines.join("\n")
}

/// The version and where it runs: `0.1.0 in a browser`.
pub fn runs_in() -> String {
    format!("{} {}", env!("CARGO_PKG_VERSION"), page::place())
}

/// The address the person asked this computer to remember.
pub fn remembered() -> Option<String> {
    page::remembered()
}

/// Keeps the address on this computer, or forgets it. It is never sent but as a line of a report.
pub fn remember(email: Option<&str>) {
    page::remember(email);
}

/// Sends the text. `done` hears whether it arrived, or why not.
pub fn send(text: &str, done: impl FnOnce(Result<(), String>) + 'static) {
    match ADDRESS {
        Some(address) => page::send(address, text, done),
        None => done(Err(NOWHERE.into())),
    }
}

/// Sends a report whose box has closed, and says how it went. One that did not arrive comes back in its box.
pub(crate) fn submit(session: Session, text: String, back: impl FnOnce(String) + 'static) {
    session.say("Sending your report…");
    send(&text, move |sent| match sent {
        Ok(()) => session.say("Your report arrived. Thank you."),
        Err(why) => back(why),
    });
}

#[cfg(target_arch = "wasm32")]
mod page {
    use leptos::prelude::*;
    use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{AbortSignal, Headers, RequestInit, Response};

    const EMAIL: &str = "dnacalc.report-email";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub(super) fn remembered() -> Option<String> {
        storage()?.get_item(EMAIL).ok().flatten().filter(|email| !email.is_empty())
    }

    pub(super) fn remember(email: Option<&str>) {
        let Some(storage) = storage() else { return };
        let _ = match email.map(str::trim).filter(|email| !email.is_empty()) {
            Some(email) => storage.set_item(EMAIL, email),
            None => storage.remove_item(EMAIL),
        };
    }

    pub(super) fn place() -> String {
        let window = window();
        let system = window.navigator().platform().unwrap_or_default();
        let system = ["Win", "Mac", "Linux"].into_iter().find(|name| system.starts_with(name)).map_or("", |name| match name {
            "Win" => " on Windows",
            "Mac" => " on a Mac",
            _ => " on Linux",
        });
        match window.location().hostname().unwrap_or_default().as_str() {
            "dnacalc.app" => format!("desktop app{system}"),
            _ => format!("in a browser{system}"),
        }
    }

    /// A report that has no answer after this many milliseconds did not arrive.
    const PATIENCE: u32 = 20_000;

    pub(super) fn send(address: &str, text: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        let request = RequestInit::new();
        request.set_method("POST");
        request.set_body(&text.into());
        request.set_credentials(web_sys::RequestCredentials::Omit);
        request.set_signal(Some(&AbortSignal::timeout_with_u32(PATIENCE)));
        if let Ok(headers) = Headers::new() {
            let _ = headers.set("Content-Type", "text/plain;charset=UTF-8");
            request.set_headers(&headers);
        }
        let done = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
        let failed = done.clone();
        let answered = Closure::once_into_js(move |answer: JsValue| {
            let status = answer.dyn_into::<Response>().map(|answer| answer.status()).unwrap_or_default();
            if let Some(done) = done.take() {
                done(match status {
                    200..=299 => Ok(()),
                    429 => Err(format!("{} is getting many reports now. Your report was not kept. Please try again later.", super::receiver())),
                    _ => Err(format!("{} did not take the report (answer {status}).", super::receiver())),
                });
            }
        });
        let unreachable = Closure::once_into_js(move |_: JsValue| {
            if let Some(done) = failed.take() {
                done(Err(format!("No answer came from {}, so your report may not have arrived.", super::receiver())));
            }
        });
        let asked = window().fetch_with_str_and_init(address, &request);
        let _ = js_then(&asked, &answered, &unreachable);
    }

    /// `then` with functions that free themselves once called.
    fn js_then(promise: &JsValue, answered: &JsValue, failed: &JsValue) -> Result<JsValue, JsValue> {
        use leptos::web_sys::js_sys::{Function, Reflect};
        Reflect::get(promise, &"then".into())?.dyn_into::<Function>()?.call2(promise, answered, failed)
    }
}

/// Without a page there is nowhere to send from and nothing to remember with.
#[cfg(not(target_arch = "wasm32"))]
mod page {
    pub(super) fn remembered() -> Option<String> {
        None
    }
    pub(super) fn remember(_: Option<&str>) {}
    pub(super) fn place() -> String {
        "in a test".into()
    }
    pub(super) fn send(_: &str, _: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        done(Err("There is no page to send from.".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(missing: &[&str]) -> About {
        About { missing: missing.iter().map(|&name| name.to_owned()).collect(), met_in: "a macro", level: Some("Guarded") }
    }

    #[test]
    fn a_report_names_each_member_as_excel_does_and_holds_no_more_than_it_shows() {
        let report = text(&about(&["_Workbook.CustomXMLParts", "Range.Find LookIn comments", "_Workbook.CustomXMLParts"]), "0.1.0 in a browser", "", "", "");
        assert_eq!(
            report,
            "Missing in DNA Calc: Workbook.CustomXMLParts\nMissing in DNA Calc: Range.Find LookIn comments\n\
             Met in: a macro\nDNA Calc: 0.1.0 in a browser\nMacro security: Guarded",
        );
    }

    #[test]
    fn a_note_and_an_address_are_lines_only_when_the_person_gave_them() {
        let report = text(&About::default(), "0.1.0 in a browser", "", "  Sorting is odd.\n", " a@b.example ");
        assert_eq!(report, "About DNA Calc\nDNA Calc: 0.1.0 in a browser\nEmail for a reply: a@b.example\n\nSorting is odd.");
    }

    #[test]
    fn what_the_person_was_doing_goes_only_when_they_add_it() {
        let doing = doing("Grid", &["Undo, 2 times".to_owned(), "Bold".to_owned()], "The command is\nnot available here.");
        assert_eq!(doing, "View: Grid\n1. Undo, 2 times\n2. Bold\nLast message: The command is not available here.");
        assert!(text(&About::default(), "0.1.0", &doing, "", "").ends_with(&format!("\n\nWhat I was doing:\n{doing}")));
        assert_eq!(text(&About::default(), "0.1.0", " ", "", ""), "About DNA Calc\nDNA Calc: 0.1.0");
    }

    #[test]
    fn the_persons_own_text_after_a_colon_stays_out() {
        assert_eq!(member("Evaluate: Secret!A1 is not a formula"), "Evaluate");
    }

    #[test]
    fn a_message_names_the_members_in_words() {
        let missing = |names: &[&str]| says(&names.iter().map(|&name| name.to_owned()).collect::<Vec<_>>());
        assert_eq!(missing(&[]), None);
        assert_eq!(missing(&["_Workbook.Slicers"]).unwrap(), "This macro uses Workbook.Slicers, which Excel has and DNA Calc does not have yet.");
        assert!(missing(&["A.B", "C.D", "E.F"]).unwrap().contains("A.B, C.D and E.F,"));
    }
}
