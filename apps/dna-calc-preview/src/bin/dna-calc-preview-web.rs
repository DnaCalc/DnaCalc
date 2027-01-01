#[cfg(target_arch = "wasm32")]
#[path = "../recovery_store.rs"]
mod recovery_store;

#[cfg(target_arch = "wasm32")]
#[path = "../startup.rs"]
mod startup;

#[cfg(target_arch = "wasm32")]
#[path = "../system_clipboard.rs"]
mod system_clipboard;

#[cfg(target_arch = "wasm32")]
mod browser {
    use calc_skin::{Packet, Refusal, ViewId, decode};
    use dna_kit::{Session, files};
    use dna_shell::workbook::workbook;
    use leptos::prelude::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
    use web_sys::{ErrorEvent, MessageEvent, Worker, WorkerOptions, WorkerType};

    /// The program's command route when the page runs in DNA Calc's window (the desktop bridge's
    /// `__dnacalcDesktop.command`), or `None` in a browser.
    fn desktop_command(window: &web_sys::Window) -> Option<js_sys::Function> {
        let desktop = js_sys::Reflect::get(window, &JsValue::from_str("__dnacalcDesktop")).ok()?;
        js_sys::Reflect::get(&desktop, &JsValue::from_str("command")).ok()?.dyn_into().ok()
    }

    /// Let the native window ask about saving only once earlier worksheet input has taken effect.
    fn receive_desktop_close(window: &web_sys::Window, state: Session, command: js_sys::Function) -> Result<(), JsValue> {
        let close = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            let Some(ticket) = js_sys::Reflect::get(&event, &JsValue::from_str("detail")).ok()
                .and_then(|value| value.as_string()?.parse::<u64>().ok()) else { return };
            let command = command.clone();
            state.after_input(move || {
                let ready = JsValue::from_str(&format!("close-ready:{ticket}"));
                if let Err(error) = command.call1(&JsValue::NULL, &ready) {
                    state.refuse(Refusal::Transport(format!("Could not answer the close request: {error:?}")));
                }
            });
        });
        window.add_event_listener_with_callback("dnacalc-desktop-close", close.as_ref().unchecked_ref())?;
        close.forget();
        Ok(())
    }

    /// Runs the page's own command that the person chose in the program's menu bar (the bridge's `dnacalc-desktop-run`
    /// event), as its key or its button does.
    fn receive_desktop_commands(window: &web_sys::Window, state: Session) -> Result<(), JsValue> {
        let chosen = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            let name = js_sys::Reflect::get(&event, &JsValue::from_str("detail")).ok().and_then(|name| name.as_string());
            let known = [files::NEW, files::OPEN, files::SAVE, files::SAVE_AS, files::PRINT];
            let Some(command) = known.into_iter().find(|known| name.as_deref() == Some(known)) else { return };
            if let Err(error) = state.command(command) {
                state.say(state.command_error(&error));
            }
        });
        window.add_event_listener_with_callback("dnacalc-desktop-run", chosen.as_ref().unchecked_ref())?;
        chosen.forget();
        Ok(())
    }

    /// Opens, in this page, the workbook the program read from the file the person chose in its Open
    /// dialog (the bridge's `dnacalc-desktop-open` event: its name and bytes): the same open, and the
    /// same review of an edited workbook, as the file input's.
    fn receive_desktop_opens(window: &web_sys::Window, state: Session) -> Result<(), JsValue> {
        let file = |event: &web_sys::Event| {
            let detail = js_sys::Reflect::get(event, &JsValue::from_str("detail")).ok()?;
            let name = js_sys::Reflect::get(&detail, &JsValue::from_str("name")).ok()?.as_string()?;
            let bytes = js_sys::Reflect::get(&detail, &JsValue::from_str("bytes")).ok()?;
            Some((name, js_sys::Uint8Array::new(&bytes).to_vec()))
        };
        let opens = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| match file(&event) {
            Some((name, bytes)) => dna_kit::workbook_open::request(state, name, bytes),
            None => state.refuse(Refusal::Transport("The program sent no workbook to open".into())),
        });
        window.add_event_listener_with_callback("dnacalc-desktop-open", opens.as_ref().unchecked_ref())?;
        opens.forget();
        // The file whose workbook the program gave this window as it opened.
        let opened = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if let Some((name, bytes)) = file(&event) {
                dna_kit::recovery::opened(state, name, bytes);
            }
        });
        window.add_event_listener_with_callback("dnacalc-desktop-opened", opened.as_ref().unchecked_ref())?;
        opened.forget();
        let kept = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if let Some((kept, bytes)) = file(&event)
                && let Ok((name, at)) = serde_json::from_str::<(String, calc_skin::Stamp)>(&kept)
            {
                dna_kit::recovery::kept(state, &name, &bytes, at);
            }
        });
        window.add_event_listener_with_callback("dnacalc-desktop-kept", kept.as_ref().unchecked_ref())?;
        kept.forget();
        Ok(())
    }

    /// The file's name, or its path from the folder that the person chose, which begins with the folder's name.
    fn place_of(file: &web_sys::File) -> String {
        let path = js_sys::Reflect::get(file, &"webkitRelativePath".into()).ok().and_then(|path| path.as_string());
        path.filter(|path| !path.is_empty()).unwrap_or_else(|| file.name())
    }

    /// What the program did about the macros in a code editor.
    /// What the program knows for the Workshop comes as this event.
    const WORKSHOP: &str = "dnacalc-desktop-workshop";

    fn receive_macro_news(window: &web_sys::Window, state: Session) -> Result<(), JsValue> {
        let hear = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            let news = js_sys::Reflect::get(&event, &JsValue::from_str("detail")).ok().and_then(|detail| detail.as_string());
            let news = news.unwrap_or_default();
            let heard = if event.type_() == WORKSHOP { dna_kit::workshop::hear(state, &news) } else { dna_kit::macro_editor::hear(state, &news) };
            if let Err(why) = heard {
                state.refuse(Refusal::Transport(why));
            }
        });
        for name in [WORKSHOP, "dnacalc-desktop-macros"] {
            window.add_event_listener_with_callback(name, hear.as_ref().unchecked_ref())?;
        }
        hear.forget();
        Ok(())
    }

    /// Reads every file a file input's `change` event brings, and empties the input so that the same choice counts again.
    fn read_files(event: &web_sys::Event, done: impl FnOnce(Result<Vec<(String, Vec<u8>)>, String>) + 'static) {
        let input: web_sys::HtmlInputElement = event_target(event);
        let chosen = input.files();
        let files: Vec<web_sys::File> = chosen.iter().flat_map(|files| (0..files.length()).filter_map(|index| files.item(index))).collect();
        input.set_value("");
        wasm_bindgen_futures::spawn_local(async move {
            let mut read = Vec::new();
            for file in files {
                match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                    Ok(bytes) => read.push((place_of(&file), js_sys::Uint8Array::new(&bytes).to_vec())),
                    Err(_) => return done(Err(format!("Could not read {}", file.name()))),
                }
            }
            done(Ok(read));
        });
    }

    #[wasm_bindgen(start)]
    pub async fn start() -> Result<(), JsValue> {
        // Before anything is shown, because what the page before it left is offered at once.
        let journal = crate::recovery_store::place().await;
        let window = web_sys::window().ok_or("No browser window")?;
        if js_sys::Reflect::has(&window, &"__dnacalcDesktop".into())? {
            dna_kit::ribbon::RibbonProfile::show_developer();
        }
        let document = window.document().ok_or("No document")?;
        let root = document
            .get_element_by_id("dna-classic")
            .ok_or("No workbook mount")?;
        let script = js_sys::Reflect::get(&window, &JsValue::from_str("__dnaClassicWorker"))?
            .as_string()
            .ok_or("No workbook worker URL")?;
        // web/boot.js starts it in a browser, before this program is here.
        let early = js_sys::Reflect::get(&window, &"__dnaEarlyWorker".into())?.dyn_into::<Worker>().ok();
        let worker = match early {
            Some(worker) => worker,
            None => {
                let options = WorkerOptions::new();
                options.set_type(WorkerType::Module);
                options.set_name("dnacalc-skin-v1");
                Worker::new_with_options(&script, &options)?
            }
        };
        // UserForms have a channel of their own to the worker (web/form-carrier.js).
        if let Ok(connect) = js_sys::Reflect::get(&window, &"__dnacalcConnectForms".into())?.dyn_into::<js_sys::Function>() {
            connect.call1(&JsValue::NULL, &worker)?;
        }
        let ready = document.document_element().ok_or("No document root")?;
        let root: web_sys::HtmlElement = root.dyn_into()?;
        root.set_text_content(None);
        dna_forms::warm_soon();
        leptos::mount::mount_to(root, move || {
            // The carrier: packets out to the worker, packets in to the session. The session's
            // client owns the requests in flight and the tile frames.
            let failed = Rc::new(RefCell::new(None::<Refusal>));
            let state = Session::new(ViewId(dna_view_classic::ID.into()), {
                let worker = worker.clone();
                let failed = failed.clone();
                move |packet: Packet| {
                    let sent = serde_json::to_string(&packet.envelope)
                        .map_err(|error| Refusal::Transport(error.to_string()))
                        .and_then(|text| {
                            let send = match packet.bytes {
                                Some(bytes) => {
                                    let bytes = js_sys::Uint8Array::from(bytes.as_slice()).buffer();
                                    worker.post_message_with_transfer(&js_sys::Array::of2(&text.into(), &bytes), &js_sys::Array::of1(&bytes))
                                }
                                None => worker.post_message(&text.into()),
                            };
                            send.map_err(|error| Refusal::Transport(format!("Could not reach the workbook worker: {error:?}")))
                        });
                    if let Err(reason) = sent {
                        *failed.borrow_mut() = Some(reason);
                    }
                }
            });
            // The crash-recovery journal lives in this browser, never in a workbook file.
            if let Some(store) = crate::recovery_store::browser_store(journal) {
                dna_kit::recovery::attach(state, store);
            }
            // The test probe can stop the workbook worker, as a crash would.
            let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__dnaWorker"), &worker);
            let receive = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                let data = event.data();
                let (control, bytes) = if js_sys::Array::is_array(&data) {
                    let packet = js_sys::Array::from(&data);
                    (packet.get(0).as_string(), Some(js_sys::Uint8Array::new(&packet.get(1)).to_vec()))
                } else {
                    (data.as_string(), None)
                };
                let Some(text) = control else { return };
                match decode(text.as_bytes(), bytes) {
                    Ok(packet) => state.deliver(packet),
                    Err(reason) => state.refuse(reason),
                }
                // A send that failed inside the call above is reported once the session is free.
                if let Some(reason) = failed.borrow_mut().take() {
                    state.refuse(reason);
                }
            });
            worker.set_onmessage(Some(receive.as_ref().unchecked_ref()));
            receive.forget();
            let fault = Closure::<dyn FnMut(ErrorEvent)>::new(move |event: ErrorEvent| {
                state.refuse(Refusal::Transport(event.message()));
                dna_kit::recovery::engine_stopped(state);
            });
            worker.set_onerror(Some(fault.as_ref().unchecked_ref()));
            fault.forget();
            if let Some(reason) = js_sys::Reflect::get(&worker, &"__dnaFault".into()).ok().and_then(|fault| fault.as_string()) {
                state.refuse(Refusal::Transport(reason));
                dna_kit::recovery::engine_stopped(state);
            }
            let probe = Closure::<dyn FnMut() -> JsValue>::new(move || {
                js_sys::JSON::parse(&dna_shell::workbook::probe(state).to_string()).unwrap_or(JsValue::NULL)
            });
            let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__dnaProbe"), probe.as_ref());
            probe.forget();
            // Read when asked, so both see every registration made below and later.
            for (name, read) in [
                ("__dnaCommands", dna_shell::workbook::command_probe as fn(_) -> serde_json::Value),
                ("__dnaCommandStates", dna_shell::workbook::command_state_probe),
            ] {
                let probe = Closure::<dyn FnMut() -> JsValue>::new(move || {
                    js_sys::JSON::parse(&read(state).to_string()).unwrap_or(JsValue::NULL)
                });
                let _ = js_sys::Reflect::set(&window, &JsValue::from_str(name), probe.as_ref());
                probe.forget();
            }
            let mut registry = dna_kit::Registry::default();
            // The worksheet, chart and print stages and their commands, once, for every view that places them.
            dna_grid::stage::install_blocks(&mut registry);
            dna_view_classic::install(&mut registry);
            dna_view_explorer::install_docked(&mut registry);
            dna_view_inspector::install(&mut registry);
            dna_view_notebook::install(&mut registry);
            dna_view_map::install(&mut registry);
            dna_view_board::install(&mut registry);
            dna_view_whatif::install(&mut registry);
            dna_view_app::install(&mut registry);
            dna_view_custom::install(&mut registry);
            dna_shell::workbook::install_blocks(&mut registry);
            let _ = ready.set_attribute("data-dnacalc-preview-ready", "true");
            // In DNA Calc's own window the program opens and saves files itself, because it knows where a
            // workbook's file is (dc-7e5b6, dc-dac89). A browser has this input and downloads.
            let desktop = desktop_command(&window);
            if let Some(command) = &desktop {
                if let Err(error) = receive_desktop_close(&window, state, command.clone()) {
                    state.refuse(Refusal::Transport(format!("{error:?}")));
                }
                if let Err(error) = receive_macro_news(&window, state) {
                    state.refuse(Refusal::Transport(format!("{error:?}")));
                }
                if let Err(error) = receive_desktop_opens(&window, state).and_then(|()| receive_desktop_commands(&window, state)) {
                    state.refuse(Refusal::Transport(format!("{error:?}")));
                }
            } else if let Err(error) = dna_kit::windows::ask_before_closing(state) {
                state.refuse(Refusal::Transport(format!("{error:?}")));
            }
            let chooser = NodeRef::<leptos::html::Input>::new();
            files::serve(state, files::Carrier {
                program: desktop.map(|command| Rc::new(move |name: &str| {
                    command
                        .call1(&JsValue::NULL, &JsValue::from_str(name))
                        .map(|_| ())
                        .map_err(|error| format!("The program did not take {name}: {error:?}"))
                }) as Rc<dyn Fn(&str) -> Result<(), String>>),
                choose: Rc::new(move || {
                    chooser.get_untracked().ok_or("The page has no file chooser")?.click();
                    Ok(())
                }),
                read: Rc::new(|event, done| read_files(event, done)),
                download: Rc::new(|name, bytes| {
                    dna_formula_ui::web::download_bytes(name, "application/octet-stream", bytes)
                }),
            });
            let open = view! {
                <input type="file" hidden=true accept=".xlsx,.xlsm,.xlsb,.xls" data-dnacalc="open-file" node_ref=chooser
                    on:change=move |event| {
                        read_files(&event, move |read| match read {
                            Ok(files) => files.into_iter().for_each(|(name, bytes)| dna_kit::workbook_open::request(state, name, bytes)),
                            Err(why) => state.refuse(Refusal::Transport(why)),
                        });
                    }/>
            }.into_any();
            let chrome = dna_shell::workbook::start(&registry, state, crate::startup::read(&window, desktop_command(&window)));
            crate::startup::follow(&window, state);
            crate::system_clipboard::install(state);
            workbook(&registry, state, chrome, open)
        }).forget();
        Ok(())
    }
}

fn main() {}
