//! Host surfaces over packets (UI_PLAN U0.02, dc-yxxe8): each family opens on its connection and is settled
//! once; what should not resume a caller does not.

use calc_host::automation::{Actor, AppCommand};
use calc_host::value::{CellKey, Selection as HostSelection};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, blank_package};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost, SurfaceOutcome, SurfaceSpec};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

fn workbook() -> (SkinHost, Sheet) {
    let session =
        HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), HostOptions::default())
            .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    (SkinHost::new(session), sheet)
}

fn page(host: &SkinHost) -> Connection {
    let page = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    assert!(matches!(send(&page, Envelope::hello(1).message), Message::WorkbookReply(WorkbookReply::Welcome { .. })));
    page
}

fn send(page: &Connection, message: Message) -> Message {
    page.handle(Packet { envelope: Envelope::new(7, message), bytes: None }).envelope.message
}

/// What the host has for the page now: its surface messages, and whether a frame came with them.
fn published(page: &Connection) -> (Vec<SurfaceMessage>, bool) {
    let mut frame = false;
    let mut surfaces = Vec::new();
    for packet in page.next_packets().unwrap() {
        match packet.envelope.message {
            Message::Surface(message) => {
                assert_eq!(packet.envelope.request, 0);
                assert!(!frame, "surface messages go ahead of the frame");
                surfaces.push(message);
            }
            Message::Frame(_) => frame = true,
            _ => {}
        }
    }
    (surfaces, frame)
}

fn opened(page: &Connection) -> SurfaceRequest {
    match published(page).0.as_slice() {
        [SurfaceMessage::Open(request)] => request.clone(),
        other => panic!("expected one opened surface, got {other:?}"),
    }
}

fn answer(page: &Connection, surface: &SurfaceRequest, answer: SurfaceAnswer) -> Message {
    let SurfaceRequest { id, incarnation, revision, .. } = *surface;
    send(page, Message::WorkbookRequest(WorkbookRequest::AnswerSurface { id, incarnation, revision, answer }))
}

/// Give the host a file the person chose for the file prompt `surface`.
fn grant(page: &Connection, surface: &SurfaceRequest, name: &str) -> GrantedFile {
    let SurfaceRequest { id, incarnation, revision, .. } = *surface;
    let message = Message::WorkbookRequest(WorkbookRequest::GrantFile { id, incarnation, revision, name: name.into() });
    match page.handle(Packet { envelope: Envelope::new(7, message), bytes: Some(vec![1]) }).envelope.message {
        Message::WorkbookReply(WorkbookReply::Granted(file)) => file,
        other => panic!("{other:?}"),
    }
}

fn input(page: &Connection, surface: &SurfaceRequest, input: SurfaceInput) -> Message {
    let SurfaceRequest { id, incarnation, revision, .. } = *surface;
    send(page, Message::WorkbookRequest(WorkbookRequest::SurfaceInput { id, incarnation, revision, input }))
}

fn refused(id: SurfaceId, why: SurfaceFault) -> Message {
    Message::Failure(Refusal::SurfaceRefused { id, why })
}

const ACCEPTED: Message = Message::WorkbookReply(WorkbookReply::Accepted);

type Outcomes = Rc<RefCell<Vec<SurfaceOutcome>>>;

/// Open `body` for a macro and record every time its caller is resumed.
fn open(host: &SkinHost, modal: bool, parent: Option<SurfaceId>, body: SurfaceBody) -> (Result<SurfaceId, Refusal>, Outcomes) {
    let outcomes = Outcomes::default();
    let seen = outcomes.clone();
    let spec = SurfaceSpec {
        connection: None,
        parent,
        owner: SurfaceOwner::Macro { procedure: "Module1.Ask".into() },
        modal,
        body,
    };
    (host.open_surface(spec, move |outcome| seen.borrow_mut().push(outcome)), outcomes)
}

fn msgbox() -> SurfaceBody {
    SurfaceBody::Prompt(Prompt::MsgBox {
        title: Some("Stock".into()),
        text: "Reorder now?".into(),
        buttons: MsgBoxButtons::YesNoCancel,
        icon: Some(MsgBoxIcon::Question),
        default_button: 2,
        help: None,
    })
}

fn form(instance: u64) -> SurfaceBody {
    SurfaceBody::Form(Form {
        instance,
        form: "OrderForm".into(),
        caption: "Order".into(),
        bounds: SurfaceBounds::default(),
        controls: vec![FormControl {
            id: "Quantity".into(),
            kind: "TextBox".into(),
            props: BTreeMap::new(),
            value: Some(SurfaceValue::Text("1".into())),
            tab_index: Some(0),
        }],
        focus: Some("Quantity".into()),
    })
}

fn contribution(generation: u64) -> SurfaceBody {
    SurfaceBody::Contribution(Contribution {
        provider: "acme.addin".into(),
        generation,
        placement: ContributionPlacement::Ribbon,
        controls: vec![ContributedControl {
            id: "refresh".into(),
            kind: "button".into(),
            props: BTreeMap::from([("label".to_owned(), SurfaceValue::Text(format!("Refresh {generation}")))]),
            action: Some(ActionToken("t-1".into())),
            children: Vec::new(),
        }],
    })
}

fn pane() -> SurfaceBody {
    SurfaceBody::Pane(Pane {
        instance: 1,
        provider: "acme.addin".into(),
        title: "Prices".into(),
        side: PaneSide::Right,
        size: 320.0,
        content: ContentHandle("acme.addin/prices".into()),
        visible: true,
        focus: false,
    })
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn each_family_that_takes_one_answer_crosses_and_resumes_its_caller_once() {
    let (host, sheet) = workbook();
    let page = page(&host);
    published(&page);
    let stamp = page.ask(WorkbookQuery::Summary, Budget { cells: 9, nodes: 9, edges: 9, bytes: 99_999, millis: 999 }).unwrap().stamp;
    let job = ServiceJob { id: 4, stamp };
    let range = SourceRef::Cells { sheet, areas: vec![Area(Key(sheet.0, sheet.1, 2, 2), Key(sheet.0, sheet.1, 3, 3))] };
    let cases: Vec<(SurfaceBody, SurfaceAnswer)> = vec![
        (msgbox(), SurfaceAnswer::Button(7)),
        (
            SurfaceBody::Prompt(Prompt::InputBox {
                title: None,
                prompt: "Name".into(),
                default: "Ada".into(),
                position: Some(PromptPosition { left: 100.0, top: 200.0 }),
                help: Some(HelpTopic { file: "book.chm".into(), context: 12 }),
            }),
            // Empty text is an answer, and not the same one as Cancel.
            SurfaceAnswer::Value(PromptValue::Text(String::new())),
        ),
        (
            SurfaceBody::Prompt(Prompt::ApplicationInput {
                title: None,
                prompt: "Pick".into(),
                default: Some(PromptValue::Number(2.0)),
                position: None,
                help: None,
                type_mask: 8 | 1,
            }),
            SurfaceAnswer::Value(PromptValue::Range(range)),
        ),
        (
            SurfaceBody::FilePrompt(FilePrompt {
                kind: FileKind::Open,
                filters: vec![FileFilter { label: "Workbooks".into(), patterns: vec!["*.xlsx".into(), "*.xlsm".into()] }],
                filter_index: 1,
                suggested_name: None,
                multi_select: true,
                title: Some("Open prices".into()),
            }),
            // The host names a file it was given. A handle it never gave out opens nothing.
            SurfaceAnswer::Files(vec![
                GrantedFile { handle: "h-1".into(), name: "a.xlsx".into() },
                GrantedFile { handle: "h-2".into(), name: "b.xlsx".into() },
            ]),
        ),
        (
            SurfaceBody::Alert(Alert {
                text: "Replace the file?".into(),
                choices: vec![AlertChoice { code: 6, label: "Yes".into() }, AlertChoice { code: 7, label: "No".into() }],
                default: 7,
                reason: "overwrite".into(),
                opens: None,
            }),
            SurfaceAnswer::Choice(6),
        ),
        (form(1), SurfaceAnswer::Closed),
        (
            SurfaceBody::Service(Service::MeasureText {
                job,
                runs: vec![TextRun { text: "Total".into(), font: "Calibri".into(), size: 11.0, bold: true, italic: false }],
                wrap_width: None,
            }),
            SurfaceAnswer::Service(ServiceOutcome::Measured { width: 29.5, height: 15.0, lines: 1 }),
        ),
    ];
    for (body, mut reply) in cases {
        let (id, outcomes) = open(&host, true, None, body.clone());
        let surface = opened(&page);
        assert_eq!(Ok(surface.id), id);
        assert_eq!((surface.body.clone(), surface.revision, surface.window, surface.workbook), (body, 1, 1, stamp.workbook));
        assert_eq!(surface.owner, SurfaceOwner::Macro { procedure: "Module1.Ask".into() });
        if let SurfaceAnswer::Files(files) = &mut reply {
            let invented = answer(&page, &surface, SurfaceAnswer::Files(files.clone()));
            assert!(matches!(invented, Message::Failure(_)), "{invented:?}");
            for file in files {
                *file = grant(&page, &surface, &file.name);
            }
        }
        assert!(outcomes.borrow().is_empty());
        assert_eq!(answer(&page, &surface, reply.clone()), ACCEPTED);
        assert_eq!(*outcomes.borrow(), [SurfaceOutcome::Answered(reply.clone())]);
        // A second answer finds no surface and resumes nothing.
        assert_eq!(answer(&page, &surface, reply), refused(surface.id, SurfaceFault::Unknown));
        assert_eq!(outcomes.borrow().len(), 1);
        assert!(host.open_surfaces().is_empty());
    }

    // Printing is a capability of the host's platform: without it the caller is told at once.
    let printing = page.capabilities().supported.contains(&Capability::Printing);
    let (print, _) = open(&host, true, None, SurfaceBody::Service(Service::Print { job, areas: Vec::new(), copies: 1 }));
    match printing {
        true => assert_eq!(answer(&page, &opened(&page), SurfaceAnswer::Service(ServiceOutcome::Printed { pages: 1 })), ACCEPTED),
        false => assert_eq!(print, Err(Refusal::NotAvailableHere { capability: Capability::Printing, route: None })),
    }
    // A job's inputs are bounded.
    let runs = vec![TextRun { text: "x".into(), font: "Calibri".into(), size: 11.0, bold: false, italic: false }; Service::MAX_INPUTS + 1];
    let (unbounded, _) = open(&host, true, None, SurfaceBody::Service(Service::MeasureText { job, runs, wrap_width: None }));
    assert!(matches!(unbounded, Err(Refusal::Invalid { .. })));
    assert!(published(&page).0.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_does_not_fit_is_stale_or_comes_from_elsewhere_resumes_nothing() {
    let (host, _) = workbook();
    let page = page(&host);
    let other = page_of_another(&host);
    published(&page);
    let (_, outcomes) = open(&host, true, None, msgbox());
    let surface = opened(&page);

    // Text for a MsgBox, and a button it does not show.
    assert_eq!(answer(&page, &surface, SurfaceAnswer::Value(PromptValue::Text("yes".into()))), refused(surface.id, SurfaceFault::WrongType));
    assert_eq!(answer(&page, &surface, SurfaceAnswer::Button(1)), refused(surface.id, SurfaceFault::WrongType));
    // Live input for a surface that takes one answer.
    assert_eq!(input(&page, &surface, SurfaceInput::Closed), refused(surface.id, SurfaceFault::WrongType));
    // Another revision, another runtime.
    let stale = SurfaceRequest { revision: surface.revision + 1, ..surface.clone() };
    assert_eq!(answer(&page, &stale, SurfaceAnswer::Button(6)), refused(surface.id, SurfaceFault::Stale));
    let elsewhere = SurfaceRequest { incarnation: surface.incarnation + 1, ..surface.clone() };
    assert_eq!(answer(&page, &elsewhere, SurfaceAnswer::Button(6)), refused(surface.id, SurfaceFault::Stale));
    // Another connection: the page of another window, or an agent.
    assert_eq!(answer(&other, &surface, SurfaceAnswer::Button(6)), refused(surface.id, SurfaceFault::Foreign));
    // A surface that was never opened.
    let unknown = SurfaceRequest { id: SurfaceId(99), ..surface.clone() };
    assert_eq!(answer(&page, &unknown, SurfaceAnswer::Button(6)), refused(SurfaceId(99), SurfaceFault::Unknown));
    assert!(outcomes.borrow().is_empty());
    assert!(published(&other).0.is_empty(), "a surface is sent to its own connection only");

    assert_eq!(answer(&page, &surface, SurfaceAnswer::Button(6)), ACCEPTED);
    assert_eq!(*outcomes.borrow(), [SurfaceOutcome::Answered(SurfaceAnswer::Button(6))]);

    // Application.InputBox takes only the kinds of value its Type allows.
    let numbers = SurfaceBody::Prompt(Prompt::ApplicationInput {
        title: None, prompt: "How many".into(), default: None, position: None, help: None, type_mask: 1,
    });
    let (_, outcomes) = open(&host, true, None, numbers);
    let surface = opened(&page);
    assert_eq!(answer(&page, &surface, SurfaceAnswer::Value(PromptValue::Text("two".into()))), refused(surface.id, SurfaceFault::WrongType));
    assert_eq!(answer(&page, &surface, SurfaceAnswer::Value(PromptValue::Number(2.0))), ACCEPTED);
    assert_eq!(outcomes.borrow().len(), 1);
}

fn page_of_another(host: &SkinHost) -> Connection {
    let other = host.connect(Origin::Agent { agent: "a".into(), proposal: "p".into() }, WritePolicy::Propose);
    send(&other, Envelope::hello(1).message);
    other
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn only_the_top_modal_surface_and_what_it_opened_are_admitted() {
    let (host, _) = workbook();
    let page = page(&host);
    published(&page);
    let (_, pane_outcomes) = open(&host, false, None, pane());
    let pane = opened(&page);
    let (form_id, form_outcomes) = open(&host, true, None, form(1));
    let form = opened(&page);
    let handled = Rc::new(RefCell::new(Vec::new()));
    let seen = handled.clone();
    assert!(host.on_surface_input(form.id, move |input| seen.borrow_mut().push(input)));

    // The form's event handler raises a prompt, and that prompt another.
    let (_, first_outcomes) = open(&host, true, form_id.ok(), msgbox());
    let first = opened(&page);
    assert_eq!(first.parent, Some(form.id));
    let (_, second_outcomes) = open(&host, true, Some(first.id), msgbox());
    let second = opened(&page);

    // Below the top modal surface nothing is taken: not the form's close, not the prompt under it, not the pane.
    assert_eq!(answer(&page, &form, SurfaceAnswer::Closed), refused(form.id, SurfaceFault::NotTop));
    assert_eq!(answer(&page, &first, SurfaceAnswer::Button(6)), refused(first.id, SurfaceFault::NotTop));
    assert_eq!(input(&page, &pane, SurfaceInput::Pane(PaneOutcome::Hidden)), refused(pane.id, SurfaceFault::NotTop));
    assert!(first_outcomes.borrow().is_empty() && form_outcomes.borrow().is_empty());

    assert_eq!(answer(&page, &second, SurfaceAnswer::Button(2)), ACCEPTED);
    assert_eq!(answer(&page, &first, SurfaceAnswer::Button(7)), ACCEPTED);
    assert_eq!(*second_outcomes.borrow(), [SurfaceOutcome::Answered(SurfaceAnswer::Button(2))]);
    assert_eq!(*first_outcomes.borrow(), [SurfaceOutcome::Answered(SurfaceAnswer::Button(7))]);

    // The form is the top again: its events reach its owner in order, and its close ends it.
    let typed = SurfaceInput::Form { control: "Quantity".into(), event: "Change".into(), value: Some(SurfaceValue::Text("12".into())), sequence: 1 };
    assert_eq!(input(&page, &form, typed.clone()), ACCEPTED);
    assert_eq!(*handled.borrow(), [typed]);
    assert_eq!(input(&page, &pane, SurfaceInput::Pane(PaneOutcome::Hidden)), refused(pane.id, SurfaceFault::NotTop));
    assert_eq!(answer(&page, &form, SurfaceAnswer::Closed), ACCEPTED);
    assert_eq!(*form_outcomes.borrow(), [SurfaceOutcome::Answered(SurfaceAnswer::Closed)]);

    // With no modal surface open the pane takes input again.
    assert_eq!(input(&page, &pane, SurfaceInput::Pane(PaneOutcome::Resized { size: 400.0 })), ACCEPTED);
    assert!(pane_outcomes.borrow().is_empty());
    assert!(published(&page).0.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn what_persists_is_patched_takes_input_and_is_sent_again_to_a_page_that_attaches() {
    let (host, _) = workbook();
    let page = page(&host);
    published(&page);

    // A modeless form: patched by its owner, with input for the state before the patch refused as stale.
    let (form_id, form_outcomes) = open(&host, false, None, form(2));
    let shown = opened(&page);
    let patch = SurfacePatch::Form {
        caption: Some("Order 12".into()),
        controls: vec![FormControl { id: "Total".into(), kind: "Label".into(), props: BTreeMap::new(), value: Some(SurfaceValue::Number(48.0)), tab_index: None }],
        removed: Vec::new(),
        focus: Some("Total".into()),
        visible: None,
    };
    assert_eq!(host.update_surface(shown.id, patch.clone()), Ok(2));
    assert_eq!(
        published(&page).0,
        [SurfaceMessage::Update { id: shown.id, incarnation: shown.incarnation, revision: 2, patch }]
    );
    let click = SurfaceInput::Form { control: "Total".into(), event: "Click".into(), value: None, sequence: 1 };
    assert_eq!(input(&page, &shown, click.clone()), refused(shown.id, SurfaceFault::Stale));
    let current = SurfaceRequest { revision: 2, ..shown.clone() };
    assert_eq!(input(&page, &current, click), ACCEPTED);
    // A pane patch does not fit a form.
    let wrong = SurfacePatch::Pane { title: None, size: Some(1.0), visible: None, focus: None };
    assert_eq!(host.update_surface(shown.id, wrong), Err(Refusal::SurfaceRefused { id: shown.id, why: SurfaceFault::WrongType }));

    // A contribution: invoked by its token, and replaced by the provider's next generation.
    let (_, _) = open(&host, false, None, contribution(1));
    let first = opened(&page);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let seen = invoked.clone();
    host.on_surface_input(first.id, move |input| seen.borrow_mut().push(input));
    let invoke = SurfaceInput::Invoke { action: ActionToken("t-1".into()), how: Invocation::Toggle(true) };
    assert_eq!(input(&page, &first, invoke.clone()), ACCEPTED);
    assert_eq!(*invoked.borrow(), [invoke]);
    let (_, _) = open(&host, false, None, contribution(2));
    let (messages, _) = published(&page);
    assert!(matches!(&messages[..], [
        SurfaceMessage::Cancel { id, reason: SurfaceEnd::Closed, .. },
        SurfaceMessage::Open(SurfaceRequest { body: SurfaceBody::Contribution(Contribution { generation: 2, .. }), .. }),
    ] if *id == first.id), "{messages:?}");

    // A prompt is waiting when the page reloads. The new client is sent what persists, as it now stands, and
    // not the prompt: its caller is told the view is gone, once, and no answer can come later.
    let (_, prompt_outcomes) = open(&host, true, None, msgbox());
    let prompt = opened(&page);
    send(&page, Envelope::hello(1).message);
    assert_eq!(*prompt_outcomes.borrow(), [SurfaceOutcome::Ended(SurfaceEnd::Disconnected)]);
    let (messages, _) = published(&page);
    let bodies: Vec<_> = messages
        .iter()
        .map(|message| match message {
            SurfaceMessage::Open(request) => (request.id, request.revision, request.body.generation().map(|(_, generation)| generation)),
            other => panic!("expected an open surface, got {other:?}"),
        })
        .collect();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0], (shown.id, 2, None));
    assert_eq!(bodies[1].2, Some(2));
    let SurfaceMessage::Open(SurfaceRequest { body: SurfaceBody::Form(again), .. }) = &messages[0] else { panic!("a form") };
    assert_eq!((again.caption.as_str(), again.controls.len(), again.focus.as_deref()), ("Order 12", 2, Some("Total")));
    assert_eq!(answer(&page, &prompt, SurfaceAnswer::Button(6)), refused(prompt.id, SurfaceFault::Unknown));
    assert_eq!(prompt_outcomes.borrow().len(), 1);

    // The person closes the form; the provider unloads and its contribution goes.
    assert_eq!(input(&page, &current, SurfaceInput::Closed), ACCEPTED);
    assert_eq!(*form_outcomes.borrow(), [SurfaceOutcome::Answered(SurfaceAnswer::Closed)]);
    assert_eq!(Ok(shown.id), form_id);
    let (_, by_provider) = {
        let outcomes = Outcomes::default();
        let seen = outcomes.clone();
        let spec = SurfaceSpec {
            connection: Some(page.id()),
            parent: None,
            owner: SurfaceOwner::Provider { provider: "acme.addin".into() },
            modal: false,
            body: pane(),
        };
        (host.open_surface(spec, move |outcome| seen.borrow_mut().push(outcome)).unwrap(), outcomes)
    };
    published(&page);
    assert_eq!(host.unload_provider("acme.addin"), 1);
    assert_eq!(*by_provider.borrow(), [SurfaceOutcome::Ended(SurfaceEnd::ProviderUnloaded)]);
    assert!(matches!(published(&page).0[..], [SurfaceMessage::Cancel { reason: SurfaceEnd::ProviderUnloaded, .. }]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn closing_during_a_wait_unblocks_the_caller_once_even_with_screen_updating_off() {
    let (host, sheet) = workbook();
    let page = page(&host);
    published(&page);
    host.runtime().execute_app(Actor::Face, AppCommand::SetScreenUpdating(false)).unwrap();
    // The macro moves the selection: painting, so the frame that shows it is held (status text is not, dc-20efh).
    let at = CellKey::new(sheet.id(), 3, 2).unwrap();
    host.with_session(SelectionCause::Macro { procedure: "Module1.Ask".into() }, |session| {
        assert!(session.dispatch(SkinIntent::Select(HostSelection::cell(at))).accepted());
    });

    // Frames are held while screen updating is off. The prompt and its withdrawal pass.
    let (id, withdrawn) = open(&host, true, None, msgbox());
    let id = id.unwrap();
    let (messages, frame) = published(&page);
    assert!(matches!(&messages[..], [SurfaceMessage::Open(_)]) && !frame, "{messages:?} frame={frame}");
    assert!(host.end_surface(id, SurfaceEnd::Cancelled));
    assert!(!host.end_surface(id, SurfaceEnd::Cancelled));
    let (messages, frame) = published(&page);
    assert!(matches!(&messages[..], [SurfaceMessage::Cancel { reason: SurfaceEnd::Cancelled, .. }]) && !frame);
    assert_eq!(*withdrawn.borrow(), [SurfaceOutcome::Ended(SurfaceEnd::Cancelled)]);

    // An answer passes too, and resumes the caller while frames stay held.
    let (_, answered) = open(&host, true, None, msgbox());
    let surface = opened(&page);
    assert_eq!(answer(&page, &surface, SurfaceAnswer::Button(2)), ACCEPTED);
    assert_eq!(answered.borrow().len(), 1);

    // The page opens another workbook during a wait.
    let (_, replaced) = open(&host, true, None, msgbox());
    let waiting = opened(&page);
    let reopened = page.handle(Packet {
        envelope: Envelope::new(3, Message::WorkbookRequest(WorkbookRequest::Open { name: "Other.xlsx".into() })),
        bytes: Some(blank_package()),
    });
    assert!(matches!(reopened.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
    assert_eq!(*replaced.borrow(), [SurfaceOutcome::Ended(SurfaceEnd::WorkbookReplaced)]);
    assert!(published(&page).0.iter().any(|message| matches!(message,
        SurfaceMessage::Cancel { id, reason: SurfaceEnd::WorkbookReplaced, .. } if *id == waiting.id)));

    // The page goes away during a wait.
    host.runtime().execute_app(Actor::Face, AppCommand::SetScreenUpdating(false)).unwrap();
    let (_, closed) = open(&host, true, None, msgbox());
    let (_, nested) = open(&host, true, host.open_surfaces().last().map(|surface| surface.id), msgbox());
    drop(page);
    assert_eq!(*closed.borrow(), [SurfaceOutcome::Ended(SurfaceEnd::Disconnected)]);
    assert_eq!(*nested.borrow(), [SurfaceOutcome::Ended(SurfaceEnd::Disconnected)]);
    assert!(host.open_surfaces().is_empty());
    // With no page that speaks surfaces left, a caller is refused at once.
    assert!(matches!(open(&host, true, None, msgbox()).0, Err(Refusal::NotNegotiated { .. })));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_client_that_did_not_negotiate_surfaces_is_never_sent_one() {
    let (host, _) = workbook();
    // A 1.0 page, and a 1.1 page that did not list the feature.
    for (minor, features) in [(0, vec![SURFACES.to_owned()]), (CONTRACT_MINOR, Vec::new())] {
        let older = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let hello = Message::WorkbookRequest(WorkbookRequest::Hello { major: CONTRACT_MAJOR, minor, features });
        assert!(matches!(send(&older, hello), Message::WorkbookReply(WorkbookReply::Welcome { .. })));
        let (refused, outcomes) = open(&host, true, None, msgbox());
        assert_eq!(refused, Err(Refusal::NotNegotiated { what: "Message::Surface".into(), minor: 1, feature: Some(SURFACES.into()) }));
        assert!(outcomes.borrow().is_empty());
        assert!(published(&older).0.is_empty());
        // And it may not send one: the request is refused before it reaches the surfaces.
        let stray = WorkbookRequest::AnswerSurface { id: SurfaceId(1), incarnation: 1, revision: 1, answer: SurfaceAnswer::Cancelled };
        assert!(matches!(send(&older, Message::WorkbookRequest(stray)), Message::Failure(Refusal::NotNegotiated { .. })));
    }

    // A page that speaks them, on the same host, is the one a caller without a connection reaches.
    let newer = page(&host);
    let (id, _) = open(&host, true, None, msgbox());
    assert_eq!(Ok(opened(&newer).id), id);
}
