//! The page's text and optional bytes, shared by browser and desktop worker transports.

use crate::server::Server;
use crate::wire::{self, AddinList, Event, FromServer, Reply, Request, ToServer};

pub struct PageMessage {
    message: ToServer,
    bytes: Option<Vec<u8>>,
}

/// VBA's message for a macro started while VBA is stopped in the debugger, in a message box
/// titled [`BREAK_MODE_TITLE`] with OK and Help (Excel 16.0 build 20625, dba1's VBE answer D3 a).
pub const BREAK_MODE: &str = "Can't execute code in break mode";
/// The title of VBA's message box.
pub const BREAK_MODE_TITLE: &str = "Microsoft Visual Basic for Applications";
/// The answer to any other request from the page while VBA is stopped in the debugger.
pub const VBA_STOPPED: &str = "VBA is stopped in the debugger: continue or reset it there";
/// The answer to an entry while VBA is stopped inside a calculation, where Excel ignores typing
/// (dba1 D1 b), or with no project to take it (dc-dkxbo).
pub const VBA_STOPPED_IN_CALCULATION: &str =
    "VBA is stopped inside a calculation: continue or reset it in the debugger before editing";

pub enum DesktopCommand<'a> {
    OpenStartupFile,
    ChooseWorkbook,
    Addin(AddinCommand<'a>),
    /// Debug VBA on or off ([`Request::SetVbaDebugging`]).
    VbaDebugging(bool),
}

pub enum AddinCommand<'a> {
    List,
    Choose,
    Load(&'a str),
    LoadVba(&'a str, dna_calc_model::MacroSecurity),
    RibbonAction(&'a str, &'a str, &'a wire::AddinRibbonAction),
    LegacyMenuAction(u64, Option<u64>),
    DismissCommandBarPopup(u64),
    Unload(&'a str),
}

impl PageMessage {
    pub fn decode(text: &str, bytes: Option<Vec<u8>>) -> Result<Self, String> {
        Ok(Self {
            message: wire::decode(text)?,
            bytes,
        })
    }

    /// A geometry observation can update the window without activating its workbook.
    pub fn reports_window_visible_range(&self) -> bool {
        matches!(self.message.request, Request::ReportWindowVisibleRange { .. })
    }

    /// Classifies platform services before the native compositor borrows the workbook server.
    pub fn desktop_command(&self, has_startup_file: bool) -> Option<DesktopCommand<'_>> {
        if self.bytes.is_none() {
            let command = match &self.message.request {
                Request::Addins => Some(AddinCommand::List),
                Request::LoadAddinNative => Some(AddinCommand::Choose),
                Request::LoadAddin { path } => Some(AddinCommand::Load(path)),
                Request::LoadVbaAddin { path, level } => Some(AddinCommand::LoadVba(path, *level)),
                Request::AddinRibbonAction { path, control, action } => {
                    Some(AddinCommand::RibbonAction(path, control, action))
                }
                Request::PressCommandBar { token, opening } => Some(AddinCommand::LegacyMenuAction(*token, *opening)),
                Request::DismissCommandBarPopup { token } => Some(AddinCommand::DismissCommandBarPopup(*token)),
                Request::UnloadAddin { path } => Some(AddinCommand::Unload(path)),
                _ => None,
            };
            if let Some(command) = command {
                return Some(DesktopCommand::Addin(command));
            }
            if let Request::SetVbaDebugging { on } = self.message.request {
                return Some(DesktopCommand::VbaDebugging(on));
            }
        }

        let Request::Command(envelope) = &self.message.request else {
            return None;
        };
        match *envelope.request {
            Request::OpenNative if !has_startup_file => Some(DesktopCommand::ChooseWorkbook),
            Request::OpenNative | Request::New | Request::OpenTemplate { .. }
                if has_startup_file =>
            {
                Some(DesktopCommand::OpenStartupFile)
            }
            _ => None,
        }
    }

    /// Supplies the selected file in the original page command and request identity.
    pub fn open_selected(&mut self, name: String, bytes: Vec<u8>) {
        let Request::Command(envelope) = &mut self.message.request else {
            return;
        };
        *envelope.request = Request::Open { name };
        self.bytes = Some(bytes);
    }

    pub fn cancelled_open(&self) -> String {
        reply(self.message.id, Ok(Reply::OpenCancelled))
    }

    pub fn failed_open(&self, message: String) -> String {
        failure(Some(self.message.id), message)
    }

    pub fn addins(&self, result: Result<AddinList, String>) -> String {
        reply(self.message.id, result.map(Reply::Addins))
    }

    /// The desktop's answer to Debug VBA: the process an IDE attaches to while it is on.
    pub fn vba_debugging(&self, result: Result<Option<u32>, String>) -> String {
        reply(
            self.message.id,
            result.map(|process| Reply::VbaDebugging { process }),
        )
    }

    /// The answer to this message while VBA is stopped in the debugger (dc-21icn), given without
    /// the server, which the stopped call holds, and whether it starts a macro (the desktop then
    /// shows VBA's message box, [`BREAK_MODE`]). A macro does not run (Excel's break mode, dba1
    /// D3 a). An entry the page sends as made while stopped ([`Request::EnterWhileStopped`]) goes
    /// to `entries`, the session the stopped macro or event lent (dc-dkxbo); anything else is
    /// refused.
    pub fn in_break(&self, entries: Option<&crate::workbook::StoppedEntries>) -> (String, bool) {
        let request = match &self.message.request {
            Request::Command(envelope) => envelope.request.as_ref(),
            request => request,
        };
        if let Request::EnterWhileStopped { at, text } = request {
            let entered = match (at.cell(), entries) {
                (None, _) => Err("not a cell".to_owned()),
                (Some(_), None) => Err(VBA_STOPPED_IN_CALCULATION.to_owned()),
                (Some(at), Some(entries)) => entries.enter(at, text.clone()),
            };
            let entered = entered.map(|()| Reply::EnteredWhileStopped);
            return (reply(self.message.id, entered), false);
        }
        let starts_macro = matches!(request, Request::RunVbaProcedure { .. });
        let message = if starts_macro {
            BREAK_MODE
        } else {
            VBA_STOPPED
        };
        (
            failure(Some(self.message.id), message.to_owned()),
            starts_macro,
        )
    }
}

pub fn answer(
    server: &mut Server,
    message: Result<PageMessage, String>,
) -> (String, Option<Vec<u8>>) {
    match message {
        Ok(PageMessage { message, bytes }) => {
            let answer = server.handle(message.request, bytes);
            (reply(message.id, answer.reply), answer.bytes)
        }
        Err(message) => (failure(None, message), None),
    }
}

fn reply(id: u64, result: Result<Reply, String>) -> String {
    match result {
        Ok(reply) => wire::encode(&FromServer::Reply { id, reply }),
        Err(message) => failure(Some(id), message),
    }
}

pub fn failure(id: Option<u64>, message: String) -> String {
    wire::encode(&FromServer::Failed { id, message })
}

/// The desktop's notice to the page that VBA stopped in the debugger, or that the call that
/// stopped returned (dc-dkxbo), and whether it stopped inside a calculation (dc-ghy0n).
pub fn vba_stopped(workbook: u64, stopped: bool, in_calculation: bool) -> String {
    wire::encode(&FromServer::Event(Event::VbaStopped {
        workbook,
        stopped,
        in_calculation,
    }))
}

pub fn started() -> String {
    wire::encode(&FromServer::Started)
}

pub fn event(event: Event) -> Result<(String, Option<Vec<u8>>), String> {
    match event {
        Event::Tiles(batch) => {
            wire::encode_tiles(&batch).map(|bytes| (wire::TILE_TAG.to_owned(), Some(bytes)))
        }
        control => Ok((wire::encode(&FromServer::Event(control)), None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(request: Request, bytes: Option<Vec<u8>>) -> PageMessage {
        PageMessage::decode(&wire::encode(&ToServer { id: 19, request }), bytes).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn native_open_keeps_the_original_command_envelope() {
        let server = Server::new();
        let editing = Request::OpenForEditing {
            name: "t.xltx".into(),
        };
        assert!(call(Request::Summary, None).desktop_command(true).is_none());
        assert!(
            call(server.envelope(editing), None)
                .desktop_command(true)
                .is_none()
        );
        assert!(PageMessage::decode("not json", None).is_err());

        for startup in [
            Request::New,
            Request::OpenTemplate {
                name: "Book.xltx".into(),
            },
            Request::OpenNative,
        ] {
            let mut page = call(server.envelope(startup), None);
            assert!(matches!(
                page.desktop_command(true),
                Some(DesktopCommand::OpenStartupFile)
            ));
            page.open_selected("named.xlsx".into(), vec![2, 3]);
            assert_eq!(page.message.id, 19);
            assert_eq!(
                page.message.request,
                server.envelope(Request::Open {
                    name: "named.xlsx".into()
                })
            );
            assert_eq!(page.bytes, Some(vec![2, 3]));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn requests_while_vba_is_stopped_are_answered_without_the_server() {
        let server = Server::new();
        let failed = |text: &str| match wire::decode(text) {
            Ok(FromServer::Failed { id, message }) => (id, message),
            other => panic!("not a failure: {other:?}"),
        };
        for request in [
            Request::RunVbaProcedure {
                procedure: "Module1.Main".into(),
            },
            server.envelope(Request::RunVbaProcedure {
                procedure: "Main".into(),
            }),
        ] {
            let (text, starts_macro) = call(request, None).in_break(None);
            assert!(starts_macro);
            assert_eq!(failed(&text), (Some(19), BREAK_MODE.to_owned()));
        }
        let sheet = server.book().host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        for request in [
            Request::Intent(wire::Intent::EnterCell {
                at: wire::Key::of(at),
                text: "9".into(),
            }),
            Request::Summary,
            server.envelope(Request::New),
        ] {
            let (text, starts_macro) = call(request, None).in_break(None);
            assert!(!starts_macro);
            assert_eq!(failed(&text), (Some(19), VBA_STOPPED.to_owned()));
        }
        // An entry the page made while stopped needs a lent session (dc-dkxbo); a server that is
        // not stopped refuses it.
        let entry = Request::EnterWhileStopped {
            at: wire::Key::of(at),
            text: "9".into(),
        };
        let (text, starts_macro) = call(entry.clone(), None).in_break(None);
        assert!(!starts_macro);
        assert_eq!(
            failed(&text),
            (Some(19), VBA_STOPPED_IN_CALCULATION.to_owned())
        );
        let mut server = server;
        let (text, _) = answer(&mut server, Ok(call(entry, None)));
        assert_eq!(
            failed(&text),
            (Some(19), crate::server::VBA_NOT_STOPPED.to_owned())
        );
        assert_eq!(
            wire::decode(&vba_stopped(3, true, true)),
            Ok(FromServer::Event(Event::VbaStopped {
                workbook: 3,
                stopped: true,
                in_calculation: true,
            }))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn native_services_and_worker_fallback_use_the_same_replies() {
        let mut server = Server::new();
        let open = call(server.envelope(Request::OpenNative), None);
        assert!(matches!(
            open.desktop_command(false),
            Some(DesktopCommand::ChooseWorkbook)
        ));
        assert_eq!(
            wire::decode(&open.cancelled_open()),
            Ok(FromServer::Reply {
                id: 19,
                reply: Reply::OpenCancelled
            })
        );
        let (text, bytes) = answer(&mut server, Ok(call(Request::OpenNative, None)));
        assert!(bytes.is_none());
        assert_eq!(
            wire::decode(&text),
            Ok(FromServer::Failed {
                id: Some(19),
                message: "Native file selection is unavailable in this worker".into(),
            })
        );

        let query = call(Request::Addins, None);
        assert!(matches!(
            query.desktop_command(false),
            Some(DesktopCommand::Addin(AddinCommand::List))
        ));
        let desktop = query.addins(Ok(AddinList::default()));
        assert_eq!(answer(&mut server, Ok(query)), (desktop, None));

        let load = Request::LoadAddin {
            path: "local.xll".into(),
        };
        assert!(
            call(load.clone(), Some(vec![]))
                .desktop_command(false)
                .is_none()
        );
        let load = call(load, None);
        assert!(matches!(
            load.desktop_command(false),
            Some(DesktopCommand::Addin(AddinCommand::Load("local.xll")))
        ));
        let (text, _) = answer(&mut server, Ok(load));
        assert_eq!(
            wire::decode(&text),
            Ok(FromServer::Failed {
                id: Some(19),
                message: crate::server::ADDINS_DESKTOP_ONLY.to_owned(),
            })
        );

        // Debug VBA: the desktop answers it; a worker on its own refuses.
        let debug = call(Request::SetVbaDebugging { on: true }, None);
        assert!(matches!(
            debug.desktop_command(false),
            Some(DesktopCommand::VbaDebugging(true))
        ));
        assert_eq!(
            wire::decode(&debug.vba_debugging(Ok(Some(4242)))),
            Ok(FromServer::Reply {
                id: 19,
                reply: Reply::VbaDebugging {
                    process: Some(4242)
                }
            })
        );
        let (text, _) = answer(&mut server, Ok(debug));
        assert_eq!(
            wire::decode(&text),
            Ok(FromServer::Failed {
                id: Some(19),
                message: crate::server::VBA_DEBUGGING_DESKTOP_ONLY.to_owned(),
            })
        );
    }
}
