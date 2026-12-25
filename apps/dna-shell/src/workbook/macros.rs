use calc_skin::{FileMacros, MacroReview, MacroRun, MacroSecurity, Operation, WorkbookId};
use dna_kit::{Invocation, Session};
use dna_skin_runtime::client::refusal_text;
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};

pub(super) use dna_kit::page::REVIEW_MACRO as COMMAND;

#[derive(Clone, Copy)]
pub(super) struct MacroCard {
    workbook: RwSignal<Option<WorkbookId>>,
    procedure: RwSignal<String>,
    review: RwSignal<Option<MacroReview>>,
    report: RwSignal<Option<MacroRun>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    /// The workbook the person wants Unguarded, whose file came from the internet or the network: they are asked once more.
    unblock: RwSignal<Option<WorkbookId>>,
    /// The person wants to make Unguarded the default, and reads what that means first.
    warns: RwSignal<bool>,
    /// "Cancel" of that warning.
    keeps: NodeRef<leptos::html::Button>,
    field: NodeRef<leptos::html::Input>,
}

impl MacroCard {
    pub(super) fn install(session: Session) -> Self {
        let card = Self {
            workbook: RwSignal::new(None),
            procedure: RwSignal::new(String::new()),
            review: RwSignal::new(None),
            report: RwSignal::new(None),
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            unblock: RwSignal::new(None),
            warns: RwSignal::new(false),
            keeps: NodeRef::new(),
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

    /// The person's level for the open workbook alone, or `None` for the default.
    fn choose_for_workbook(self, session: Session, level: Option<MacroSecurity>, unblock: bool) {
        let Some(workbook) = session.stamp().map(|stamp| stamp.workbook) else { return };
        if self.busy.get_untracked() || session.mode().editing() {
            return;
        }
        self.unblock.set(None);
        self.busy.set(true);
        session.operate_then(Operation::SetWorkbookMacros { workbook, level, unblock }, None, move |result| {
            self.busy.set(false);
            match result {
                Err(why) => session.refuse(why),
                Ok(_) if self.is_open(session) => {
                    self.ask(session, self.review.get_untracked().and_then(|review| review.procedure));
                }
                Ok(_) => {}
            }
        });
    }

    /// The buttons of the levels for the open workbook, in the bar and in the panel.
    fn workbook_levels(self, session: Session, file: &FileMacros) -> impl IntoView + use<> {
        let level = file.policy.level();
        let blocked = file.blocked.is_some();
        let buttons = file.levels.iter().map(|&choice| view! {
            <button type="button" aria-pressed=(choice == level).to_string() title=choice.meaning()
                disabled=move || self.busy.get() || session.mode().editing()
                on:click=move |_| if blocked && choice == MacroSecurity::Unguarded && choice != level {
                    self.unblock.set(session.stamp().map(|stamp| stamp.workbook));
                } else {
                    self.choose_for_workbook(session, Some(choice), false);
                }>{choice.label()}</button>
        }).collect_view();
        view! {
            <span role="group" aria-label="Macro security of this workbook" data-dnacalc="workbook-macros">{buttons}</span>
            {file.policy.own().is_some().then(|| view! {
                <button type="button" data-dnacalc="workbook-macros-default"
                    disabled=move || self.busy.get() || session.mode().editing()
                    on:click=move |_| self.choose_for_workbook(session, None, false)>"Use the default"</button>
            })}
        }
    }

    fn choose_level(self, session: Session, mode: MacroSecurity) {
        if !self.is_open(session) || self.busy.get_untracked() || session.mode().editing() {
            return;
        }
        self.warns.set(false);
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
        self.review.set(Some(review));
        self.busy.set(true);
        session.run_macro(approval, move |result| {
            self.busy.set(false);
            // The Run button went away with its approval, and a message of the macro took the focus from it.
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

    fn is_open(self, session: Session) -> bool {
        self.workbook.get_untracked().is_some_and(|workbook| {
            session
                .stamp()
                .is_some_and(|stamp| stamp.workbook == workbook)
        })
    }

    pub(super) fn close(self) -> bool {
        self.warns.set(false);
        self.workbook.try_update(Option::take).flatten().is_some()
    }

    fn ask(self, session: Session, procedure: Option<String>) {
        self.warns.set(false);
        self.review.set(None);
        self.report.set(None);
        self.error.set(None);
        self.busy.set(true);
        session.review_macro(procedure, move |result| {
            self.busy.set(false);
            match result {
                Ok(review) => self.review.set(Some(review)),
                Err(error) => self.error.set(Some(refusal_text(error))),
            }
        });
    }

    fn message_bar(self, session: Session) -> impl IntoView {
        move || {
            let file = session.summary()?.file_macros?;
            let workbook = session.stamp()?.workbook;
            let own_levels = !file.levels.is_empty();
            let policy = file.policy;
            let enable = !own_levels && !file.enabled && policy.level() == MacroSecurity::Off
                && policy.pinned().is_none() && file.blocked.is_none();
            let status = if file.formulas_only {
                "It has no macros."
            } else if file.enabled {
                "Macros enabled for this workbook."
            } else {
                "Macros disabled for this workbook."
            };
            let level = if !own_levels {
                policy.summary()
            } else if policy.own().is_some() {
                format!("Macro security of this workbook: {}", policy.level().label())
            } else if policy.held() {
                format!("Macro security of this workbook: {}, until you choose", policy.level().label())
            } else {
                format!("Macro security of this workbook: {}, the default", policy.level().label())
            };
            let blocked = file.blocked.clone().map(|why| why.trim_end_matches('.').to_owned());
            // What the bar cannot enable for the whole file, the person can still review and run one at a time.
            let review = !own_levels && !file.enabled && !enable
                && (file.policy.pinned().is_none() || file.policy.level() != MacroSecurity::Off);
            Some(view! {
                <section class="dna-book-review" data-dnacalc="macro-bar" aria-label="Workbook macros">
                    <span role="status">{level}" · "{status}</span>
                    {file.blocked.clone().map(|why| view! { <span>{why}</span> })}
                    {file.changed.map(|level| view! {
                        <span data-dnacalc="macro-file-changed">{format!(
                            "You chose {} for this file, and something other than DNA Calc has changed it since. Choose again if you still trust it.",
                            level.label(),
                        )}</span>
                    })}
                    {own_levels.then(|| self.workbook_levels(session, &file))}
                    {own_levels.then(|| view! {
                        <span>{match policy.level() {
                            MacroSecurity::Unguarded if file.formulas_only => "Its formulas can reach everything you can reach on this computer.",
                            _ if file.formulas_only => "Its formulas cannot reach outside the workbook. Unguarded lets them.",
                            MacroSecurity::Unguarded => "Its macros can do anything you can do on this computer.",
                            MacroSecurity::Guarded => "Its macros can change this workbook, but not reach your files or other programs.",
                            MacroSecurity::Off => "Guarded lets macros change this workbook, but not reach your files or other programs. Unguarded lets them \
                                do anything you can do on this computer, so choose it only for code you trust.",
                        }}</span>
                        <a href=calc_skin::site::SitePage::MacrosGuide.url() target="_blank" rel="noopener">"About macro security"</a>
                    })}
                    <Show when=move || self.unblock.get() == Some(workbook)>
                        <span role="alert" data-dnacalc="unblock-macros">
                            {blocked.clone()}". Unguarded lets its macros and formulas do anything you can do on this computer. \
                            Choose it only if you trust where the file came from. "
                            <button type="button" data-dnacalc="unblock-macros-yes" disabled=move || self.busy.get() || session.mode().editing()
                                on:click=move |_| self.choose_for_workbook(session, Some(MacroSecurity::Unguarded), true)>"Make it Unguarded"</button>
                            " "
                            <button type="button" on:click=move |_| self.unblock.set(None)>"Cancel"</button>
                        </span>
                    </Show>
                    {file.error.clone().map(|why| view! { <span role="alert">{why}</span> })}
                    {review.then(|| view! {
                        <button type="button" data-dnacalc="review-file-macro"
                            disabled=move || self.busy.get() || session.mode().editing()
                            on:click=move |_| {
                                let _ = session.run(&Invocation { command: COMMAND.into(), args: Default::default() });
                            }>"Review a macro…"</button>
                    })}
                    {enable.then(|| view! {
                        <button type="button" data-dnacalc="enable-file-macros"
                            disabled=move || self.busy.get() || session.mode().editing()
                            on:click=move |_| {
                                if self.busy.get_untracked() { return; }
                                self.close();
                                self.busy.set(true);
                                session.operate_then(Operation::EnableFileMacros { workbook }, None, move |result| {
                                    self.busy.set(false);
                                    if let Err(why) = result { session.refuse(why); }
                                });
                            }>"Enable macros for this file"</button>
                        <span>"Only enable code you trust. It can change this workbook, but not reach your files or other programs."</span>
                    })}
                    {file.windows_compatibility.map(|on| view! {
                        <label title="For macros written for Windows. They find drives such as C: and stand-ins for some of Windows' own functions. Without it macros use this computer's own paths. It gives macros no extra rights.">
                            <input type="checkbox" data-dnacalc="windows-compatibility" prop:checked=on
                                disabled=move || self.busy.get() || session.mode().editing()
                                on:change=move |event| {
                                    let on = event_target_checked(&event);
                                    self.busy.set(true);
                                    session.operate_then(Operation::SetWindowsCompatibility { workbook, on }, None, move |result| {
                                        self.busy.set(false);
                                        if let Err(why) = result {
                                            session.refuse(why);
                                            if let Some(input) = event.target().and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                input.set_checked(!on);
                                            }
                                        }
                                    });
                                }/>
                            "Windows compatibility"
                        </label>
                        <a href=format!("{}#windows-compatibility", calc_skin::site::SitePage::MacrosGuide.url())
                            target="_blank" rel="noopener">"What it does"</a>
                    })}
                </section>
            })
        }
    }

    pub(super) fn mount(self, session: Session) -> impl IntoView {
        let active = move || {
            self.workbook.get().is_some_and(|workbook| {
                session
                    .stamp()
                    .is_some_and(|stamp| stamp.workbook == workbook)
            })
        };
        view! {
            {self.message_bar(session)}
            <Show when=active>
                <section class="dna-book-review" aria-label="Macro review" data-dnacalc="macro-card">
                    <form on:submit=move |event: leptos::ev::SubmitEvent| {
                        event.prevent_default();
                        let procedure = self.procedure.get_untracked().trim().to_owned();
                        if !procedure.is_empty() {
                            let _ = session.run(&Invocation {
                                command: COMMAND.into(),
                                args: procedure.into(),
                            });
                        }
                    }>
                        <label>
                            "Procedure"
                            <input type="text" node_ref=self.field placeholder="Module.Procedure" data-dna-action-field=""
                                prop:value=move || self.procedure.get()
                                on:input=move |event| self.procedure.set(event_target_value(&event))/>
                        </label>
                        <button type="submit" disabled=move || self.busy.get()>"Review"</button>
                        <button type="button" on:click=move |_| { self.close(); }>"Close"</button>
                    </form>
                    {move || self.review.get().map(|review| {
                        let default = review.policy.default_level();
                        // Where a workbook has a level of its own, the other levels are the default's.
                        let file = session.summary().and_then(|summary| summary.file_macros).filter(|file| !file.levels.is_empty());
                        let apart = review.available_modes.contains(&MacroSecurity::Unguarded);
                        let levels = MacroSecurity::ALL.into_iter().map(|mode| {
                            let available = review.available_modes.contains(&mode);
                            view! {
                                <button type="button" aria-pressed=(mode == default).to_string()
                                    disabled=move || !available || self.busy.get() || session.mode().editing()
                                    on:click=move |_| if mode == MacroSecurity::Unguarded && default != mode {
                                        self.warns.set(true);
                                        // The panel is low: bring the whole warning into view, down to its buttons.
                                        request_animation_frame(move || if let Some(cancel) = self.keeps.get_untracked() {
                                            cancel.scroll_into_view_with_bool(false);
                                        });
                                    } else {
                                        self.choose_level(session, mode);
                                    }>{mode.label()}</button>
                            }
                        }).collect_view();
                        let reach = review.reach.into_iter().map(|line| view! { <li>{line}</li> }).collect_view();
                        view! {
                            {file.map(|file| view! {
                                <h2>"This workbook"</h2>
                                <div>{self.workbook_levels(session, &file)}</div>
                                <p>{review.mode.meaning()}</p>
                            })}
                            {apart.then(|| view! { <h2>"Default"</h2> })}
                            <div role="group" aria-label=if apart { "Default macro security" } else { "Macro security" }
                                data-dnacalc="macro-levels">{levels}</div>
                            <p data-dnacalc="macro-level-meaning">{default.meaning()}" "
                                {apart.then_some("The default holds for workbooks and add-ins you have not decided about. ")}
                                <a href=calc_skin::site::SitePage::MacrosGuide.url() target="_blank" rel="noopener">"About macro security"</a>
                            </p>
                            {(apart && default == MacroSecurity::Unguarded).then(|| view! {
                                <p role="note" data-dnacalc="unguarded-default">{MacroSecurity::UNGUARDED_DEFAULT}</p>
                            })}
                            <Show when=move || self.warns.get()>
                                <div role="alertdialog" aria-label="Make Unguarded the default" data-dnacalc="unguarded-default-ask">
                                    <p><strong>"Make Unguarded the default?"</strong></p>
                                    <p>{MacroSecurity::UNGUARDED_DEFAULT}</p>
                                    <button type="button" data-dnacalc="unguarded-default-yes"
                                        disabled=move || self.busy.get() || session.mode().editing()
                                        on:click=move |_| self.choose_level(session, MacroSecurity::Unguarded)>"Make Unguarded the default"</button>
                                    " "
                                    <button type="button" node_ref=self.keeps data-dnacalc="unguarded-default-no" on:click=move |_| self.warns.set(false)>"Cancel"</button>
                                </div>
                            </Show>
                            {review.procedure.map(|procedure| view! {
                                <h2>{format!("{} · {procedure}", review.mode.label())}</h2>
                                {review.blocked.map(|reason| view! { <p role="status">{reason}</p> })}
                                <h3>"Reach"</h3>
                                <ul>{reach}</ul>
                                <p>{if review.grants.is_empty() {
                                    "Scoped grants · None".to_owned()
                                } else {
                                    format!("Scoped grants · {}", review.grants.join(", "))
                                }}</p>
                                <p>"Portability verdict unavailable"</p>
                                {review.module_source.map(|source| view! {
                                    <details open><summary>"VBA module source"</summary><pre>{source}</pre></details>
                                })}
                                {review.approval.map(|_| view! {
                                    <button type="button" data-dnacalc="macro-confirm"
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
                                    <button type="button" data-dnacalc="macro-report" on:click=move |_| {
                                        if let Err(why) = dna_kit::dialogs::report::open(session, about.clone()) {
                                            session.say(why);
                                        }
                                    }>"Tell us about this…"</button>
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
