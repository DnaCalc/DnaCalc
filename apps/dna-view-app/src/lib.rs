//! The App and the App builder run and author workbooks through the same session and page schema.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, ViewDocumentFacts, ViewPartFacts};
use calc_skin::{
    AnchorId, Arrangement, Batch, Bound, Change, Coverage, DocId, InputCandidate, InputPolicy, InputSignal,
    InventoryItem, InventoryKind, ModelChange, Page, PageNode, PageSchema, PresentationChange,
    Refusal, ScenarioRef, SourceRef, Stamp, TableInfo, ViewId,
};
use dna_kit::arrange::mini_app;
use dna_kit::commands::CommandId;
use dna_kit::page::input::{self, permits};
use dna_kit::page::{PageAuthor, PageInput, PageRenderer, PageScenario, TRY_APP_PAGE};
use dna_kit::{
    Invocation, Live, Located, MountedView, Registry, Seam, Session, View, ViewCommand, ViewSpec,
    Watch,
};
use leptos::prelude::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::num::NonZeroU128;

const APP: &str = "app";
const FORMS: &str = "forms";
const OPEN_AS_APP: &str = "forms.open-as-app";
const LOOK_INSIDE: &str = "forms.look-inside-password";
const NO_APP: &str = "No App is defined yet";
const APP_DOC: DocId = DocId(NonZeroU128::new(0x4150_5001).unwrap());
const KEEP_PREVIEW: &str = "app.keep-preview";
const DISCARD_PREVIEW: &str = "app.discard-preview";
const REVIEW_SCENARIO: &str = "app.review-scenario";
const SAVE_SCENARIO: &str = "app.save-scenario";

mod controls;
mod depends;
mod pages;
mod printing;
mod rail;
mod trial;

pub fn install(registry: &mut Registry) {
    registry.view(Surface::new(APP, "App"));
    registry.view(Surface::new(FORMS, "App builder"));
}

struct Surface {
    id: &'static str,
    title: &'static str,
    state: Cell<Option<State>>,
}

impl Surface {
    fn new(id: &'static str, title: &'static str) -> Self {
        Self {
            id,
            title,
            state: Cell::new(None),
        }
    }
}

impl View for Surface {
    fn spec(&self) -> ViewSpec {
        ViewSpec {
            id: ViewId(self.id.to_owned()),
            title: self.title.into(),
            profile: "excel-365-win-en-us".into(),
        }
    }

    /// Neither shows a worksheet, so no formula bar and no sheet tabs stand around it.
    fn layout(&self) -> dna_kit::ViewLayout {
        dna_kit::ViewLayout { own_entry: true, ..Default::default() }
    }

    fn cell_editor(&self) -> bool {
        false
    }

    fn missing(&self, part: &ViewPartFacts) -> Option<String> {
        if self.id != APP {
            return None;
        }
        match app_document(part).map(decode) {
            None => Some("This workbook has no App page.".into()),
            Some(page) => page.err(),
        }
    }

    fn commands(&self, session: Session) -> Vec<ViewCommand> {
        let state = State::new(session, self.id == FORMS);
        self.state.set(Some(state));
        let id = self.spec().id;
        if self.id == APP {
            dna_kit::dialog::sheet_use(session, move |sheet| {
                let Live::Ready(part) = session.view_part() else { return None };
                let page = decode(app_document(&part.body)?).ok()?;
                let mut parts = 0;
                page.root.for_each_part(&mut |_, _, bindings| {
                    parts += usize::from(bindings.values().any(|bound| part.body.anchor_on(bound.anchor, sheet)));
                });
                match parts {
                    0 => None,
                    1 => Some("1 part of the App uses this sheet. It will no longer find its cells.".into()),
                    _ => Some(format!("{parts} parts of the App use this sheet. They will no longer find their cells.")),
                }
            });
            let _ = draft(session);
            let _ = preview_state(session);
            let sources = DraftSources {
                inputs: session.watch(query::InputCandidates { scope: SourceRef::Workbook }),
                outputs: session.watch(query::OutputCandidates { scope: SourceRef::Workbook }),
                structure: session.watch(query::StructureOf { scope: SourceRef::Workbook }),
            };
            let mut commands = vec![
                ViewCommand::global(TRY_APP_PAGE, "Try on an App page", &[], move |invocation| {
                    state.try_page(invocation)
                })
            .args(dna_kit::commands::Args::Any).when("!editing"),
                ViewCommand::global(dna_kit::agent_page::KEEP, "Keep a page in the App", &[], move |invocation| {
                    state.keep_page(&invocation.args)
                })
            .args(dna_kit::commands::Args::Any).when("!editing && writable"),
                ViewCommand::new(&id, KEEP_PREVIEW, "Keep the App page for file", &[], move |_| {
                    state.keep_preview()
                }).when("!editing && writable"),
                ViewCommand::new(&id, DISCARD_PREVIEW, "Discard the App preview", &[], move |_| {
                    state.discard_preview();
                    Ok(())
                }),
                ViewCommand::new(&id, REVIEW_SCENARIO, "Review saved scenario", &[], move |invocation| {
                    let scenario = serde_json::from_value(invocation.args.clone())
                        .map_err(|_| "Choose a saved worksheet scenario".to_owned())?;
                    state.review_scenario(scenario)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
                ViewCommand::new(&id, SAVE_SCENARIO, "Save as scenario", &[], move |invocation| {
                    let name = invocation.args.as_str().map(str::trim)
                        .filter(|name| !name.is_empty())
                        .ok_or_else(|| "Enter a scenario name first".to_owned())?;
                    state.save_scenario(name)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
                ViewCommand::new(&id, "app.reset-inputs", "Reset to opening inputs", &[], move |_| {
                    state.reset_inputs()
                }).when("writable"),
                ViewCommand::new(&id, "app.pin-baseline", "Pin current as baseline", &[], move |_| {
                    state.pin_baseline()
                }),
                ViewCommand::new(
                    &id,
                    "app.draft-from-file",
                    "Draft App from workbook",
                    &[],
                    move |_| state.draft(sources),
                )
                .when("writable"),
                ViewCommand::new(
                    &id,
                    "app.draft-input",
                    "Draft an input",
                    &[],
                    move |invocation| {
                        let (bound, text): (Bound, String) =
                            serde_json::from_value(invocation.args.clone())
                                .map_err(|_| "Choose a page input and enter a value".to_owned())?;
                        input::draft(session, APP, &state.document()?.0, bound, text)
                    },
                )
            .args(dna_kit::commands::Args::Any)
                .when("writable"),
                ViewCommand::new(
                    &id,
                    "app.commit-input",
                    "Apply this input",
                    &[],
                    move |invocation| {
                        let bound = serde_json::from_value(invocation.args.clone())
                            .map_err(|_| "Choose a page input".to_owned())?;
                        input::commit(session, APP, &state.document()?.0, &bound)
                    },
                )
            .args(dna_kit::commands::Args::Any)
                .when("writable"),
                ViewCommand::new(&id, "app.apply-inputs", "Apply inputs", &[], move |_| {
                    input::apply_all(session, APP, &state.document()?.0)
                })
                .when("writable"),
                ViewCommand::new(
                    &id,
                    "app.discard-inputs",
                    "Discard input drafts",
                    &[],
                    move |_| {
                        input::discard(session, APP);
                        Ok(())
                    },
                ),
            ];
            commands.extend(printing::commands(state, &id));
            commands.extend(pages::app_commands(state, &id));
            commands.push(trial::command(session, &id));
            commands
        } else {
            let mut commands = vec![
                ViewCommand::new(&id, "forms.add-scenario-picker", "Add scenario picker", &[], move |_| {
                    state.append_part(
                        "Add scenario picker",
                        PageNode::Part {
                            id: String::new(),
                            component: "scenario-picker".into(),
                            bind: BTreeMap::new(),
                            props: BTreeMap::from([("label".into(), "Scenarios".into())]),
                        },
                        None,
                    )
                }).when("writable"),
                ViewCommand::new(&id, "forms.create", "Create App page", &[], move |_| {
                    state.create()
                })
                .when("writable"),
                ViewCommand::new(&id, "forms.keep-draft", "Keep App draft", &[], move |_| {
                    state.keep_draft()
                })
                .when("writable"),
                ViewCommand::new(&id, "forms.discard-draft", "Discard App draft", &[], move |_| {
                    draft(session).set(None);
                    Ok(())
                }),
                ViewCommand::new(&id, OPEN_AS_APP, "Open this workbook as its App", &[], move |_| {
                    let (_, doc) = state.snapshot()?;
                    decode(&doc.ok_or_else(|| "Create an App page first".to_owned())?)?;
                    mini_app::state(session)
                })
                .when("writable"),
                ViewCommand::new(&id, LOOK_INSIDE, "Protect the workbook behind the App", &[], move |_| mini_app::protect(session))
                    .when("mode:ready && writable"),
                ViewCommand::new(&id, "forms.prefer-app", "Suggest App with this workbook", &[], move |_| {
                    state.prefer_app(true)
                })
                .when("writable"),
                ViewCommand::new(&id, "forms.prefer-classic", "Stop suggesting App with this workbook", &[], move |_| {
                    state.prefer_app(false)
                })
                .when("writable"),
                ViewCommand::new(
                    &id,
                    "forms.title",
                    "Set page title",
                    &[],
                    move |invocation| {
                        let title = invocation
                            .args
                            .as_str()
                            .map(str::trim)
                            .filter(|title| !title.is_empty())
                            .ok_or_else(|| "Give the page a title".to_owned())?;
                        state.patch("Set page title", |document| {
                            document.title = title.to_owned()
                        })
                    },
                )
            .args(dna_kit::commands::Args::Any)
                .when("writable"),
                ViewCommand::new(
                    &id,
                    "forms.toggle-input",
                    "Change input behaviour",
                    &[],
                    move |_| {
                        if !input::pending(session, APP) {
                            return state.patch("Change input behaviour", |document| {
                                document.input = match document.input {
                                    InputPolicy::Live => InputPolicy::Batched,
                                    InputPolicy::Batched => InputPolicy::Live,
                                };
                            });
                        }
                        Err("Apply or discard the input drafts in App first".into())
                    },
                )
                .when("writable"),
                ViewCommand::new(
                    &id,
                    "forms.add-cell",
                    "Add selected cell to page",
                    &[],
                    move |invocation| {
                        if let Ok(source) = serde_json::from_value(invocation.args.clone()) {
                            return state.add_source(source);
                        }
                        let label = invocation
                            .args
                            .as_str()
                            .map(str::trim)
                            .filter(|text| !text.is_empty())
                            .ok_or_else(|| "Give the page control a label".to_owned())?;
                        state.add_cell(label)
                    },
                )
            .args(dna_kit::commands::Args::Any)
                .when("writable"),
                ViewCommand::new(&id, "forms.add-prose", "Add report prose", &[], move |invocation| {
                    let text = invocation.args.get("text").and_then(serde_json::Value::as_str)
                        .filter(|text| !text.trim().is_empty())
                        .ok_or_else(|| "Enter some report prose.".to_owned())?;
                    let link = invocation.args.get("bind_selected").and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    state.add_prose(text, link)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
                ViewCommand::new(&id, "forms.add-range-chart", "Add a chart of the selected cells", &[], move |_| {
                    state.add_range_chart()
                }).when("writable"),
                ViewCommand::new(&id, "forms.add-excerpt", "Add notebook excerpt", &[], move |_| {
                    state.add_excerpt()
                }).when("writable"),
            ];
            commands.extend(controls::commands(state, &id));
            commands.extend(pages::builder_commands(state, &id));
            commands.extend(rail::commands(session, &id));
            commands.push(
                ViewCommand::new(&id, "forms.add-table", "Add table to App page", &[], move |invocation| {
                    let table = serde_json::from_value(invocation.args.clone())
                        .map_err(|_| "Choose a worksheet table.".to_owned())?;
                    state.add_table(table)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
            );
            commands.push(
                ViewCommand::new(&id, "forms.add-entry-form", "Add an entry form to the App", &[], move |invocation| {
                    let table = serde_json::from_value(invocation.args.clone())
                        .map_err(|_| "Choose a worksheet table.".to_owned())?;
                    state.add_entry_form(table)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
            );
            commands.push(
                ViewCommand::new(&id, "forms.add-board", "Add a board to the App", &[], move |invocation| {
                    let table = serde_json::from_value(invocation.args.clone())
                        .map_err(|_| "Choose a worksheet table.".to_owned())?;
                    state.add_board(table)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
            );
            commands.push(
                ViewCommand::new(&id, "forms.add-chart", "Add chart to App page", &[], move |invocation| {
                    let chart = serde_json::from_value(invocation.args.clone())
                        .map_err(|_| "Choose a worksheet chart.".to_owned())?;
                    state.add_chart(chart)
                })
            .args(dna_kit::commands::Args::Any).when("writable"),
            );
            commands
        }
    }

    fn cancel_interaction(&self, session: Session) -> bool {
        if self.id != APP || session.view().0 != APP {
            return false;
        }
        if preview_page(session).is_some() {
            let _ = session.command(DISCARD_PREVIEW);
            return true;
        }
        printing::cancel(session)
    }

    fn mount(&self, session: Session) -> MountedView {
        let state = self.state.get().expect("commands installed before mount");
        MountedView {
            body: if self.id == APP {
                operator(session, state)
            } else {
                forms(session, state)
            },
            // An App has inputs and results, not a place in the sheet, so there is nothing to say about the selection.
            locate: Box::new(|_| Located::Exact),
            reveal: Box::new(|_| ()),
        }
    }
}

#[derive(Clone, Copy)]
struct State {
    session: Session,
    inventory: Option<Watch<query::Inventory>>,
}

impl State {
    fn new(session: Session, author: bool) -> Self {
        Self {
            session,
            inventory: author.then(|| session.watch(query::Inventory {
                kinds: vec![InventoryKind::Tables, InventoryKind::Charts],
            })),
        }
    }

    fn snapshot(self) -> Result<(Stamp, Option<ViewDocumentFacts>), String> {
        if let Live::Ready(answer) = self.session.view_part() {
            if !matches!(answer.coverage, Coverage::Complete) || answer.body.opaque {
                return Err("The workbook's view declarations are unavailable".into());
            }
            let Some(stamp) = self.session.stamp().filter(|now| {
                now.workbook == answer.stamp.workbook && now.view == answer.stamp.view
            }) else {
                return Err("Reading the current workbook pages…".into());
            };
            let document = app_document(&answer.body).cloned();
            Ok((stamp, document))
        } else {
            Err("Reading workbook pages…".into())
        }
    }

    fn document(self) -> Result<(Page, DocId), String> {
        if self.session.view().0 == APP && preview_page(self.session).is_some() {
            return Err("Keep or discard the App preview before changing its inputs".into());
        }
        let (_, doc) = self.snapshot()?;
        let doc = doc.ok_or_else(|| NO_APP.to_owned())?;
        Ok((decode(&doc)?, doc.id))
    }

    fn prefer_app(self, preferred: bool) -> Result<(), String> {
        let (stamp, doc) = self.snapshot()?;
        if preferred {
            decode(&doc.ok_or_else(|| "Create an App page first".to_owned())?)?;
        }
        let Live::Ready(part) = self.session.view_part() else { return Err("Reading workbook pages…".into()) };
        let mut changes: Vec<PresentationChange> = match mini_app::stated(&part.body) {
            true => part.body.documents.iter().filter(|document| document.view.0 == Arrangement::DOCUMENT)
                .map(|document| PresentationChange::RemoveDoc { doc: document.id }).collect(),
            false => Vec::new(),
        };
        changes.push(PresentationChange::PreferView {
            view: preferred.then(|| ViewId(APP.into())),
            expect_view_rev: stamp.view,
        });
        self.submit(
            stamp,
            if preferred { "Suggested App" } else { "Suggested no view" },
            changes,
        )
    }

    fn try_page(self, invocation: &Invocation) -> Result<(), String> {
        if !matches!(self.session.seam(), Seam::Idle) {
            return Err("Finish the current change before trying on an App".into());
        }
        let (stamp, _) = self.snapshot()?;
        let page = serde_json::from_value(invocation.args.clone())
            .map_err(|error| format!("Choose a dna.page/1 declaration ({error})"))?;
        self.session.validate_page(&page)?;
        if !untrack(|| self.session.offers(&ViewId(APP.into()))) {
            return Err("This window does not offer App.".into());
        }
        trial::reset(self.session);
        pages::go(self.session, 0);
        preview_state(self.session).set(Some(PagePreview {
            stamp,
            page,
            from: preview_page(self.session).map_or_else(|| self.session.view(), |preview| preview.from),
        }));
        self.session.show(ViewId(APP.into()));
        Ok(())
    }

    fn keep_preview(self) -> Result<(), String> {
        if !matches!(self.session.seam(), Seam::Idle) {
            return Err("Finish the current change before keeping the App".into());
        }
        let preview = preview_page(self.session).ok_or("Try on a page before keeping it")?;
        let (stamp, existing) = self.snapshot()?;
        if existing.as_ref().is_some_and(|doc| decode(doc).is_ok_and(|page| page == preview.page)) {
            preview_state(self.session).set(None);
            return Ok(());
        }
        let doc = existing.map_or(APP_DOC, |doc| doc.id);
        let request = batch(stamp, "Kept App page for file", vec![Change::Presentation(
            PresentationChange::KeepAppPage {
                doc,
                page: Box::new(preview.page),
                expect_view_rev: stamp.view,
            }
        )]);
        let session = self.session;
        session.submit_then(request, move || preview_state(session).set(None));
        Ok(())
    }

    fn discard_preview(self) {
        if let Some(preview) = preview_page(self.session) {
            self.session.show(preview.from);
        }
        preview_state(self.session).set(None);
    }

    /// A page put together elsewhere becomes the App, or a page more of the App that is there. One step of the history.
    fn keep_page(self, args: &serde_json::Value) -> Result<(), String> {
        #[derive(serde::Deserialize)]
        struct Kept {
            title: String,
            parts: Vec<KeptPart>,
        }
        #[derive(serde::Deserialize)]
        struct KeptPart {
            r#as: String,
            #[serde(default)]
            label: String,
            #[serde(default)]
            text: String,
            at: Option<Area>,
            #[serde(default)]
            bars: bool,
            #[serde(default)]
            table: String,
            #[serde(default)]
            by: String,
        }
        let kept: Kept = serde_json::from_value(args.clone()).map_err(|_| "This is no page that an App can hold.".to_owned())?;
        let (stamp, current) = self.snapshot()?;
        let current = match current {
            Some(doc) => Some((doc.id, decode(&doc)?)),
            None => None,
        };
        let mut known = Vec::new();
        if let Some((_, page)) = &current {
            page.root.for_each_part(&mut |id, _, _| known.push(id.to_owned()));
        }
        let mut ids = (known.len()..).map(|number| format!("cell-{number}")).filter(|id| !known.contains(id));
        let Live::Ready(facts) = self.session.view_part() else { return Err("Reading workbook pages…".into()) };
        let mut anchors = unused_anchors(&facts.body);
        let (mut children, mut changes) = (Vec::new(), Vec::new());
        for part in kept.parts {
            let id = ids.next().expect("fewer controls than usize identifiers");
            let (component, slot) = match part.r#as.as_str() {
                "text" => {
                    children.push(PageNode::Part {
                        id,
                        component: "rich-prose".into(),
                        bind: BTreeMap::new(),
                        // A brace with an equals sign would stand for a cell.
                        props: BTreeMap::from([("label".into(), "Text".into()), ("text".into(), part.text.replace("{=", "{ =").into())]),
                    });
                    continue;
                }
                "table" => ("data-frame", "rows"),
                "input" => ("input", "value"),
                "value" => ("value", "value"),
                "chart" => ("range-chart", "rows"),
                "board" => ("board", "rows"),
                other => return Err(format!("An App has no part {other}.")),
            };
            let source = if component == "board" {
                SourceRef::Table { name: part.table, part: calc_skin::TablePart::All }
            } else {
                let area = part.at.ok_or("Every part but a text needs its cells.")?;
                SourceRef::Cells { sheet: Sheet(area.0.0, area.0.1), areas: vec![area] }
            };
            let address = source_address(self.session, &source).ok_or("The source worksheet is unavailable")?;
            let anchor = anchors.next().expect("fewer anchors than u128 identifiers");
            let mut node = bound_part(id, component, slot, Bound { anchor, address }, part.label);
            if let PageNode::Part { props, .. } = &mut node {
                match component {
                    "range-chart" => { props.insert("as".into(), if part.bars { "bar" } else { "line" }.into()); }
                    "board" => { props.insert("group".into(), part.by.into()); }
                    _ => {}
                }
            }
            children.push(node);
            changes.push(PresentationChange::Bind { anchor, source });
        }
        if children.is_empty() {
            return Err("Nothing of this page can stand in an App yet.".into());
        }
        let label = format!("Keep the page {}", kept.title);
        let Some((doc, mut page)) = current else {
            let page = Page { schema: PageSchema::V1, title: kept.title, input: InputPolicy::Live, root: PageNode::Stack { children } };
            return self.create_document(stamp, &label, &page, changes);
        };
        pages::add_with(&mut page, &kept.title, children)?;
        changes.push(PresentationChange::PatchDoc { doc, expect_view_rev: stamp.view, body: encode(&page)? });
        self.submit(stamp, &label, changes)
    }

    fn create(self) -> Result<(), String> {
        let stamp = self.unauthored()?;
        self.create_page(stamp, "Create App page", Vec::new(), Vec::new())
    }

    fn unauthored(self) -> Result<Stamp, String> {
        let (stamp, page) = self.snapshot()?;
        if page.is_some() {
            Err("This workbook already has an App page".into())
        } else {
            Ok(stamp)
        }
    }

    fn create_page(
        self,
        stamp: Stamp,
        label: &str,
        children: Vec<PageNode>,
        changes: Vec<PresentationChange>,
    ) -> Result<(), String> {
        let document = Page {
            schema: PageSchema::V1,
            title: "App".into(),
            input: InputPolicy::Live,
            root: PageNode::Stack { children },
        };
        self.create_document(stamp, label, &document, changes)
    }

    fn create_document(self, stamp: Stamp, label: &str, document: &Page, mut changes: Vec<PresentationChange>) -> Result<(), String> {
        // The workbook-level App has a reserved document ID.
        changes.push(PresentationChange::CreateDoc {
            doc: APP_DOC,
            expect_view_rev: Some(stamp.view),
            view: ViewId(APP.into()),
            sheet: None,
            schema: 1,
            body: encode(document)?,
        });
        self.submit(stamp, label, changes)
    }

    fn draft(self, sources: DraftSources) -> Result<(), String> {
        let stamp = self.unauthored()?;
        let answer = match self.session.read(sources.inputs) {
            Live::Ready(answer) if answer.stamp.workbook == stamp.workbook
                && answer.coverage == Coverage::Complete => answer,
            Live::Refused(Refusal::OverBudget { .. }) => {
                return Err("This workbook is too large to draft automatically. Choose cells in the App builder.".into());
            }
            Live::Refused(_) => return Err("Worksheet input signals are unavailable.".into()),
            _ => return Err("Reading worksheet input signals…".into()),
        };
        if answer.body.is_empty() {
            return Err("No certain App inputs were found in this workbook.".into());
        }
        draft(self.session).set(Some(Draft {
            stamp,
            candidates: answer.body,
            results: self.named_results(sources)?,
        }));
        self.session
            .command("view.forms")
            .map_err(|_| "The App builder is unavailable.".into())
    }

    /// The results that nothing else reads and that have a workbook name.
    fn named_results(self, sources: DraftSources) -> Result<Vec<(Key, String)>, String> {
        let (outputs, structure) = match (self.session.read(sources.outputs), self.session.read(sources.structure)) {
            (Live::Ready(outputs), Live::Ready(structure)) => (outputs, structure),
            // The inputs are a page of their own.
            (Live::Refused(_), _) | (_, Live::Refused(_)) => return Ok(Vec::new()),
            _ => return Err("Reading worksheet results…".into()),
        };
        let (calc_skin::Evidence::Observed { body: structure, .. } | calc_skin::Evidence::Derived { body: structure, .. }) = structure.body else {
            return Ok(Vec::new());
        };
        Ok(outputs.body.into_iter().filter_map(|at| {
            let port = structure.ports.iter().find(|port| port.area == Area(at, at))?;
            Some((at, port.name.replace('_', " ")))
        }).collect())
    }

    fn keep_draft(self) -> Result<(), String> {
        let stamp = self.unauthored()?;
        let draft = current_draft(self.session)
            .ok_or_else(|| "Draft again from the current workbook first".to_owned())?;
        let Live::Ready(part) = self.session.view_part() else {
            return Err("Reading source anchors…".into());
        };
        let mut changes = Vec::new();
        let mut children = Vec::new();
        let cells = draft.candidates.into_iter().map(|candidate| ("input", candidate.at, candidate.label))
            .chain(draft.results.into_iter().map(|(at, name)| ("value", at, Some(name))));
        for (i, ((component, at, label), anchor)) in cells.zip(unused_anchors(&part.body)).enumerate() {
            let address = qualified(self.session, at)
                .ok_or_else(|| "A draft source is unavailable".to_owned())?;
            let label = label
                .filter(|label| !label.trim().is_empty())
                .unwrap_or_else(|| address.clone());
            children.push(bound_part(
                format!("cell-{i}"),
                component,
                "value",
                Bound { anchor, address },
                label,
            ));
            changes.push(PresentationChange::Bind {
                anchor,
                source: cell_source(at),
            });
        }
        self.create_page(stamp, "Keep App draft", children, changes)
    }

    fn patch(self, label: &str, edit: impl FnOnce(&mut Page)) -> Result<(), String> {
        let (stamp, current) = self.snapshot()?;
        let current = current.ok_or_else(|| "Create an App page first".to_owned())?;
        let mut page = decode(&current)?;
        edit(&mut page);
        self.submit(
            stamp,
            label,
            vec![PresentationChange::PatchDoc {
                doc: current.id,
                expect_view_rev: stamp.view,
                body: encode(&page)?,
            }],
        )
    }

    fn add_cell(self, label: &str) -> Result<(), String> {
        let at = self
            .session
            .active()
            .ok_or_else(|| "Select a worksheet cell".to_owned())?;
        let formula = self
            .session
            .active_entry()
            .ok_or_else(|| "Reading the selected cell…".to_owned())?
            .formula;
        self.append_bound(
            "Add cell to App page",
            label,
            if formula { "value" } else { "input" },
            "value",
            Area(at, at),
        )
    }

    /// Adds a cell the rail offers. The cell need not be the selected one.
    fn add_source(self, source: rail::Source) -> Result<(), String> {
        let label = match source.label.filter(|label| !label.trim().is_empty()) {
            Some(label) => label,
            None => qualified(self.session, source.at).ok_or("The source worksheet is unavailable")?,
        };
        let component = if source.output { "value" } else { "input" };
        self.append_bound("Add cell to App page", &label, component, "value", Area(source.at, source.at))
    }

    fn inventory(self) -> Result<Vec<InventoryItem>, String> {
        let inventory = self.inventory.expect("Forms reports the workbook's inventory");
        let Live::Ready(answer) = self.session.read(inventory) else {
            return Err("Reading worksheet objects…".into());
        };
        if self.session.stamp().is_none_or(|stamp| stamp.workbook != answer.stamp.workbook)
            || answer.coverage != Coverage::Complete
        {
            return Err("Reading the current workbook’s objects…".into());
        }
        Ok(answer.body)
    }

    fn add_table(self, table: TableInfo) -> Result<(), String> {
        self.append_table("Add table to App page", "data-frame", table.name.clone(), table)
    }

    /// A form that adds a row to the table.
    fn add_entry_form(self, table: TableInfo) -> Result<(), String> {
        self.append_table("Add an entry form to the App", "entry-form", format!("Add to {}", table.name), table)
    }

    /// The table as cards in lanes, drawn as the Board view of this workbook draws it.
    fn add_board(self, table: TableInfo) -> Result<(), String> {
        self.append_table("Add a board to the App", "board", table.name.clone(), table)
    }

    /// The part is bound to the table itself, so it has the rows that the table gets later.
    fn append_table(self, action: &str, component: &str, label: String, table: TableInfo) -> Result<(), String> {
        if !self.inventory()?.iter().any(|item| matches!(item, InventoryItem::Table(known) if known == &table)) {
            return Err("Choose a current workbook table.".into());
        }
        let (bound, binding) = self.bind_source(SourceRef::Table { name: table.name, part: calc_skin::TablePart::All })?;
        self.append_part(action, bound_part(String::new(), component, "rows", bound, label), Some(binding))
    }

    fn add_chart(self, object: SourceRef) -> Result<(), String> {
        let SourceRef::Object { name, .. } = &object else {
            return Err("Choose a worksheet chart.".into());
        };
        if !self.inventory()?.iter().any(|item| matches!(item, InventoryItem::Chart { object: chart } if chart == &object)) {
            return Err("Choose a current workbook chart.".into());
        }
        let label = name.clone();
        let (bound, binding) = self.bind_source(object)?;
        self.append_part(
            "Add chart to App page",
            bound_part(String::new(), "chart", "object", bound, label),
            Some(binding),
        )
    }

    fn append_bound(
        self,
        action: &str,
        label: &str,
        component: &str,
        slot: &str,
        area: Area,
    ) -> Result<(), String> {
        let (bound, binding) = self.make_binding(area)?;
        self.append_part(
            action,
            bound_part(String::new(), component, slot, bound, label.to_owned()),
            Some(binding),
        )
    }

    fn add_prose(self, text: &str, link: bool) -> Result<(), String> {
        let mut bind = BTreeMap::new();
        let mut change = None;
        if link {
            if !text.contains("{=value}") {
                return Err("Put {=value} where the selected cell's result should appear.".into());
            }
            let at = self.session.active().ok_or_else(|| "Select a worksheet cell.".to_owned())?;
            let (bound, binding) = self.make_binding(Area(at, at))?;
            bind.insert("value".into(), bound);
            change = Some(binding);
        }
        self.append_part(
            "Add report prose",
            PageNode::Part {
                id: String::new(),
                component: "rich-prose".into(),
                bind,
                props: BTreeMap::from([
                    ("label".into(), "Report prose".into()),
                    ("text".into(), text.into()),
                ]),
            },
            change,
        )
    }

    /// A chart of cells that stands on no sheet.
    fn add_range_chart(self) -> Result<(), String> {
        let selection = self.session.selection().ok_or_else(|| "Select the cells to draw.".to_owned())?;
        if let SourceRef::Cells { areas, .. } = selection.target
            && let [area] = areas.as_slice() && area.0 != area.1
        {
            return self.append_bound("Add a chart of cells to the App", "Chart", "range-chart", "rows", *area);
        }
        Err("Select one range: the labels in its first column, and numbers beside them.".into())
    }

    fn add_excerpt(self) -> Result<(), String> {
        let selection = self.session.selection().ok_or_else(|| "Select notebook output cells.".to_owned())?;
        if let SourceRef::Cells { areas, .. } = selection.target
            && let [area] = areas.as_slice()
        {
            return self.append_bound("Add notebook excerpt", "Notebook excerpt", "notebook-excerpt", "rows", *area);
        }
        Err("Select one range of notebook output cells.".into())
    }

    fn make_binding(self, area: Area) -> Result<(Bound, PresentationChange), String> {
        self.bind_source(SourceRef::Cells {
            sheet: Sheet(area.0.0, area.0.1),
            areas: vec![area],
        })
    }

    fn bind_source(self, source: SourceRef) -> Result<(Bound, PresentationChange), String> {
        let address = source_address(self.session, &source)
            .ok_or_else(|| "The source worksheet is unavailable".to_owned())?;
        let Live::Ready(part) = self.session.view_part() else {
            return Err("Reading source anchors…".into());
        };
        let anchor = unused_anchors(&part.body).next()
            .expect("fewer anchors than u128 identifiers");
        Ok((Bound { anchor, address }, PresentationChange::Bind { anchor, source }))
    }

    fn append_part(
        self,
        action: &str,
        mut part: PageNode,
        binding: Option<PresentationChange>,
    ) -> Result<(), String> {
        let (stamp, current) = self.snapshot()?;
        let current = current.ok_or_else(|| "Create an App page first".to_owned())?;
        let mut page = decode(&current)?;
        let mut part_ids = Vec::new();
        page.root.for_each_part(&mut |id, _, _| part_ids.push(id.to_owned()));
        let PageNode::Part { id, .. } = &mut part else { unreachable!("appending a page control") };
        *id = (part_ids.len()..)
            .map(|n| format!("cell-{n}"))
            .find(|id| !part_ids.contains(id))
            .expect("fewer controls than usize identifiers");
        let added = id.clone();
        push(pages::body(self.session, &mut page), part);
        let mut changes: Vec<_> = binding.into_iter().collect();
        changes.push(PresentationChange::PatchDoc {
            doc: current.id,
            expect_view_rev: stamp.view,
            body: encode(&page)?,
        });
        self.submit(stamp, action, changes)?;
        // Its properties open, so the label can be written at once.
        controls::choose(self.session, stamp.workbook, current.id, added);
        Ok(())
    }

    fn submit(
        self,
        stamp: Stamp,
        label: &str,
        changes: Vec<PresentationChange>,
    ) -> Result<(), String> {
        if !matches!(self.session.seam(), Seam::Idle) {
            return Err("Finish the change in progress first".into());
        }
        let expects = changes
            .iter()
            .filter_map(|change| match change {
                PresentationChange::Bind { source, .. } => Some(source.clone()),
                _ => None,
            })
            .collect();
        self.session.submit(Batch {
            expects,
            ..batch(stamp, label, changes.into_iter().map(Change::Presentation).collect())
        });
        Ok(())
    }

    fn review_scenario(self, scenario: ScenarioRef) -> Result<(), String> {
        self.document()?;
        let label = format!("Show scenario {}", scenario.name);
        self.scenario_batch(&label, ModelChange::ShowScenario { scenario })
    }

    fn save_scenario(self, name: &str) -> Result<(), String> {
        let (page, _) = self.document()?;
        let at = self.session.active().ok_or_else(|| "Choose a worksheet for the scenario".to_owned())?;
        let scenario = ScenarioRef { sheet: Sheet(at.0, at.1), name: name.into() };
        let inputs = input::inputs(&page);
        self.scenario_batch(&format!("Save scenario {name}"), ModelChange::SaveScenario { scenario, inputs })
    }

    /// The inputs of the page that shows. Those of another page stay, because the person doesn't see them.
    fn reset_inputs(self) -> Result<(), String> {
        let page = untrack(|| self.document().map(|(page, _)| pages::shown(self.session, &page)))?;
        let stamp = self.session.stamp().ok_or_else(|| "Open a workbook first".to_owned())?;
        if !matches!(self.session.seam(), Seam::Idle) {
            return Err("Finish the change in progress first".into());
        }
        let bindings = input::inputs(&page);
        if bindings.is_empty() {
            return Err("This page has no worksheet inputs".into());
        }
        let session = self.session;
        let reset = bindings.clone();
        session.submit_then(batch(
            stamp,
            "Reset to opening inputs",
            vec![Change::Model(ModelChange::ResetInputs { inputs: bindings })],
        ), move || input::discard_these(session, APP, &reset));
        Ok(())
    }

    fn pin_baseline(self) -> Result<(), String> {
        let (page, _) = self.document()?;
        let stamp = self.session.stamp().ok_or_else(|| "Open a workbook first".to_owned())?;
        let bounds = comparison_bindings(&page);
        if bounds.is_empty() {
            return Err("This page has no output values or charts".into());
        }
        self.session.operate(calc_skin::Operation::PinBaseline {
            expected: stamp,
            bounds,
            budget: dna_kit::PAGE_BUDGET,
        }, Some("Baseline pinned".into()));
        Ok(())
    }

    fn scenario_batch(self, label: &str, change: ModelChange) -> Result<(), String> {
        let stamp = self.session.stamp().ok_or_else(|| "Open a workbook first".to_owned())?;
        if !matches!(self.session.seam(), Seam::Idle) {
            return Err("Finish the change in progress first".into());
        }
        if untrack(|| input::pending(self.session, APP)) {
            return Err("Apply or discard the drafted inputs first".into());
        }
        self.session.submit_for_review(batch(
            stamp,
            label,
            vec![Change::Model(change)],
        ));
        Ok(())
    }
}

/// Puts a part at the end of a page.
fn push(body: &mut PageNode, part: PageNode) {
    match body {
        PageNode::Stack { children } => children.push(part),
        body => {
            let old = body.clone();
            *body = PageNode::Stack { children: vec![old, part] };
        }
    }
}

fn app_document(part: &ViewPartFacts) -> Option<&ViewDocumentFacts> {
    part.documents.iter().find(|doc| doc.sheet.is_none() && doc.view.0 == APP)
}

fn unused_anchors(part: &ViewPartFacts) -> impl Iterator<Item = AnchorId> + '_ {
    (1u128..)
        .map(|n| AnchorId(NonZeroU128::new(n).unwrap()))
        .filter(|id| part.anchors.iter().all(|anchor| anchor.id != *id))
}

fn cell_source(at: Key) -> SourceRef {
    SourceRef::Cells {
        sheet: Sheet(at.0, at.1),
        areas: vec![Area(at, at)],
    }
}

fn bound_part(id: String, component: &str, slot: &str, bound: Bound, label: String) -> PageNode {
    PageNode::Part {
        id,
        component: component.to_owned(),
        bind: BTreeMap::from([(slot.into(), bound)]),
        props: BTreeMap::from([("label".into(), serde_json::Value::String(label))]),
    }
}

fn decode(doc: &ViewDocumentFacts) -> Result<Page, String> {
    if doc.schema != 1 {
        return Err("This App page uses a newer schema".into());
    }
    serde_json::from_value(doc.body.clone())
        .map_err(|err| format!("Cannot read the App page ({err})"))
}

fn encode(page: &Page) -> Result<serde_json::Value, String> {
    serde_json::to_value(page).map_err(|err| err.to_string())
}

fn comparison_bindings(page: &Page) -> Vec<Bound> {
    let mut bounds = Vec::new();
    page.root.for_each_part(&mut |_, component, bindings| {
        let slot = match component {
            "value" => "value",
            "chart" => "object",
            _ => return,
        };
        if let Some(bound) = bindings.get(slot) {
            bounds.push(bound.clone());
        }
    });
    bounds
}

fn batch(stamp: Stamp, label: &str, changes: Vec<Change>) -> Batch {
    Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(label.to_owned()),
        changes,
    }
}

fn qualified(session: Session, at: Key) -> Option<String> {
    source_address(session, &cell_source(at))
}

fn source_address(session: Session, source: &SourceRef) -> Option<String> {
    let sheets = session
        .summary()?
        .sheets
        .into_iter()
        .map(|sheet| (sheet.sheet, sheet.name))
        .collect();
    source.display(&calc_skin::AddressBook { sheets, ..Default::default() })
}

#[derive(Clone)]
struct Draft {
    stamp: Stamp,
    candidates: Vec<InputCandidate>,
    results: Vec<(Key, String)>,
}

/// What a workbook says about its own inputs and results.
#[derive(Clone, Copy)]
struct DraftSources {
    inputs: Watch<query::InputCandidates>,
    outputs: Watch<query::OutputCandidates>,
    structure: Watch<query::StructureOf>,
}

#[derive(Clone, Copy)]
struct DraftState(RwSignal<Option<Draft>>);

impl Default for DraftState {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

fn draft(session: Session) -> RwSignal<Option<Draft>> {
    session.local::<DraftState>().0
}

fn current_draft(session: Session) -> Option<Draft> {
    let stamp = session.stamp()?;
    draft(session).get().filter(|draft| {
        stamp.workbook == draft.stamp.workbook
            && stamp.model == draft.stamp.model
            && stamp.view == draft.stamp.view
    })
}

fn button(session: Session, command: &'static str, label: &'static str) -> impl IntoView {
    // A draft is worked on in the App builder, so it is offered only with it.
    let opens = if command == "app.draft-from-file" { "view.forms" } else { command };
    view! { <button type="button" data-command=command hidden=move || !session.offers_command(opens) on:click=move |_| {
        let _ = session.command(command);
    }>{label}</button> }
}

/// Starts the page in the App builder, in a window that offers it.
fn create_button(session: Session) -> impl IntoView {
    view! { <button type="button" data-dnacalc="create-app" hidden=move || !session.offers_command("view.forms")
        on:click=move |_| {
            // The view request refuses in its own words, and then nothing is created.
            if session.command("view.forms").is_ok() {
                let _ = session.command("forms.create");
            }
        }>"Start with an empty page"</button> }
}

/// The way back to another view, in a window that has no Classic to go to.
fn way_back(session: Session) -> impl IntoView {
    move || session.way_back().filter(|view| view.0 != Arrangement::CLASSIC).map(|view| {
        let command = dna_kit::session::show_command(session, &view);
        view! {
            <button type="button" data-dnacalc="way-back" on:click=move |_| { let _ = session.run(&command); }>
                {format!("Back to {}", session.view_name(&view))}
            </button>
        }
    })
}

#[derive(Clone, PartialEq)]
struct PagePreview {
    stamp: Stamp,
    page: Page,
    from: ViewId,
}

#[derive(Clone, Copy)]
struct PreviewState(RwSignal<Option<PagePreview>>);

impl Default for PreviewState {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

fn preview_state(session: Session) -> RwSignal<Option<PagePreview>> {
    session.local::<PreviewState>().0
}

fn preview_page(session: Session) -> Option<PagePreview> {
    let stamp = session.stamp()?;
    preview_state(session).get().filter(|preview| {
        preview.stamp.workbook == stamp.workbook && preview.stamp.model == stamp.model
            && preview.stamp.view == stamp.view
    })
}

fn operator(session: Session, state: State) -> AnyView {
    let page = Memo::new(move |_| state.document());
    let preview = Memo::new(move |_| preview_page(session));
    let printing = printing::showing(session);
    view! {
        <div class="dna-page-surface" data-dnacalc="app">
            {move || {
                if let Some(preview) = preview.get() {
                    return view! {
                        <header class="dna-page-tools" data-dnacalc="app-preview">
                            <strong>"App preview"</strong>
                            {button(session, KEEP_PREVIEW, "Keep for file")}
                            {button(session, DISCARD_PREVIEW, "Discard")}
                        </header>
                        {(!input::inputs(&preview.page).is_empty()).then(|| trial::mount(session, &preview.page))}
                        <PageRenderer session document=preview.page pages=pages::open(session) />
                    }.into_any();
                }
                if printing.get() {
                    return printing::stage(session).into_any();
                }
                match page.get() {
                    Ok((document, document_id)) => {
                        let batched = document.input == InputPolicy::Batched;
                        let whole = document.clone();
                        let has = Memo::new(move |_| {
                            let page = pages::shown(session, &whole);
                            (!input::inputs(&page).is_empty(), !comparison_bindings(&page).is_empty())
                        });
                        view! {
                            <header class="dna-page-tools">
                                {move || has.get().0.then(|| button(session, "app.reset-inputs", "Reset"))}
                                {move || has.get().1.then(|| button(session, "app.pin-baseline", "Compare from here"))}
                                {printing::open_button(session)}
                                // What only the maker needs. A window that shows the App alone offers neither.
                                <span class="dna-page-gap"></span>
                                {way_back(session)}
                                {button(session, "view.classic", "Show the grid")}
                                {button(session, "view.forms", "Edit this App")}
                            </header>
                            <PageRenderer session document compare=true pages=pages::open(session)
                                input=Some(PageInput::for_view(session, APP, "app.draft-input", "app.commit-input"))
                                clock_document=document_id scenario=PageScenario {
                                    review: REVIEW_SCENARIO,
                                    save: SAVE_SCENARIO,
                                } />
                            {batched.then(|| view! {
                                <footer class="dna-page-tools">
                                    {button(session, "app.apply-inputs", "Apply inputs")}
                                    {button(session, "app.discard-inputs", "Discard")}
                                </footer>
                            })}
                            <Show when=move || input::pending(session, APP)>
                                <p role="status">"Previous valid inputs"</p>
                            </Show>
                        }.into_any()
                    }
                    Err(message) => view! {
                        <section class="dna-page-card">
                            <h1>{message.clone()}</h1>
                            {(message == NO_APP).then(|| view! {
                                <p>"An App shows the inputs and results you choose as a simple page, for people who do not need the worksheets."</p>
                            })}
                            {(message == NO_APP && !session.context().read_only).then(|| view! {
                                {button(session, "app.draft-from-file", "Draft from this workbook")}
                                {create_button(session)}
                            })}
                            {(message != NO_APP).then(|| button(session, "view.forms", "Open the App builder"))}
                            {button(session, "view.classic", "Open the Grid")}
                            {way_back(session)}
                        </section>
                    }.into_any(),
                }
            }}
        </div>
    }.into_any()
}

fn forms(session: Session, state: State) -> AnyView {
    let page = Memo::new(move |_| state.document());
    let draft = move || current_draft(session);
    let title = NodeRef::<leptos::html::Input>::new();
    let label = NodeRef::<leptos::html::Input>::new();
    view! {
        <div class="dna-page-surface" data-dnacalc="forms">
            {move || match page.get() {
                Ok((document, id)) => {
                    let batched = document.input == InputPolicy::Batched;
                    view! {
                        <header class="dna-page-tools">
                            <form class="dna-page-tools" on:submit=move |event: leptos::ev::SubmitEvent| {
                                event.prevent_default();
                                if let Some(input) = title.get() { argument(session, "forms.title", input.value()); }
                            }>
                                <label>"Name of the App " <input node_ref=title required prop:value=document.title.clone()/></label>
                                <button type="submit" data-command="forms.title">"Save name"</button>
                            </form>
                            <span class="dna-page-gap"></span>
                            {button(session, "view.app", "Use the App")}
                        </header>
                        <div class="dna-builder">
                            <div class="dna-builder-page">
                                <PageRenderer session document=document.clone() pages=pages::open(session) author=untrack(|| {
                                    PageAuthor::of(session, id, controls::SELECT, controls::is_selected)
                                }) />
                                {rail::companion(session)}
                                {depends::panel(session, &document)}
                            </div>
                            <div class="dna-builder-side">
                                {controls::inspector(session, id, document.clone())}
                                {pages::card(session, document.clone())}
                                {
                                    let whole = document.clone();
                                    let inventory = state.inventory.expect("the builder has an inventory watch");
                                    // What is on the page is said of the page that shows.
                                    move || rail::rail(session, inventory, &pages::shown(session, &whole))
                                }
                                <section class="dna-page-card">
                                    <h2>"Add the selected cell"</h2>
                                    <p>{move || session.active().and_then(|at| qualified(session, at))}</p>
                                    <div class="dna-page-tools">
                                        {button(session, "forms.toggle-picker", "Show the worksheet here")}
                                        {button(session, "view.classic", "Choose in the Grid")}
                                    </div>
                                    <form on:submit=move |event: leptos::ev::SubmitEvent| {
                                        event.prevent_default();
                                        if let Some(input) = label.get() { argument(session, "forms.add-cell", input.value()); }
                                    }>
                                        <label>"Name on the page " <input node_ref=label required/></label>
                                        <button type="submit" data-command="forms.add-cell">"Add selected cell"</button>
                                    </form>
                                </section>
                                {reader_tools(session)}
                                <section class="dna-page-card">
                                    <h2>"How entries work"</h2>
                                    <label class="dna-page-choice">
                                        <input type="checkbox" data-command="forms.toggle-input" prop:checked=batched
                                            on:change=move |event| {
                                                // A refusal says why in the status bar, and the tick goes back.
                                                if session.command("forms.toggle-input").is_err() {
                                                    event_target::<leptos::web_sys::HtmlInputElement>(&event).set_checked(batched);
                                                }
                                            }/>
                                        <span>"Wait for the Apply button"<small>"Several entries then change the workbook together. Without it, each entry counts at once."</small></span>
                                    </label>
                                </section>
                                {opening(session)}
                            </div>
                        </div>
                    }.into_any()
                }
                Err(message) => match draft() {
                    Some(draft) => draft_review(session, draft),
                    None => view! {
                        <section class="dna-page-card">
                            <h1>{message}</h1>
                            <div class="dna-page-tools">
                                {button(session, "forms.create", "Create App page")}
                                // The view menu lists the App only once the workbook has one. Its empty page, with the
                                // draft from the workbook, is reached from here.
                                {button(session, "view.app", "Open the empty App")}
                            </div>
                        </section>
                    }.into_any(),
                },
            }}
        </div>
    }.into_any()
}

/// What a person sees who opens the workbook.
fn opening(session: Session) -> impl IntoView {
    let now = Memo::new(move |_| match session.view_part() {
        Live::Ready(answer) if mini_app::stated(&answer.body) => OPEN_AS_APP,
        Live::Ready(answer) if answer.body.preferred.as_ref().is_some_and(|view| view.0 == APP) => "forms.prefer-app",
        _ => "forms.prefer-classic",
    });
    let choice = move |command: &'static str, label: &'static str, about: &'static str| view! {
        <label class="dna-page-choice">
            <input type="radio" name="dna-app-opening" data-command=command prop:checked=move || now.get() == command
                on:change=move |event| {
                    if session.command(command).is_err() {
                        event_target::<leptos::web_sys::HtmlInputElement>(&event).set_checked(false);
                    }
                }/>
            <span>{label}<small>{about}</small></span>
        </label>
    };
    let protected = move || session.summary().and_then(|book| book.structure).map(|held| held.password);
    view! {
        <section class="dna-page-card" data-dnacalc="app-opening">
            <h2>"When someone opens this workbook"</h2>
            {choice("forms.prefer-classic", "It opens as usual", "In the view the person last used.")}
            {choice("forms.prefer-app", "It opens as usual and offers the App", "The person chooses.")}
            {choice(OPEN_AS_APP, "It opens as this App", "DNA Calc shows the App alone. Excel shows the worksheets.")}
            <Show when=move || now.get() == OPEN_AS_APP>
                <p>{move || match protected() {
                    Some(true) => "“Show the workbook” asks for the password you set.",
                    Some(false) => "The workbook is protected without a password, so “Show the workbook” opens it at once.",
                    None => "Anyone can choose “Show the workbook” in the menu at the top.",
                }}</p>
                {move || button(session, LOOK_INSIDE, if protected().is_some() { "Remove the protection…" } else { "Ask for a password…" })}
                <p><small>"This is Excel’s Protect Workbook. It keeps people on the App. It hides nothing from someone who wants to read the file."</small></p>
            </Show>
        </section>
    }
}

fn reader_tools(session: Session) -> impl IntoView {
    let prose = NodeRef::<leptos::html::Textarea>::new();
    let link = NodeRef::<leptos::html::Input>::new();
    view! {
        <details class="dna-page-card">
            <summary>"Add text and more"</summary>
            <form on:submit=move |event: leptos::ev::SubmitEvent| {
                event.prevent_default();
                if let Some(text) = prose.get() {
                    let _ = session.run(&Invocation {
                        command: CommandId::new("forms.add-prose"),
                        args: serde_json::json!({
                            "text": text.value(),
                            "bind_selected": link.get().is_some_and(|input| input.checked()),
                        }),
                    });
                }
            }>
                <label>"Text " <textarea node_ref=prose required/></label>
                <label class="dna-page-choice">
                    <input type="checkbox" node_ref=link/>
                    <span>"Show the selected cell’s value at {=value}"</span>
                </label>
                <button type="submit" data-command="forms.add-prose">"Add text"</button>
            </form>
            <div class="dna-page-tools">
                {button(session, "forms.add-range-chart", "Chart of the selected cells")}
                {button(session, "forms.add-excerpt", "Add selected Notebook results")}
                {button(session, "forms.add-scenario-picker", "Add scenario picker")}
            </div>
        </details>
    }
}

fn draft_review(session: Session, draft: Draft) -> AnyView {
    view! {
        <section class="dna-page-card" data-dnacalc="app-draft">
            <h2>"A first page from this workbook"</h2>
            <h3>"Inputs"</h3>
            <ul>
                {draft.candidates.into_iter().map(|candidate| {
                    let address = qualified(session, candidate.at);
                    let reason = match candidate.signal {
                        InputSignal::ValidationList => "Validation list",
                        InputSignal::UnlockedOnProtectedSheet => "Unlocked on protected sheet",
                        InputSignal::LinkedFormControl => "Linked Form Control",
                        InputSignal::NamedValue => "Named, and read by formulas",
                    };
                    let label = candidate.label.filter(|label| !label.trim().is_empty());
                    view! { <li>{label.map(|label| view! { <strong>{label}</strong>" · " })}{address}" · "{reason}</li> }
                }).collect_view()}
            </ul>
            {(!draft.results.is_empty()).then(|| view! {
                <h3>"Results"</h3>
                <ul>
                    {draft.results.into_iter().map(|(at, name)| view! {
                        <li><strong>{name}</strong>" · "{qualified(session, at)}</li>
                    }).collect_view()}
                </ul>
            })}
            <div class="dna-page-tools">
                {button(session, "forms.keep-draft", "Make this page")}
                {button(session, "forms.discard-draft", "Cancel")}
            </div>
        </section>
    }.into_any()
}

fn argument(session: Session, command: &'static str, text: String) {
    let _ = session.run(&Invocation {
        command: CommandId::new(command),
        args: serde_json::Value::String(text),
    });
}
