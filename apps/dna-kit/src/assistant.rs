//! The `suggestions` and `chat` blocks. Both offer changes as proposals: a card shows what the workbook's own
//! preview says, and nothing is written before the person accepts it. No outside service is asked anything. The
//! person can let an agent of their own in to the workbook; chat then goes to it, and its proposals come here.
use crate::{Live, Seam, Session, refusal_text};
use calc_skin::address::{address, quoted_sheet};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    AgentChat, AgentDoor, Batch, Budget, Change, ChatProposal, DependencyDirection, DependencyGrouping, Evidence, Interest, ModelPropertyDiff, Preview, PreviewDepth,
    Operation, ProposalStatus, RawValue, Refusal, SourceRef, Stamp, WorkbookId, query,
};
use dna_skin_runtime::assistant::{self, EXAMPLES, Facts, Offer, Place, Reading};
use dna_skin_runtime::blocks::{BlockFocus, BlockSpec, Region};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsValue, closure::Closure};
use serde_json::json;
use std::collections::BTreeSet;

mod speech;

/// What reading around the active cell, and one preview, may cost.
const BUDGET: Budget = Budget { cells: 32_768, nodes: 65_536, edges: 65_536, bytes: 4 * 1024 * 1024, millis: 1_000 };
/// Changed cells written out on one card.
const LINES: usize = 6;

/// What was said in this window. It is not kept with the workbook.
#[derive(Clone, Copy, Default)]
struct Conversation {
    workbook: RwSignal<Option<WorkbookId>>,
    lines: RwSignal<Vec<Line>>,
    dismissed: RwSignal<BTreeSet<String>>,
    /// The last line taken from the workbook's own conversation, which holds what an agent and the person said.
    heard: RwSignal<u64>,
}

#[derive(Clone)]
struct Line {
    id: usize,
    person: bool,
    text: String,
    /// Counted, because a line is often taken in by an effect: a signal of the effect's own would end when it runs again.
    proposal: Option<(Source, ArcRwSignal<Fate>)>,
}

/// Where a proposal comes from: this page, or an agent whose proposal the workbook holds.
#[derive(Clone)]
enum Source {
    Page(Offer),
    Agent(ChatProposal),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fate {
    #[default]
    Open,
    /// Accepted in words. It is written once its preview is there and allows it.
    Wanted,
    Accepted,
    Dismissed,
}

impl Conversation {
    fn of(session: Session) -> Self {
        let held = session.local::<Self>();
        Effect::new(move |_| {
            let workbook = session.stamp().map(|stamp| stamp.workbook);
            if held.workbook.get_untracked() != workbook {
                held.workbook.set(workbook);
                held.lines.set(Vec::new());
                held.dismissed.set(BTreeSet::new());
                held.heard.set(0);
            }
        });
        held
    }

    fn add(self, person: bool, text: impl Into<String>, offer: Option<Offer>) {
        self.push(person, text.into(), offer.map(Source::Page));
    }

    fn push(self, person: bool, text: String, source: Option<Source>) {
        self.lines.update(|lines| lines.push(Line {
            id: lines.len(), person, text, proposal: source.map(|source| (source, ArcRwSignal::new(Fate::Open))),
        }));
    }

    /// Takes in what is new in the workbook's own conversation.
    fn hear(self, chat: &AgentChat) {
        let heard = self.heard.get_untracked();
        for line in chat.lines.iter().filter(|line| line.number > heard) {
            self.push(line.agent.is_none(), line.text.clone(), line.proposal.clone().map(Source::Agent));
            self.heard.set(line.number);
        }
    }

    /// The last proposal that waits for an answer.
    fn waiting(self) -> Option<ArcRwSignal<Fate>> {
        self.lines.with_untracked(|lines| {
            lines.iter().rev().filter_map(|line| line.proposal.as_ref()).map(|(_, fate)| fate.clone())
                .find(|fate| fate.get_untracked() == Fate::Open)
        })
    }
}

pub(crate) fn install_blocks(blocks: &mut crate::view::InstalledBlocks) {
    let spec = |id, label| {
        BlockSpec::new(id, label, &[Region::Page])
            .focus(BlockFocus::Tab)
            .capability("write", false, "Proposals are shown and cannot be accepted")
            .example(json!({}), json!({ "label": label }))
    };
    blocks.install(spec("suggestions", "Suggestions").states(&["reading", "empty", "ready"]), |part| {
        suggestions(part.session, part.label).into_any()
    });
    blocks.install(spec("chat", "Chat").states(&["ready", "listening"]), |part| chat(part.session, part.label).into_any());
}

fn derived<T>(answer: Live<calc_skin::Answer<Evidence<T>>>) -> Option<T> {
    match answer {
        Live::Ready(answer) => match answer.body {
            Evidence::Observed { body, .. } | Evidence::Derived { body, .. } => Some(body),
            Evidence::Unavailable { .. } => None,
        },
        _ => None,
    }
}

/// The cells the suggestions look at: 200 rows by 26 columns with the active cell in them.
fn around(active: Key) -> Area {
    let start = |at: u32, size: u32| if at <= size { 1 } else { at - size / 2 };
    let (row, column) = (start(active.2, 200), start(active.3, 26));
    Area(Key(active.0, active.1, row, column), Key(active.0, active.1, (row + 199).min(1_048_576), (column + 25).min(16_384)))
}

fn suggestions(session: Session, label: String) -> impl IntoView {
    let conversation = Conversation::of(session);
    let cells = session.following_with_budget::<query::Cells>(BUDGET);
    let structure = session.following_with_budget::<query::StructureOf>(BUDGET);
    let issues = session.following_with_budget::<query::IssuesIn>(BUDGET);
    let dependencies = session.following_with_budget::<query::Deps>(BUDGET);
    let place = Memo::new(move |_| session.active().map(around));
    let sheet = Memo::new(move |_| {
        let at = session.active().map(|at| Sheet(at.0, at.1))?;
        Some((at, session.summary()?.sheets.into_iter().find(|own| own.sheet == at && own.worksheet)?.name))
    });
    // The offers last shown stay while new ones are read, so the list does not blink at every key.
    let offers = Memo::new(move |before: Option<&Option<Vec<Offer>>>| {
        let (Some(area), Some((at, name))) = (place.get(), sheet.get()) else { return Some(Vec::new()) };
        let scope = SourceRef::Sheet(at);
        let read = cells.at(Some(query::Cells { interest: Interest::Area(area) }));
        let structure = derived(structure.at(Some(query::StructureOf { scope: scope.clone() })));
        let issues = derived(issues.at(Some(query::IssuesIn { scope: scope.clone() })));
        let dependencies = derived(dependencies.at(Some(query::Deps {
            of: scope, dir: DependencyDirection::Precedents, depth: 1, group: DependencyGrouping::Reference,
        })));
        let Live::Ready(read) = read else { return before.cloned().flatten() };
        Some(assistant::suggestions(Facts {
            active: session.active()?, sheet_name: &name, cells: &read.body.cells, structure: structure.as_ref(),
            issues: issues.as_ref(), dependencies: dependencies.as_ref(),
        }))
    });
    let shown = Memo::new(move |_| {
        offers.get().map(|offers| {
            conversation.dismissed.with(|dismissed| {
                offers.into_iter().filter(|offer| !dismissed.contains(&offer.title)).collect::<Vec<_>>()
            })
        })
    });
    let opened = RwSignal::new(None::<String>);
    let name = label.clone();
    view! {
        <section class="dna-page-card dna-assistant" data-dnacalc="suggestions" aria-label=name
            data-state=move || match shown.get() { None => "reading", Some(offers) if offers.is_empty() => "empty", _ => "ready" }>
            <h2>{label}</h2>
            <Show when=move || session.summary().is_some_and(|book| book.pending_proposals > 0)>
                <p data-dnacalc="agent-waiting">"An agent has proposed changes to this workbook. "
                    <button type="button" data-command="proposal.open" on:click=move |_| { let _ = session.command("proposal.open"); }>
                        "Review proposals"
                    </button>
                </p>
            </Show>
            <Show when=move || shown.with(|offers| offers.as_ref().is_some_and(Vec::is_empty))>
                <p>"Nothing to suggest here. Suggestions change as you work."</p>
            </Show>
            <ul>
                <For each=move || shown.get().unwrap_or_default() key=|offer| (offer.title.clone(), offer.why.clone())
                    children=move |offer| suggestion(session, conversation, opened, offer)/>
            </ul>
        </section>
    }
}

fn suggestion(session: Session, conversation: Conversation, opened: RwSignal<Option<String>>, offer: Offer) -> impl IntoView {
    let (title, at) = (offer.title.clone(), offer.at);
    let points = offer.changes.is_empty();
    let open = {
        let title = title.clone();
        Memo::new(move |_| !points && opened.with(|opened| opened.as_ref() == Some(&title)))
    };
    let dismiss = {
        let title = title.clone();
        move || conversation.dismissed.update(|dismissed| { dismissed.insert(title.clone()); })
    };
    let fate = RwSignal::new(Fate::Open);
    Effect::new({
        let dismiss = dismiss.clone();
        move |_| if fate.get() == Fate::Dismissed { dismiss() }
    });
    view! {
        <li data-suggestion=title.clone()>
            <button type="button" class="dna-suggestion-title" aria-expanded=(!points).then_some(move || open.get().to_string())
                on:click={
                    let title = title.clone();
                    move |_| {
                        session.select_cell(at);
                        opened.update(|opened| *opened = (opened.as_ref() != Some(&title)).then(|| title.clone()));
                    }
                }>{title.clone()}</button>
            <small>{offer.why.clone()}</small>
            {move || if open.get() {
                proposal(session, Source::Page(offer.clone()), fate).into_any()
            } else if points {
                let dismiss = dismiss.clone();
                view! { <button type="button" class="dna-quiet" on:click=move |_| dismiss()>"Dismiss"</button> }.into_any()
            } else {
                ().into_any()
            }}
        </li>
    }
}

fn batch(offer: &Offer, base: &Stamp) -> Batch {
    Batch {
        id: String::new(),
        workbook: Some(base.workbook.clone()),
        base: Some(base.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(offer.title.clone()),
        changes: offer.changes.iter().cloned().map(Change::Model).collect(),
    }
}

/// One proposal: what it writes and what results change, for the workbook as it is now.
fn proposal(session: Session, source: Source, fate: RwSignal<Fate>) -> impl IntoView {
    let now = Memo::new(move |_| session.stamp().map(|stamp| (stamp.workbook, stamp.model)));
    let seen = RwSignal::new(None::<Result<Preview, Refusal>>);
    let ticket = StoredValue::new(0u32);
    Effect::new({
        let source = source.clone();
        move |_| {
            now.track();
            let Some(stamp) = untrack(|| session.stamp()).filter(|_| matches!(fate.get_untracked(), Fate::Open | Fate::Wanted)) else { return };
            ticket.update_value(|ticket| *ticket += 1);
            let asked = ticket.get_value();
            let mine = move || ticket.try_get_value() == Some(asked);
            let again = source.clone();
            look(session, &source, &stamp.clone(), PreviewDepth::WithEffects { budget: BUDGET }, move |result| {
                // Some results can only be known by writing: those of a workbook with RAND, for one.
                let unknown = matches!(&result, Ok(preview)
                    if matches!(preview.refusal, Some(Refusal::NotModelled { .. } | Refusal::OverBudget { .. })));
                if !mine() {
                } else if unknown {
                    look(session, &again, &stamp, PreviewDepth::WritesOnly, move |result| if mine() {
                        seen.set(Some(result.map(|mut preview| {
                            preview.warnings.push("The results show after you accept.".into());
                            preview
                        })));
                    });
                } else {
                    seen.set(Some(result));
                }
            });
        }
    });
    // Only what the card shows can be accepted, for the revision it was shown for.
    let ready = Memo::new(move |_| {
        let current = now.get();
        matches!(session.seam(), Seam::Idle) && session.edit().is_none()
            && seen.with(|seen| matches!(seen, Some(Ok(preview))
                if preview.refusal.is_none() && current == Some((preview.base.workbook.clone(), preview.base.model))))
    });
    let accept = move || {
        let Some(base) = seen.with_untracked(|seen| seen.as_ref()?.as_ref().ok().map(|preview| preview.base.clone())) else { return };
        if ready.get_untracked() {
            fate.set(Fate::Open);
            match &source {
                Source::Page(offer) => session.submit_then(batch(offer, &base), move || { let _ = fate.try_set(Fate::Accepted); }),
                Source::Agent(proposal) => decide(session, proposal, true, move |result| match result {
                    Ok(_) => { let _ = fate.try_set(Fate::Accepted); }
                    Err(reason) => { let _ = seen.try_set(Some(Err(reason))); }
                }),
            }
        }
    };
    Effect::new({
        let accept = accept.clone();
        move |_| if fate.get() == Fate::Wanted && ready.get() { accept() }
    });
    view! {
        <div class="dna-proposal" data-dnacalc="proposal-card" data-ready=move || ready.get().to_string()>
            {move || match seen.get() {
                None => view! { <p aria-busy="true">"Working out what changes…"</p> }.into_any(),
                Some(Err(reason)) => view! { <p role="alert">{refusal_text(reason)}</p> }.into_any(),
                Some(Ok(preview)) => shown_preview(session, preview).into_any(),
            }}
            <div class="dna-page-tools">
                <button type="button" data-dnacalc="proposal-accept" disabled=move || !ready.get() on:click=move |_| accept()>"Accept"</button>
                <button type="button" data-dnacalc="proposal-dismiss" on:click=move |_| fate.set(Fate::Dismissed)>"Dismiss"</button>
            </div>
        </div>
    }
}

fn pending(proposal: &ChatProposal) -> Vec<calc_skin::UnitId> {
    proposal.units.iter().filter(|(_, status)| *status == ProposalStatus::Pending).map(|(unit, _)| unit.clone()).collect()
}

fn look(
    session: Session, source: &Source, base: &Stamp, depth: PreviewDepth, complete: impl FnOnce(Result<Preview, Refusal>) + 'static,
) {
    match source {
        Source::Page(offer) => session.preview_batch(batch(offer, base), depth, complete),
        Source::Agent(proposal) => session.preview_proposal(proposal.id.clone(), pending(proposal), depth, complete),
    }
}

fn decide(session: Session, proposal: &ChatProposal, accept: bool, complete: impl FnOnce(Result<Stamp, Refusal>) + 'static) {
    let units = pending(proposal);
    let (accept, reject) = if accept { (units, Vec::new()) } else { (Vec::new(), units) };
    session.decide_proposal(proposal.id.clone(), accept, reject, complete);
}

fn place_of(session: Session, at: Key) -> String {
    let here = address(at.2, at.3);
    if untrack(|| session.active()).is_some_and(|active| (active.0, active.1) == (at.0, at.1)) {
        return here;
    }
    untrack(|| session.summary()).and_then(|book| book.sheets.into_iter().find(|sheet| sheet.sheet == Sheet(at.0, at.1)))
        .map_or(here.clone(), |sheet| format!("{}!{here}", quoted_sheet(&sheet.name)))
}

fn shown_preview(session: Session, preview: Preview) -> impl IntoView {
    let empty = preview.kind().is_none() && preview.refusal.is_none();
    let more = |count: usize| count.checked_sub(LINES).filter(|more| *more > 0).map(|more| view! { <li>{format!("and {more} more")}</li> });
    let (writes, effects) = (preview.writes.len(), preview.effects.len());
    let blank = |text: Option<String>| text.filter(|text| !text.is_empty()).unwrap_or_else(|| "blank".into());
    view! {
        {empty.then(|| view! { <p>"This changes nothing: the workbook already has it."</p> })}
        <ul data-dnacalc="proposal-writes">
            {preview.writes.into_iter().take(LINES).map(|write| view! {
                <li><strong>{place_of(session, write.at)}</strong>" "<code>{blank(write.before)}</code>" becomes "<code>{blank(write.after)}</code></li>
            }).collect_view()}
            {more(writes)}
            {property_lines(session, preview.properties).into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}
        </ul>
        {(effects > 0).then(|| view! {
            <ul data-dnacalc="proposal-effects">
                {preview.effects.into_iter().take(LINES).map(|effect| view! {
                    <li><strong>{place_of(session, effect.at)}</strong>" shows "<code>{shown_value(&effect.after.value)}</code></li>
                }).collect_view()}
                {more(effects)}
            </ul>
        })}
        {preview.warnings.into_iter().map(|warning| view! { <p>{warning}</p> }).collect_view()}
        {preview.refusal.map(|reason| view! { <p role="alert">{refusal_text(reason)}</p> })}
    }
}

/// A result in at most Excel's fifteen digits.
fn shown_value(value: &RawValue) -> String {
    match value {
        RawValue::Number { bits } => {
            let number = f64::from_bits(*bits);
            format!("{number:.14e}").parse::<f64>().unwrap_or(number).to_string()
        }
        other => other.display(),
    }
}

/// What changes beside entries. The table that holds a number format goes unsaid where its cells are named.
fn property_lines(session: Session, properties: Vec<ModelPropertyDiff>) -> Vec<String> {
    let formats = properties.iter().any(|property| matches!(property, ModelPropertyDiff::NumberFormat { .. }));
    let table = |property: &ModelPropertyDiff| {
        matches!(property, ModelPropertyDiff::Scope { property: calc_skin::ModelProperty::StyleTable, .. })
    };
    properties.into_iter().filter(|property| !(formats && table(property))).map(|property| match property {
        ModelPropertyDiff::NumberFormat { area, code } => {
            let to = if area.0 == area.1 { String::new() } else { format!(":{}", address(area.1.2, area.1.3)) };
            format!("{}{to} takes the number format {code}", place_of(session, area.0))
        }
        property => property_text(property),
    }).collect()
}

fn property_text(property: ModelPropertyDiff) -> String {
    match property {
        ModelPropertyDiff::DefinedName { before: None, after: Some(name), .. } => format!("The name {} stands for {}", name.name, name.formula),
        ModelPropertyDiff::DefinedName { after: Some(name), .. } => format!("The name {} changes to {}", name.name, name.formula),
        ModelPropertyDiff::WorksheetInserted { name, .. } => format!("The sheet {name} is added"),
        ModelPropertyDiff::WorksheetRenamed { before, after, .. } => format!("The sheet {before} becomes {after}"),
        ModelPropertyDiff::CellFormat { at, .. } => format!("{} takes another format", address(at.2, at.3)),
        _ => "Settings of the workbook change too".into(),
    }
}

fn answer(session: Session, conversation: Conversation, agent: &AgentChat, text: String) {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return;
    }
    let Some(active) = untrack(|| session.active()) else {
        conversation.add(true, text, None);
        return conversation.add(false, "Select a worksheet cell first.", None);
    };
    let selected = match untrack(|| session.selection()).map(|selection| selection.target) {
        Some(SourceRef::Cells { areas, .. }) if areas.len() == 1 => areas[0],
        _ => Area(active, active),
    };
    let sheets: Vec<(Sheet, String)> = untrack(|| session.summary()).into_iter().flat_map(|book| book.sheets)
        .filter(|sheet| sheet.worksheet).map(|sheet| (sheet.sheet, sheet.name)).collect();
    let decide = |fate, words: &str| match conversation.waiting() {
        Some(waiting) => waiting.set(fate),
        None => conversation.add(false, words, None),
    };
    let reading = assistant::read(&text, Place { selected, sheets: &sheets });
    // An agent that is here gets what the person says, except the few words that are about this page.
    if agent.agent.is_some() && matches!(reading, Reading::Offer(_) | Reading::Unread) {
        return session.operate_then(Operation::Say { text }, None, move |result| if let Err(reason) = result {
            conversation.add(false, refusal_text(reason), None);
        });
    }
    conversation.add(true, text, None);
    match reading {
        Reading::Offer(offer) => conversation.add(false, offer.title.clone(), Some(offer)),
        Reading::GoTo(at) => {
            session.select_cell(at);
            conversation.add(false, format!("Went to {}.", address(at.2, at.3)), None);
        }
        Reading::Undo => match session.command("edit.undo") {
            Ok(()) => conversation.add(false, "Undone.", None),
            Err(_) => conversation.add(false, "There is nothing to undo.", None),
        },
        Reading::Accept => decide(Fate::Wanted, "No proposal is waiting."),
        Reading::Reject => decide(Fate::Dismissed, "No proposal is waiting."),
        Reading::Unread => {
            let connect = if agent.door == AgentDoor::Closed { " Connect your agent for anything else." } else { "" };
            let examples = EXAMPLES.join("; ");
            conversation.add(false, format!("No agent is connected, so only plain instructions are read. For example: {examples}.{connect}"), None);
        }
    }
}

fn chat(session: Session, label: String) -> impl IntoView {
    let conversation = Conversation::of(session);
    let draft = RwSignal::new(String::new());
    let agent = crate::agent_mark::following(session);
    Effect::new(move |_| agent.with(|agent| conversation.hear(agent)));
    let say = move |text: String| {
        draft.set(String::new());
        answer(session, conversation, &agent.get_untracked(), text);
    };
    let name = label.clone();
    let microphone = speech::Microphone::new(draft, move |heard| say(assistant::written(&heard)));
    view! {
        <section class="dna-page-card dna-assistant" data-dnacalc="chat" aria-label=name
            data-state=move || if microphone.listening() { "listening" } else { "ready" }>
            <h2>{label}</h2>
            {door(session, agent)}
            <div class="dna-chat-log"><ol role="log" data-dnacalc="chat-log">
                <For each=move || conversation.lines.get() key=|line| line.id
                    children=move |line| view! {
                        <li data-by=if line.person { "person" } else { "assistant" }>
                            <p>{line.text.clone()}</p>
                            {line.proposal.map(|(source, fate)| offered(session, agent, source, fate.into()))}
                        </li>
                    }/>
            </ol></div>
            <form class="dna-chat-entry" on:submit=move |event: leptos::ev::SubmitEvent| {
                event.prevent_default();
                say(draft.get_untracked());
            }>
                <input type="text" data-dnacalc="chat-entry" data-dna-action-field aria-label="Write to the workbook"
                    placeholder="Tell the workbook what to do" autocomplete="off"
                    prop:value=draft on:input=move |event| draft.set(event_target_value(&event))/>
                <button type="submit" data-dnacalc="chat-send">"Send"</button>
                {microphone.button()}
            </form>
        </section>
    }
}

/// A proposal in the conversation until it is decided, and then what became of it.
fn offered(session: Session, agent: Memo<AgentChat>, source: Source, fate: RwSignal<Fate>) -> impl IntoView {
    if let Source::Agent(proposal) = source.clone() {
        // It can also be decided in the proposal review.
        let id = proposal.id.clone();
        Effect::new(move |_| {
            let units = agent.with(|agent| {
                agent.lines.iter().filter_map(|line| line.proposal.as_ref()).find(|proposal| proposal.id == id).map(|proposal| proposal.units.clone())
            });
            let Some(units) = units.filter(|units| units.iter().all(|(_, status)| *status != ProposalStatus::Pending)) else { return };
            let accepted = units.iter().any(|(_, status)| *status == ProposalStatus::Accepted);
            fate.set(if accepted { Fate::Accepted } else { Fate::Dismissed });
        });
        Effect::new(move |_| if fate.get() == Fate::Dismissed && !pending(&proposal).is_empty() {
            let decided = agent.with_untracked(|agent| agent.lines.iter().filter_map(|line| line.proposal.as_ref())
                .any(|own| own.id == proposal.id && pending(own).is_empty()));
            if !decided {
                decide(session, &proposal, false, |_| {});
            }
        });
    }
    let done = Memo::new(move |_| match fate.get() {
        Fate::Open | Fate::Wanted => None,
        Fate::Accepted => Some("Accepted"),
        Fate::Dismissed => Some("Dismissed"),
    });
    move || match done.get() {
        Some(done) => view! { <small>{done}</small> }.into_any(),
        None => proposal(session, source.clone(), fate).into_any(),
    }
}

/// What a person pastes in a terminal, whichever shell it runs. The address is new at each opening, so the entry of the
/// last one goes first; where there is none, that line says so and the next ones still run.
fn claude_code(address: &str) -> String {
    format!(
        "claude mcp remove dnacalc\nclaude mcp add --transport http dnacalc \"{address}\"\n\
         claude \"Work with me in the workbook I have open in DNA Calc. Look at it, then wait for my messages in its chat.\""
    )
}

/// Text to take along: selected when it gets the focus, and copied by its button.
fn to_copy(name: &'static str, label: &'static str, text: String, rows: u32) -> impl IntoView {
    let copied = RwSignal::new(false);
    let taken = text.clone();
    view! {
        <textarea readonly=true rows=rows data-dnacalc=name aria-label=label prop:value=text
            on:focus=move |event| { let field: web_sys::HtmlTextAreaElement = event_target(&event); field.select(); }></textarea>
        <button type="button" data-copies=name on:click=move |_| {
            let written = Closure::once(move |_: JsValue| copied.set(true));
            let refused = Closure::once(move |_: JsValue| copied.set(false));
            let _ = window().navigator().clipboard().write_text(&taken).then2(&written, &refused);
            written.forget();
            refused.forget();
        }>{move || if copied.get() { "Copied" } else { "Copy" }}</button>
    }
}

/// What a person gives their agent program to find this workbook, until it is there.
pub(crate) fn ways_in(agent: Memo<AgentChat>) -> impl IntoView {
    let waiting = Memo::new(move |_| agent.with(|agent| match &agent.door {
        AgentDoor::Open { address } if agent.agent.is_none() => Some(address.clone()),
        _ => None,
    }));
    move || waiting.get().map(|address| view! {
        <div class="dna-agent-door">
            <small>"An agent program that has "<code>"dnacalc mcp"</code>" among its servers finds this workbook by itself. Otherwise:"</small>
            <details data-dnacalc="agent-by-lines"><summary>"Start Claude Code with it"</summary>
                <small>"Paste this in a terminal:"</small>
                {to_copy("agent-command", "Lines that connect Claude Code", claude_code(&address), 3)}
            </details>
            <details data-dnacalc="agent-by-address"><summary>"Use an address"</summary>
                <small>"Add this to your agent program as an MCP server over HTTP:"</small>
                {to_copy("agent-address", "Address for your agent", address, 1)}
            </details>
        </div>
    })
}

/// Lets the person's own agent in to this workbook, and says whether it is there.
fn door(session: Session, agent: Memo<AgentChat>) -> impl IntoView {
    let admit = move |admit: bool| session.operate(Operation::AdmitAgent { admit }, None);
    // Only what kind of door it is, so that an open list of sheets stays open while the agent works.
    let open = Memo::new(move |_| agent.with(|agent| match agent.door {
        AgentDoor::Unavailable => None,
        AgentDoor::Closed => Some(false),
        AgentDoor::Open { .. } => Some(true),
    }));
    let presence = move || agent.with(|agent| match &agent.agent {
        None => "Waiting for your agent.".to_owned(),
        Some(name) if agent.listening => format!("{name} is connected and listening."),
        Some(name) => format!("{name} is connected. It is working, or has stopped listening."),
    });
    view! {
        <div class="dna-agent-door" data-dnacalc="agent-door">
            {move || match open.get() {
                None => view! {
                    <small>"Your own agent can join in the Windows app, or when DNA Calc runs on your computer with "<code>"dnacalc serve"</code>"."</small>
                }.into_any(),
                Some(false) => view! {
                    <button type="button" data-dnacalc="agent-connect" on:click=move |_| admit(true)>"Connect your agent"</button>
                    <small>"It can propose changes, and you accept each one. It reads only what you allow."</small>
                }.into_any(),
                Some(true) => view! {
                    <p role="status" data-dnacalc="agent-presence">{presence}</p>
                    {ways_in(agent)}
                    <details><summary>"What it may read"</summary>{crate::agent_mark::rules(session, agent)}</details>
                    <button type="button" data-dnacalc="agent-disconnect" on:click=move |_| admit(false)>"Disconnect"</button>
                }.into_any(),
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: plain text, the same on every target.
    #[test]
    fn dc_uzzx8__the_lines_for_claude_code_hold_no_quote_a_shell_reads_its_own_way() {
        let lines = claude_code("http://127.0.0.1:8123/agent/abc");
        assert_eq!(lines.lines().count(), 3);
        assert!(lines.contains("dnacalc \"http://127.0.0.1:8123/agent/abc\"\n"), "{lines}");
        assert!(!lines.contains(['$', '`', '\'', '!', '%', '\\']), "{lines}");
    }

    /// Native-only: it reads how a reactive owner ends its signals, which is the same on every target.
    #[test]
    fn dc_y8ynd__a_decision_outlives_the_run_that_heard_the_proposal() {
        let owner = Owner::new();
        let conversation = owner.with(Conversation::default);
        let line = calc_skin::ChatLine {
            number: 1, agent: Some("stand-in".into()), text: "Three items".into(),
            proposal: Some(ChatProposal { id: calc_skin::ProposalId("chat-1".into()), units: Vec::new() }),
        };
        let run = owner.child();
        run.with(|| conversation.hear(&AgentChat { lines: vec![line], ..AgentChat::default() }));
        let fate = conversation.waiting().unwrap();
        // The effect that heard it runs again when the agent goes on listening.
        run.cleanup();
        fate.set(Fate::Accepted);
        assert!(conversation.waiting().is_none());
        assert_eq!(RwSignal::from(fate).get_untracked(), Fate::Accepted);
    }
}
