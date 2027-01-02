use calc_skin::query::AddinsOf;
use calc_skin::{
    AddinCommand, AddinList, AddinState, FileMacros, MacroReview, MacroRun, MacroSecurity, Operation, Refusal, WorkbookId,
};
use dna_kit::dialogs::held_macro::REACHES;
use dna_kit::dialogs::macro_security::OPEN as SECURITY;
use dna_kit::{Invocation, Session};
use dna_skin_runtime::client::refusal_text;
use leptos::prelude::*;

pub(super) use dna_kit::page::REVIEW_MACRO as COMMAND;

#[derive(Clone, Copy)]
pub(super) struct MacroCard {
    workbook: RwSignal<Option<WorkbookId>>,
    procedure: RwSignal<String>,
    review: RwSignal<Option<MacroReview>>,
    /// The macros of the workbook that the last review listed.
    macros: RwSignal<Vec<String>>,
    report: RwSignal<Option<MacroRun>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    /// The workbook whose bar the person closed without a choice.
    /// The workbook whose bar the person closed, and whether it told of held formulas.
    hidden: RwSignal<Option<(WorkbookId, bool)>>,
    field: NodeRef<leptos::html::Input>,
}

/// What runs the command `name`, in any case, of a loaded add-in.
fn command_of_addin(list: &AddinList, name: &str) -> Option<AddinCommand> {
    list.addins.iter().filter(|addin| addin.state == AddinState::Loaded).find_map(|addin| {
        let command = addin.features.commands.iter().find(|known| known.eq_ignore_ascii_case(name))?;
        Some(AddinCommand::Run { id: addin.id.clone(), command: command.clone() })
    })
}

impl MacroCard {
    pub(super) fn install(session: Session) -> Self {
        let card = Self {
            workbook: RwSignal::new(None),
            procedure: RwSignal::new(String::new()),
            review: RwSignal::new(None),
            macros: RwSignal::new(Vec::new()),
            report: RwSignal::new(None),
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            hidden: RwSignal::new(None),
            field: NodeRef::new(),
        };
        session.register(
            super::spec(COMMAND, "Run macro…", "!editing")
                .args(dna_kit::commands::Args::Schema(serde_json::json!({ "type": ["null", "string"] }))),
            move |invocation| {
                let procedure: Option<String> = serde_json::from_value(invocation.args.clone())
                    .map_err(|_| "Enter a procedure as Module.Procedure.")?;
                let workbook = session.stamp().ok_or("Open a workbook first.")?.workbook;
                if !card.busy.get_untracked() {
                    card.workbook.set(Some(workbook));
                    card.procedure.set(procedure.clone().unwrap_or_default());
                    card.ask(session, procedure);
                }
                Ok(())
            },
        );
        card
    }

    /// Starts the macros of the open workbook at Guarded, and remembers that for its file.
    fn run_guarded(self, session: Session, workbook: WorkbookId) {
        if self.busy.get_untracked() || session.mode().editing() {
            return;
        }
        self.busy.set(true);
        dna_kit::dialogs::held_macro::run_guarded(session, workbook, move |_| self.busy.set(false));
    }

    fn choose_level(self, session: Session, mode: MacroSecurity) {
        if !self.is_open(session) || self.busy.get_untracked() || session.mode().editing() {
            return;
        }
        self.busy.set(true);
        let procedure = self
            .review
            .get_untracked()
            .and_then(|review| review.procedure);
        session.set_macro_security(mode, move |result| {
            self.busy.set(false);
            match result {
                Ok(_) if self.is_open(session) => self.ask(session, procedure),
                Err(error) => self.error.set(Some(refusal_text(error))),
                _ => {}
            }
        });
    }

    fn confirm(self, session: Session) {
        if !self.is_open(session) || self.busy.get_untracked() || session.mode().editing() {
            return;
        }
        let Some(mut review) = self.review.get_untracked() else {
            return;
        };
        if review.procedure.as_deref() != Some(self.procedure.get_untracked().trim()) {
            self.error
                .set(Some("Review the edited procedure first.".into()));
            return;
        }
        let Some(approval) = review.approval.take() else {
            return;
        };
        // The Run button goes with its approval. What the macro shows gives the keys back to the field.
        if let Some(field) = self.field.get_untracked() {
            let _ = field.focus();
        }
        self.review.set(Some(review));
        self.busy.set(true);
        session.run_macro(approval, move |result| {
            self.busy.set(false);
            // The macro can have shown something that took the keys and is gone.
            if let Some(field) = self.field.get_untracked()
                && leptos::prelude::document().active_element().is_none_or(|focused| focused.tag_name() == "BODY")
            {
                let _ = field.focus();
            }
            match result {
                Ok(run) => self.report.set(Some(run)),
                Err(error) => self.error.set(Some(refusal_text(error))),
            }
        });
    }

    /// Reviews the macro whose name stands in the field.
    fn review_named(self, session: Session) {
        let procedure = self.procedure.get_untracked().trim().to_owned();
        if !procedure.is_empty() {
            let _ = session.run(&Invocation { command: COMMAND.into(), args: procedure.into() });
        }
    }

    fn is_open(self, session: Session) -> bool {
        self.workbook.get_untracked().is_some_and(|workbook| {
            session
                .stamp()
                .is_some_and(|stamp| stamp.workbook == workbook)
        })
    }

    pub(super) fn close(self) -> bool {
        self.workbook.try_update(Option::take).flatten().is_some()
    }

    fn ask(self, session: Session, procedure: Option<String>) {
        self.review.set(None);
        self.report.set(None);
        self.error.set(None);
        self.busy.set(true);
        session.review_macro(procedure.clone(), move |result| {
            let show = move |result: Result<MacroReview, Refusal>| {
                self.busy.set(false);
                match result {
                    Ok(review) => {
                        if self.macros.with_untracked(|macros| *macros != review.macros) {
                            self.macros.set(review.macros.clone());
                        }
                        // A name without its module has one now.
                        if let Some(procedure) = review.procedure.as_ref().filter(|_| self.procedure.with_untracked(|typed| !typed.contains('.'))) {
                            self.procedure.set(procedure.clone());
                        }
                        self.review.set(Some(review));
                    }
                    Err(error) => self.error.set(Some(refusal_text(error))),
                }
            };
            let of_workbook = result.as_ref().is_ok_and(|review| review.module_source.is_some());
            let Some(name) = procedure.filter(|_| !of_workbook) else { return show(result) };
            // No macro of the workbook. Excel runs an add-in's command by its name here too.
            session.ask_once(AddinsOf {}, move |list| {
                let found = list.ok().and_then(|list| command_of_addin(&list.body, &name));
                let Some(run) = found else { return show(result) };
                session.operate_then(Operation::Addin(run), None, move |ran| {
                    self.busy.set(false);
                    match ran {
                        Ok(_) => drop(self.close()),
                        Err(why) => self.error.set(Some(refusal_text(why))),
                    }
                });
            });
        });
    }

    /// What is said about the macros of the open workbook, above its sheet.
    pub(super) fn message_bar(self, session: Session) -> impl IntoView {
        move || {
            let file = session.summary()?.file_macros?;
            let workbook = session.stamp()?.workbook;
            if !file.held_formulas.is_empty() && self.hidden.get() != Some((workbook, true)) {
                return Some(self.held_bar(session, workbook, &file).into_any());
            }
            Some(if file.levels.is_empty() {
                self.page_bar(session, file).into_any()
            } else {
                self.file_bar(session, workbook, file)?.into_any()
            })
        }
    }

    /// A Guarded macro changed this workbook, whose formulas may reach outside it. The person decides about what is new.
    fn held_bar(self, session: Session, workbook: WorkbookId, file: &FileMacros) -> impl IntoView + use<> {
        let level = file.policy.own();
        let more = file.held_formulas.len().saturating_sub(3);
        let asked = file.held_formulas.iter().take(3).map(String::as_str).collect::<Vec<_>>().join(", ");
        let asked = if more > 0 { format!("{asked} and {more} more") } else { asked };
        let idle = move || !self.busy.get() && !session.mode().editing();
        view! {
            <section class="dna-macro-bar" data-dnacalc="held-formulas-bar" aria-label="Formulas held back">
                {shield()}
                <p role="status"><strong>"Some formulas are held back."</strong>
                    " A Guarded macro or add-in changed this workbook, so its formulas reach nothing new until you allow it: "{asked}"."
                </p>
                <span class="dna-macro-bar-choices">
                    <button type="button" data-dnacalc="allow-formulas" disabled=move || !idle()
                        on:click=move |_| {
                            self.busy.set(true);
                            let allow = Operation::SetWorkbookMacros { workbook, level, unblock: true };
                            session.operate_then(allow, None, move |_| self.busy.set(false));
                        }>"Allow"</button>
                    <button type="button" class="dna-macro-hide" aria-label="Close" title="Close. The formulas stay held back."
                        on:click=move |_| self.hidden.set(Some((workbook, true)))>"×"</button>
                </span>
            </section>
        }
    }

    /// Asks about a file whose macros do not run because nobody has decided about them, or says why they could not
    /// start. A decision ends it: the status strip says the level from then on, and opens the same dialog.
    fn file_bar(self, session: Session, workbook: WorkbookId, file: FileMacros) -> Option<impl IntoView + use<>> {
        if self.hidden.get().is_some_and(|(hidden, _)| hidden == workbook) {
            return None;
        }
        let undecided = file.undecided();
        // A web page never learns where a file came from, and never goes above Guarded.
        let page = !file.levels.contains(&MacroSecurity::Unguarded);
        let from = file.blocked.as_deref().map(|why| format!("{}. ", why.trim_end_matches('.')));
        let (about, says) = if let Some(why) = &file.error {
            // Macros that run on opening come after the start: when one of them stops, the others still work.
            (if file.enabled { "A macro that runs by itself stopped." } else { "The macros could not start." }, without_ticket(why))
        } else if !undecided {
            return None;
        } else if file.formulas_only {
            ("Some formulas are held back.", format!(
                "{}Formulas that reach outside this workbook wait until you make it Unguarded.", from.unwrap_or_default(),
            ))
        } else if let Some(level) = file.changed {
            ("Macros are off again.", format!(
                "You chose {} for this file, and another program has changed it since.", level.label(),
            ))
        } else if page && file.policy.level() == MacroSecurity::Guarded {
            ("Macros wait.", format!("You can read and run one at a time, or start all of them. {REACHES}"))
        } else if page {
            ("Macros are off.", format!("A web page cannot tell where a file came from. {REACHES}"))
        } else {
            ("Macros are off.", format!(
                "{}Guarded lets them work on this workbook and reach nothing else.", from.unwrap_or_default(),
            ))
        };
        let guarded = file.offers_guarded();
        let starting = move || dna_kit::dialogs::held_macro::starting(session);
        let idle = move || !self.busy.get() && !starting() && !session.mode().editing();
        Some(view! {
            <section class="dna-macro-bar" data-dnacalc="macro-bar" aria-label="Workbook macros">
                {shield()}
                <p role="status"><strong>{about}</strong>" "{says}" "
                    <a href=calc_skin::site::SitePage::MacrosGuide.url() target="_blank" rel="noopener">"What is this?"</a>
                </p>
                <span class="dna-macro-bar-choices">
                    {guarded.then(|| view! {
                        <button type="button" class="dna-macro-main" data-dnacalc="run-guarded" disabled=move || !idle()
                            on:click=move |_| self.run_guarded(session, workbook)>
                            {move || if starting() { "Starting…" } else { "Run Guarded" }}</button>
                    })}
                    <button type="button" data-command=SECURITY disabled=move || !idle()
                        on:click=move |_| { let _ = session.command(SECURITY); }>
                        {if guarded { "More choices…" } else { "Macro security…" }}</button>
                    <button type="button" class="dna-macro-hide" aria-label="Close" title="Close. The macros stay as they are."
                        data-dnacalc="macro-bar-close" on:click=move |_| self.hidden.set(Some((workbook, false)))>"×"</button>
                </span>
            </section>
        })
    }

    /// The bar of a program that takes no choice for this workbook: one level holds for the whole run, or a page has a
    /// file that is known to be from the internet or the network.
    fn page_bar(self, session: Session, file: FileMacros) -> impl IntoView + use<> {
        let policy = file.policy;
        let status = if file.enabled { "Macros enabled for this workbook." } else { "Macros disabled for this workbook." };
        // The person can still read the macros, and where the level lets them, run one at a time.
        let review = !file.enabled && (policy.pinned().is_none() || policy.level() != MacroSecurity::Off);
        view! {
            <section class="dna-macro-bar" data-dnacalc="macro-bar" aria-label="Workbook macros">
                {shield()}
                <p role="status">
                    <strong>{status}</strong>" "
                    {file.blocked.map(|why| view! { <span>{why}" "</span> })}
                    {file.error.map(|why| view! { <span role="alert">{why}" "</span> })}
                    <span class="dna-macro-level">{policy.summary()}</span>
                </p>
                <span class="dna-macro-bar-choices">
                    {review.then(|| view! {
                        <button type="button" data-dnacalc="review-file-macro"
                            disabled=move || self.busy.get() || session.mode().editing()
                            on:click=move |_| {
                                let _ = session.run(&Invocation { command: COMMAND.into(), args: Default::default() });
                            }>"Review a macro…"</button>
                    })}
                </span>
            </section>
        }
    }

    /// The panel that reviews and runs one macro.
    pub(super) fn mount(self, session: Session) -> impl IntoView {
        let active = move || {
            self.workbook.get().is_some_and(|workbook| {
                session
                    .stamp()
                    .is_some_and(|stamp| stamp.workbook == workbook)
            })
        };
        // The panel opens to be typed in.
        Effect::new(move |_| if let Some(field) = self.field.get() {
            let _ = field.focus();
        });
        view! {
            <Show when=active>
                <section class="dna-macro-card" aria-label="Macro review" data-dnacalc="macro-card">
                    <header>
                        <h2>"Run a macro"</h2>
                        <button type="button" class="dna-macro-hide" aria-label="Close" title="Close"
                            on:click=move |_| { self.close(); }>"×"</button>
                    </header>
                    <form on:submit=move |event: leptos::ev::SubmitEvent| {
                        event.prevent_default();
                        self.review_named(session);
                    }>
                        <label>
                            "Name of the macro"
                            <input type="text" node_ref=self.field placeholder="Module1.Report" data-dna-action-field=""
                                prop:value=move || self.procedure.get()
                                on:input=move |event| self.procedure.set(event_target_value(&event))/>
                        </label>
                        <button type="submit" disabled=move || self.busy.get()>"Review"</button>
                    </form>
                    {move || Some(self.macros.get()).filter(|macros| !macros.is_empty()).map(|macros| {
                    let rows = macros.len().clamp(2, 7).to_string();
                    view! {
                        // As in Excel's Macro box, a click or an arrow chooses one, and a double click or Enter goes on.
                        <select class="dna-macro-list" aria-label="Macros in this workbook" size=rows
                            data-dnacalc="macro-list" data-dna-action-field=""
                            on:change=move |event| self.procedure.set(event_target_value(&event))
                            on:dblclick=move |_| self.review_named(session)
                            on:keydown=move |event| if event.key() == "Enter" {
                                event.prevent_default();
                                self.review_named(session);
                            }>
                            {macros.into_iter().map(|name| {
                                let own = name.clone();
                                view! { <option value=name.clone() selected=move || self.procedure.get() == own>{name.clone()}</option> }
                            }).collect_view()}
                        </select>
                    }})}
                    {move || self.review.get().map(|review| {
                        let level = review.policy.default_level();
                        // Where Unguarded is offered, or a level is set for the whole run or for this workbook, the dialog
                        // has the choices.
                        let here = !review.available_modes.contains(&MacroSecurity::Unguarded) && review.policy.pinned().is_none()
                            && review.policy.own().is_none();
                        let levels = MacroSecurity::ALL.into_iter().filter(|_| here).map(|mode| {
                            let available = review.available_modes.contains(&mode);
                            view! {
                                <button type="button" aria-pressed=(mode == level).to_string() title=mode.meaning()
                                    disabled=move || !available || self.busy.get() || session.mode().editing()
                                    on:click=move |_| self.choose_level(session, mode)>{mode.label()}</button>
                            }
                        }).collect_view();
                        let reach = review.reach.into_iter().map(|line| view! { <li>{line}</li> }).collect_view();
                        view! {
                            {if here {
                                view! {
                                    <div role="group" class="dna-macro-levels" aria-label="Macro security" data-dnacalc="macro-levels">{levels}</div>
                                    <p class="dna-macro-note" data-dnacalc="macro-level-meaning">{level.meaning()}" "
                                        <a href=calc_skin::site::SitePage::MacrosGuide.url() target="_blank" rel="noopener">"About macro security"</a>
                                    </p>
                                }.into_any()
                            } else {
                                view! {
                                    <p class="dna-macro-note" data-dnacalc="macro-level-meaning">
                                        "Macro security: "<strong>{review.mode.label()}</strong>". "{review.mode.meaning()}" "
                                        <button type="button" class="dna-macro-link" data-command=SECURITY on:click=move |_| {
                                            // What was reviewed at one level is reviewed again at another.
                                            self.close();
                                            let _ = session.command(SECURITY);
                                        }>"Change…"</button>
                                    </p>
                                }.into_any()
                            }}
                            {review.procedure.map(|procedure| view! {
                                <h3>{format!("{procedure} at {}", review.mode.label())}</h3>
                                {review.blocked.map(|reason| view! { <p role="status">{reason}</p> })}
                                <h3>"What it may reach"</h3>
                                <ul>{reach}</ul>
                                {(!review.grants.is_empty()).then(|| view! {
                                    <p>{format!("It was given: {}", review.grants.join(", "))}</p>
                                })}
                                {review.module_source.map(|source| view! {
                                    <details open><summary>"Its code"</summary><pre>{source}</pre></details>
                                })}
                                {review.approval.map(|_| view! {
                                    <button type="button" class="dna-macro-main" data-dnacalc="macro-confirm"
                                        disabled=move || self.busy.get() || session.mode().editing()
                                        on:click=move |_| self.confirm(session)>"Run once"</button>
                                })}
                            })}
                        }
                    })}
                    {move || self.error.get().map(|text| view! { <p role="alert">{text}</p> })}
                    {move || self.report.get().map(|report| {
                        let denials = report.denials.into_iter().map(|denial| view! {
                            <li>{format!("Blocked {} · {}", denial.capability, denial.subject)}</li>
                        }).collect_view();
                        let missing = dna_kit::report::says(&report.missing).map(|says| {
                            let about = dna_kit::report::About {
                                missing: report.missing.clone(),
                                met_in: "a macro",
                                level: session.summary().and_then(|summary| summary.file_macros).map(|file| file.policy.level().label()),
                            };
                            view! {
                                <p data-dnacalc="macro-missing">{says}" "
                                    {dna_kit::report::ADDRESS.map(|_| view! {
                                        <button type="button" data-dnacalc="macro-report" on:click=move |_| {
                                            if let Err(why) = dna_kit::dialogs::report::open(session, about.clone()) {
                                                session.say(why);
                                            }
                                        }>"Tell us about this…"</button>
                                    })}
                                </p>
                            }
                        });
                        // The sentence about what is missing says more than the refusal does.
                        let ended = match report.error {
                            Some(calc_skin::Refusal::NotModelled { .. }) if missing.is_some() => format!("Ran {}", report.procedure),
                            Some(error) => refusal_text(error),
                            None => format!("Finished {}", report.procedure),
                        };
                        view! {
                            <p role="status">{ended}</p>
                            {missing}
                            {report.explanation.map(|why| view! {
                                <p data-dnacalc="macro-explanation">{format!("Last failed outside object · {why}")}</p>
                            })}
                            <ul>{denials}</ul>
                        }
                    })}
                </section>
            </Show>
        }
    }
}

fn shield() -> impl IntoView {
    view! {
        <svg class="dna-macro-shield" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <path d="M8 1.2 13.8 3v4.6c0 3.5-2.3 5.9-5.8 7.2-3.5-1.3-5.8-3.7-5.8-7.2V3z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>
            <path d="M8 4.6v4M8 10.4v1.2" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
        </svg>
    }
}

/// Says that a macro is stopped in the person's code editor: the workbook waits for it.
pub(super) fn stop_bar(session: Session) -> impl IntoView {
    move || dna_kit::macro_editor::stopped(session).then(|| view! {
        <section class="dna-macro-bar" data-dnacalc="macro-stopped" aria-label="Stopped macro">
            <p role="status"><strong>"A macro is stopped in your code editor."</strong>" Go on or end it there."</p>
        </section>
    })
}

/// The text without the number of our own ticket that some messages of the macro runtime carry, `(…, dc-hsa5.12)`.
fn without_ticket(why: &str) -> String {
    let mut text = why.to_owned();
    for lead in [", dc-", " (dc-"] {
        while let Some(from) = text.find(lead) {
            let rest = &text[from + lead.len()..];
            let mut to = from + lead.len() + rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.')).unwrap_or(rest.len());
            if lead.ends_with("(dc-") && text[to..].starts_with(')') {
                to += 1;
            }
            text.replace_range(from..to, "");
        }
    }
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_message_is_shown_without_the_number_of_our_ticket() {
        let shown = super::without_ticket("VBA Open event failed (1004: Workbook.Save: no file [VBAProject], dc-hsa5.12)");
        assert_eq!(shown, "VBA Open event failed (1004: Workbook.Save: no file [VBAProject])");
        assert_eq!(super::without_ticket("document project (dc-hsa5.12): no"), "document project: no");
        assert_eq!(super::without_ticket("a plain reason"), "a plain reason");
    }
}
