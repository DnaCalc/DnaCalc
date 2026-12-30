//! Shared JSON-control plus binary-payload framing over [`SkinHost`] and [`Connection`].
//!
//! Used by the native carriers (WebView2 in `dna-calc-desktop` and loopback WebSocket in
//! `dnacalc serve`) so every level-1 carrier speaks the exact `calc_skin::Envelope` schema
//! (`schema: 1`) and binary tile publication format that `calc_skin::decode` expects.

use crate::{Connection, SkinHost};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, WorkBudget, blank_package};
use calc_skin::{Envelope, Message, Origin, Packet, Refusal, ViewId, WritePolicy, decode};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Bridge handshake sent by `desktop-bridge.js` when the page creates a level-1 skin worker.
pub const SKIN_HANDSHAKE: &str = "hello:skin-v1";

/// Whether `text` carries a level-1 `calc_skin` control envelope header (`{"schema": <u32>, ...}`).
/// A text without a `schema` field (the old page's protocol, `id` and `request`) is not a skin envelope.
pub fn is_skin_control(text: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Header {
        #[allow(dead_code)]
        schema: u32,
    }
    serde_json::from_str::<Header>(text).is_ok()
}

fn encode_envelope(envelope: &Envelope) -> String {
    serde_json::to_string(envelope).unwrap_or_else(|error| {
        serde_json::to_string(&Envelope::new(
            envelope.request,
            Message::Failure(Refusal::Transport(error.to_string())),
        ))
        .expect("transport failure envelope always encodes")
    })
}

/// One level-1 workbook connection framed as `(control_json, Option<bytes>)` pairs.
pub struct WireSession {
    host: SkinHost,
    port: Connection,
}

impl WireSession {
    /// Opens a fresh blank workbook with `options`' regional settings and the interactive calculation budget.
    pub fn open_blank(options: HostOptions) -> Result<Self, Refusal> {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(blank_package())),
            &OpenPolicy::default(),
            options,
        )
        .map_err(|error| Refusal::Excel {
            reason: format!("{error:?}"),
        })?;
        session.set_calculation_budget(WorkBudget::evaluations(64));
        Ok(Self::new(session))
    }

    /// Opens a blank workbook in `runtime`, which issues its workbook id (returned), and attaches this connection to
    /// it, so a process with one runtime (`dnacalc serve`) holds every tab's workbook there (HOST_LAYERS 4.9).
    /// The workbook takes the runtime's regional settings.
    pub fn open_blank_in(runtime: Rc<calc_host::automation::HostRuntime>) -> Result<(Self, u64), Refusal> {
        let options = runtime.regional_options();
        Self::open_blank_in_with(runtime, options)
    }

    /// As [`Self::open_blank_in`], with the workbook's regional settings and other open options from
    /// `options`; a workbook this connection opens later keeps the same regional settings.
    pub fn open_blank_in_with(
        runtime: Rc<calc_host::automation::HostRuntime>,
        options: HostOptions,
    ) -> Result<(Self, u64), Refusal> {
        use calc_host::portability::{HostKind, HostProfile};
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(blank_package())),
            &OpenPolicy::default(),
            options,
        )
        .map_err(|error| Refusal::Excel { reason: format!("{error:?}") })?;
        session.set_calculation_budget(WorkBudget::evaluations(64));
        // A new connection's macro mode is Off, and its workbook's outside reach with it (dc-psyfa).
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(calc_skin::MacroSecurity::default()));
        let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
        let host = SkinHost::attach(runtime, workbook, false, HostProfile::new(HostKind::local()))
            .ok_or_else(|| Refusal::Excel { reason: "the runtime did not hold the new workbook".into() })?;
        Ok((Self::from_host(host), workbook))
    }

    /// Wraps an already-opened [`HostSession`] with the model clock enabled.
    pub fn new(session: HostSession) -> Self {
        Self::from_host(SkinHost::new(session))
    }

    /// The same workbook for a page that takes the place of this one's, which is gone.
    #[must_use]
    pub fn for_next_page(self) -> Self {
        let Self { host, port } = self;
        drop(port);
        Self::from_host(host)
    }

    /// Connects a primary Classic-origin user port to `host` with the model clock enabled.
    pub fn from_host(host: SkinHost) -> Self {
        host.enable_model_clock();
        let port = host.connect(
            Origin::User {
                view: ViewId("classic".into()),
            },
            WritePolicy::Commit,
        );
        Self { host, port }
    }

    /// Settles this build's own contract version on the connection, as a page's Hello would; see
    /// [`Connection::welcome`].
    pub fn welcome(&self) -> Result<calc_skin::WorkbookReply, Refusal> {
        self.port.welcome()
    }

    /// Accesses the underlying [`SkinHost`] for native session hooks.
    pub fn host(&self) -> &SkinHost {
        &self.host
    }

    /// Handles one text control message and optional binary payload, returning the reply and
    /// any ready frame/tile packets in wire order. A macro that waits at a prompt has its reply
    /// among the packets of a later call, when it has ended.
    pub fn handle_text(&self, control: &str, bytes: Option<Vec<u8>>) -> Vec<(String, Option<Vec<u8>>)> {
        let reply = match decode(control.as_bytes(), bytes) {
            Ok(packet) => self.port.handle_later(packet),
            Err(reason) => Some(Packet {
                envelope: Envelope::new(0, Message::Failure(reason)),
                bytes: None,
            }),
        };
        let mut out: Vec<_> = reply.map(|reply| (encode_envelope(&reply.envelope), reply.bytes)).into_iter().collect();
        out.extend(self.drain_packets());
        out
    }

    /// Drains ready frames and binary tile batches as `(control_json, Option<bytes>)` pairs.
    pub fn drain_packets(&self) -> Vec<(String, Option<Vec<u8>>)> {
        match self.port.next_packets() {
            Ok(packets) => packets
                .into_iter()
                .map(|Packet { envelope, bytes }| (encode_envelope(&envelope), bytes))
                .collect(),
            Err(reason) => vec![(
                encode_envelope(&Envelope::new(0, Message::Failure(reason))),
                None,
            )],
        }
    }

    /// Advances one host calculation slice; returns whether more work remains.
    pub fn advance(&self) -> bool {
        self.host.advance()
    }

    /// Advances the calculation by at most `formulas` evaluations; returns whether more work remains.
    pub fn advance_at_most(&self, formulas: usize) -> bool {
        self.host.advance_at_most(formulas)
    }

    /// Advances the local model clock by `elapsed`; returns whether any RTD value changed.
    pub fn advance_model_clock(&self, elapsed: Duration) -> bool {
        self.host.advance_model_clock(elapsed)
    }

    /// Whether an update is ready even when calculation and the model clock are idle.
    pub fn has_pending_frame(&self) -> bool {
        self.port.has_pending_frame()
    }

    /// Drives the model clock and one step of the calculation, of at most `formulas` evaluations ([`crate::Pace`]), and
    /// publishes ready frame or tile packets.
    pub fn tick(&self, elapsed: Duration, formulas: usize) -> Vec<(String, Option<Vec<u8>>)> {
        let ticked = self.host.advance_model_clock(elapsed);
        let calculating = ticked || self.host.has_pending_calculation();
        if calculating {
            self.host.advance_at_most(formulas);
        }
        if calculating || self.has_pending_frame() {
            self.drain_packets()
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key};
    use calc_skin::{Budget, Interest, WorkbookQuery, WorkbookReply, WorkbookRequest, WorkbookSummary};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn wire_session_emits_schema_stamped_replies_tiles_and_frames() {
        let wire = WireSession::open_blank(HostOptions::default()).unwrap();
        wire.welcome().unwrap();
        let budget = Budget {
            cells: 1024,
            nodes: 1024,
            edges: 1024,
            bytes: 256 * 1024,
            millis: 1000,
        };
        let ask = serde_json::to_string(&Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::Ask {
                query: WorkbookQuery::Summary,
                budget: budget.clone(),
            }),
        ))
        .unwrap();
        assert!(is_skin_control(&ask));
        assert!(!is_skin_control(r#"{"id":1,"request":"Ping"}"#));
        let out = wire.handle_text(&ask, None);
        let first = decode(out[0].0.as_bytes(), out[0].1.clone()).unwrap();
        assert_eq!(first.envelope.schema, calc_skin::SCHEMA_VERSION);
        let summary: WorkbookSummary = match first.envelope.message {
            Message::WorkbookReply(WorkbookReply::Answer(answer)) => {
                serde_json::from_value(answer.body).unwrap()
            }
            other => panic!("expected Summary answer, got {other:?}"),
        };
        let sheet = summary.sheets[0].sheet;
        let watch = serde_json::to_string(&Envelope::new(
            2,
            Message::WorkbookRequest(WorkbookRequest::Watch {
                query: WorkbookQuery::Cells {
                    interest: Interest::Area(Area(
                        Key(sheet.0, sheet.1, 1, 1),
                        Key(sheet.0, sheet.1, 4, 4),
                    )),
                },
                budget,
            }),
        ))
        .unwrap();
        let packets: Vec<Packet> = wire
            .handle_text(&watch, None)
            .into_iter()
            .map(|(control, bytes)| decode(control.as_bytes(), bytes).unwrap())
            .collect();
        assert!(packets.iter().any(|p| matches!(
            p.envelope.message,
            Message::WorkbookReply(WorkbookReply::Watching(_))
        )));
        assert!(packets.iter().any(|p| matches!(
            p.envelope.message,
            Message::Tile(_)
        ) && p.bytes.as_ref().is_some_and(|b| !b.is_empty())));
        assert!(packets.iter().any(|p| matches!(p.envelope.message, Message::Frame(_))));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn wire_session_publishes_application_view_events_while_idle() {
        use calc_host::automation::{Actor, AppCommand, ViewCommand};
        use calc_host::value::{CellKey, Selection};
        use calc_skin::{Event, SelectionCause};

        let runtime = calc_host::automation::HostRuntime::new();
        let (wire, workbook) = WireSession::open_blank_in(runtime.clone()).unwrap();
        wire.welcome().unwrap();
        let sheet = wire.host().with_session(SelectionCause::Open, |session| session.host().sheets()[0].id());
        let target = CellKey::new(sheet, 3, 2).unwrap();
        assert!(!wire.drain_packets().is_empty());
        runtime.execute_app(Actor::Face, AppCommand::SetStatusBar(Some("Waiting for a selection".into()))).unwrap();
        runtime.execute_view(Actor::Face, ViewCommand::Select {
            workbook,
            window: 1,
            selection: Selection::cell(target),
        }).unwrap();
        assert!(!wire.host().has_pending_calculation());
        let frames: Vec<_> = wire.tick(Duration::ZERO, 64).into_iter().filter_map(|(control, bytes)| {
            match decode(control.as_bytes(), bytes).unwrap().envelope.message {
                Message::Frame(frame) => Some(frame),
                _ => None,
            }
        }).collect();
        assert_eq!(frames.len(), 1);
        assert!(frames[0].events.iter().any(|event| matches!(event,
            Event::StatusBar { text: Some(text) } if text == "Waiting for a selection")));
        assert!(frames[0].events.iter().any(|event| matches!(event,
            Event::Selection { selection, .. } if selection.active == Some(Key::of(target)))));
        assert!(wire.tick(Duration::ZERO, 64).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn wire_session_wraps_bad_input_in_schema_stamped_failure() {
        let wire = WireSession::open_blank(HostOptions::default()).unwrap();
        let out = wire.handle_text("{\"not\":\"valid\"}", None);
        let packet = decode(out[0].0.as_bytes(), out[0].1.clone()).unwrap();
        assert_eq!(packet.envelope.schema, calc_skin::SCHEMA_VERSION);
        assert!(matches!(packet.envelope.message, Message::Failure(Refusal::Transport(_))));
    }
}
