//! The one AI icon at the end of the title bar, and its card (dc-uzzx8). It is a quiet outline while no agent can come
//! in, amber while the person has the door open, and filled once an agent may read anything of this workbook. The card
//! says so in words, and is where the person chooses what an agent may read, sees what it received and shuts the door.
//! A person who doesn't want the icon hides it; while the door is open it shows all the same.
use crate::notice::{self, Panel};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::Sheet;
use calc_skin::{AgentAccess, AgentChat, AgentDoor, AgentRules, AgentSent, Budget, Operation, query};
use dna_skin_runtime::commands::Args;
use leptos::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// The name its hiding is remembered under.
const ICON: &str = "agent-icon";
const BUDGET: Budget = Budget { cells: 1_024, nodes: 1_024, edges: 1_024, bytes: 4 * 1024 * 1024, millis: 1_000 };
/// What went to the agent, as many lines as the card shows at first.
const SENT: usize = 50;

/// What the workbook says about its door, its conversation and its rules, kept current.
pub(crate) fn following(session: Session) -> Memo<AgentChat> {
    let following = session.following_with_budget::<query::AgentChatOf>(BUDGET);
    Memo::new(move |before: Option<&AgentChat>| match following.at(Some(query::AgentChatOf {})) {
        Live::Ready(answer) => answer.body,
        Live::Refused(_) => AgentChat::default(),
        _ => before.cloned().unwrap_or_default(),
    })
}

/// Whether an agent with these rules can read anything that is in the workbook.
fn reads(rules: &AgentRules) -> bool {
    match &rules.access {
        AgentAccess::BuildOnly { names } => *names,
        AgentAccess::Sheets { sheets } => !sheets.is_empty(),
        AgentAccess::Workbook => true,
    }
}

/// How the icon looks, or `None` where it isn't there. Hidden, it still shows that an agent can come in.
fn state(agent: &AgentChat, wanted: bool) -> Option<&'static str> {
    match agent.door {
        AgentDoor::Unavailable => None,
        AgentDoor::Closed => wanted.then_some("none"),
        AgentDoor::Open { .. } if reads(&agent.rules) => Some("reads"),
        AgentDoor::Open { .. } => Some("connected"),
    }
}

fn who(agent: &AgentChat) -> &str {
    agent.agent.as_deref().unwrap_or("Your agent")
}

fn title(agent: &AgentChat) -> String {
    match (&agent.door, &agent.agent) {
        (AgentDoor::Open { .. }, Some(name)) => format!("{name} is connected to this workbook"),
        (AgentDoor::Open { .. }, None) => "Waiting for your agent".into(),
        _ => "No agent is connected".into(),
    }
}

/// What it can do now, in one or two sentences.
fn says(agent: &AgentChat) -> String {
    let who = who(agent);
    match &agent.rules.access {
        AgentAccess::BuildOnly { names: false } => format!("{who} can propose changes. It can’t read the workbook."),
        AgentAccess::BuildOnly { names: true } => format!("{who} can propose changes. It reads names and headings, and no other cells."),
        AgentAccess::Sheets { sheets } if sheets.is_empty() => format!("{who} can propose changes. Tick the sheets it may read."),
        AgentAccess::Sheets { sheets } if sheets.len() == 1 => format!("{who} can propose changes and read one sheet."),
        AgentAccess::Sheets { sheets } => format!("{who} can propose changes and read {} sheets.", sheets.len()),
        AgentAccess::Workbook => format!("{who} can propose changes and read everything in this workbook."),
    }
}

/// `14:05`, from Excel's count of days.
fn clock(at: f64) -> String {
    let minutes = (at.rem_euclid(1.) * 1440.).floor();
    format!("{:02}:{:02}", (minutes / 60.).floor(), minutes % 60.)
}

pub(crate) fn sent_line(sent: &AgentSent) -> String {
    let at = sent.at.map(|at| format!("{}  ", clock(at))).unwrap_or_default();
    let times = if sent.times > 1 { format!(", {} times", sent.times) } else { String::new() };
    format!("{at}{}{times}", sent.what)
}

fn with_sheet(access: &AgentAccess, sheet: Sheet, on: bool) -> AgentAccess {
    let mut sheets = match access {
        AgentAccess::Sheets { sheets } => sheets.clone(),
        _ => Vec::new(),
    };
    sheets.retain(|known| *known != sheet);
    if on {
        sheets.push(sheet);
    }
    AgentAccess::Sheets { sheets }
}

/// The person's choice of what an agent may read and call.
pub(crate) fn rules(session: Session, agent: Memo<AgentChat>) -> impl IntoView {
    static FORMS: AtomicU32 = AtomicU32::new(0);
    // Two of these can be on the page: one on the card and one beside the chat.
    let group = format!("dna-agent-access-{}", FORMS.fetch_add(1, Ordering::Relaxed));
    let now = Memo::new(move |_| agent.with(|agent| agent.rules.clone()));
    let set = move |change: &dyn Fn(&mut AgentRules)| {
        let mut rules = now.get_untracked();
        change(&mut rules);
        session.operate(Operation::SetAgentRules { rules }, None);
    };
    let allow = move |access: AgentAccess| set(&|rules| rules.access = access.clone());
    let sheets = Memo::new(move |_| session.summary().into_iter().flat_map(|book| book.sheets)
        .filter(|sheet| sheet.worksheet).map(|sheet| (sheet.sheet, sheet.name)).collect::<Vec<_>>());
    let level = move |name: &'static str, title: &'static str, text: &'static str, is: fn(&AgentAccess) -> bool, to: fn() -> AgentAccess| view! {
        <label><input type="radio" name=group.clone() data-access=name prop:checked=move || now.with(|now| is(&now.access))
            on:change=move |_| allow(to())/><span><b>{title}</b><br/>{text}</span></label>
    };
    let build = |access: &AgentAccess| matches!(access, AgentAccess::BuildOnly { .. });
    let chosen = |access: &AgentAccess| matches!(access, AgentAccess::Sheets { .. });
    let whole = |access: &AgentAccess| matches!(access, AgentAccess::Workbook);
    view! {
        <fieldset class="dna-agent-rules" data-dnacalc="agent-rules">
            <legend>"What it may read"</legend>
            {level("build-only", "Build only", "No cells, no results, no errors.", build, AgentAccess::default)}
            <Show when=move || now.with(|now| build(&now.access))>
                <label class="dna-agent-more"><input type="checkbox" data-access="names"
                    prop:checked=move || now.with(|now| now.access == AgentAccess::BuildOnly { names: true })
                    on:change=move |event| allow(AgentAccess::BuildOnly { names: event_target_checked(&event) })/>
                    "Tell it the names of sheets, tables and columns"</label>
            </Show>
            {level("sheets", "Chosen sheets", "The sheets you tick, and the results on them.", chosen, || AgentAccess::Sheets { sheets: Vec::new() })}
            <Show when=move || now.with(|now| chosen(&now.access))>
                <div class="dna-agent-more dna-agent-sheets">
                    <For each=move || sheets.get() key=Clone::clone children=move |(sheet, name)| view! {
                        <label><input type="checkbox" data-sheet=name.clone()
                            prop:checked=move || now.with(|now| matches!(&now.access, AgentAccess::Sheets { sheets } if sheets.contains(&sheet)))
                            on:change=move |event| allow(with_sheet(&now.get_untracked().access, sheet, event_target_checked(&event)))/>{name}</label>
                    }/>
                </div>
            </Show>
            {level("workbook", "Whole workbook", "Everything, its macros and hidden sheets too.", whole, || AgentAccess::Workbook)}
            <label class="dna-agent-calls"><input type="checkbox" data-access="calls" prop:checked=move || now.with(|now| now.calls)
                on:change=move |event| { let calls = event_target_checked(&event); set(&|rules| rules.calls = calls); }/>
                "Let it call add-in functions and macros when it tries values"</label>
        </fieldset>
    }
}

fn card(session: Session, agent: Memo<AgentChat>, panel: Panel) -> impl IntoView {
    let open = Memo::new(move |_| agent.with(|agent| matches!(agent.door, AgentDoor::Open { .. })));
    let sent = Memo::new(move |_| agent.with(|agent| agent.sent.iter().rev().take(SENT).map(sent_line).collect::<Vec<_>>()));
    let admit = move |admit: bool| session.operate(Operation::AdmitAgent { admit }, None);
    view! {
        <div class="dna-notice-card dna-agent-card" role="dialog" data-dnacalc="agent-card" aria-label=move || agent.with(title) node_ref=panel.node>
            <strong>{move || agent.with(title)}</strong>
            <p role="status" data-dnacalc="agent-says">{move || if open.get() {
                agent.with(says)
            } else {
                "An agent is an AI program of your own, such as Claude Code. Connect it, and it can propose changes here. You accept each one.".into()
            }}</p>
            {rules(session, agent)}
            <p class="dna-agent-trust">"DNA Calc itself sends your workbook to no AI service. What an agent reads goes where its own program sends it."</p>
            <Show when=move || !sent.with(Vec::is_empty)>
                <details data-dnacalc="agent-sent">
                    <summary>"What it received"</summary>
                    <ol tabindex="0" aria-label="What an agent received">{move || sent.get().into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}</ol>
                </details>
            </Show>
            <Show when=move || open.get() fallback=move || view! {
                <div class="dna-notice-foot">
                    <button type="button" data-dnacalc="agent-card-connect" on:click=move |_| admit(true)>"Connect your agent"</button>
                    <button type="button" data-dnacalc="agent-icon-hide" on:click=move |_| { panel.close(); notice::show(ICON, false); }>"Hide this icon"</button>
                </div>
            }>
                {crate::assistant::ways_in(agent)}
                <div class="dna-notice-foot">
                    <button type="button" data-dnacalc="agent-card-disconnect" on:click=move |_| admit(false)>"Disconnect"</button>
                    <button type="button" on:click=move |_| panel.close()>"Close"</button>
                </div>
            </Show>
        </div>
    }
}

/// The icon and its card. It isn't there where no agent can come in, as on a page that nobody's computer serves.
pub fn view(session: Session) -> impl IntoView {
    let agent = following(session);
    let panel = Panel::new();
    let state = Memo::new(move |_| agent.with(|agent| state(agent, notice::shown(ICON))));
    let button = NodeRef::<leptos::html::Button>::new();
    view! {
        <Show when=move || state.with(Option::is_some)>
            <div class="dna-notice dna-agent-icon" data-dnacalc="agent-icon" data-state=move || state.get()
                on:pointerenter=move |_| panel.stay() on:pointerleave=move |_| panel.leave()
                on:focusout=move |_| panel.leave()
                on:keydown=move |event| if event.key() == "Escape" {
                    event.stop_propagation();
                    panel.close();
                    if let Some(button) = button.get_untracked() {
                        let _ = button.focus();
                    }
                }>
                <button type="button" node_ref=button aria-label=move || agent.with(|agent| if agent.door == AgentDoor::Closed { title(agent) } else { format!("{}. {}", title(agent), says(agent)) })
                    aria-expanded=move || panel.is_open().to_string() on:click=move |_| panel.stay()>
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.5C12.8 8.2 15.8 11.2 21.5 12C15.8 12.8 12.8 15.8 12 21.5C11.2 15.8 8.2 12.8 2.5 12C8.2 11.2 11.2 8.2 12 2.5Z"/></svg>
                </button>
                <Show when=move || panel.is_open()>{card(session, agent, panel)}</Show>
            </div>
        </Show>
    }
}

/// The same levers for a key or a search.
pub fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global("agent.connect", "Connect your agent", &[], move |_| {
            session.operate(Operation::AdmitAgent { admit: true }, None);
            Ok(())
        }),
        ViewCommand::global("agent.disconnect", "Disconnect your agent", &[], move |_| {
            session.operate(Operation::AdmitAgent { admit: false }, None);
            Ok(())
        }),
        ViewCommand::global("agent.icon", "Show the agent icon", &[], |invocation| {
            notice::show(ICON, invocation.args.as_bool().unwrap_or(true));
            Ok(())
        })
        .args(Args::Schema(serde_json::json!({ "type": "boolean" }))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: plain words, the same on every target.
    #[test]
    fn dc_uzzx8__the_icon_is_filled_only_when_something_can_be_read() {
        let rules = |access| AgentRules { access, calls: true };
        assert!(!reads(&AgentRules::default()));
        assert!(!reads(&rules(AgentAccess::Sheets { sheets: Vec::new() })));
        assert!(reads(&rules(AgentAccess::BuildOnly { names: true })));
        assert!(reads(&rules(AgentAccess::Workbook)));
        let at = |door: AgentDoor, access| AgentChat { door, rules: rules(access), ..AgentChat::default() };
        let open = || AgentDoor::Open { address: "http://127.0.0.1:1/agent/a".into() };
        for wanted in [true, false] {
            assert_eq!(state(&at(AgentDoor::Unavailable, AgentAccess::Workbook), wanted), None);
            assert_eq!(state(&at(AgentDoor::Closed, AgentAccess::Workbook), wanted), wanted.then_some("none"));
            assert_eq!(state(&at(open(), AgentAccess::default()), wanted), Some("connected"));
            assert_eq!(state(&at(open(), AgentAccess::Workbook), wanted), Some("reads"));
        }
        let line = AgentSent { what: "Sheet1!A1:D20".into(), at: Some(46_024.75), times: 2 };
        assert_eq!(sent_line(&line), "18:00  Sheet1!A1:D20, 2 times");
    }
}
