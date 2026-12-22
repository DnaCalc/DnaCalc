//! What a window is started with: the installation's deployment, and this browser's or program's store of the
//! person's own settings.

use dna_kit::{Session, arrange::{self, Startup}};
use dna_skin_runtime::workspace::{self, SettingsStore, WORKSPACE};
use js_sys::Reflect;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

struct BrowserSettings(web_sys::Storage);

impl SettingsStore for BrowserSettings {
    fn read(&self) -> Result<Option<String>, String> {
        self.0.get_item(WORKSPACE).map_err(|_| "The settings store cannot be read.".into())
    }

    fn write(&self, source: &str) -> Result<(), String> {
        self.0.set_item(WORKSPACE, source).map_err(|_| "The settings store is full or unavailable.".into())
    }
}

struct NoSettings;

impl SettingsStore for NoSettings {
    fn read(&self) -> Result<Option<String>, String> {
        Err("This browser gives the page no settings store.".into())
    }

    fn write(&self, _: &str) -> Result<(), String> {
        self.read().map(|_| ())
    }
}

/// The desktop program's word, then the start page's own. The address and the workbook are not asked.
fn deployments(window: &web_sys::Window) -> Result<Vec<String>, String> {
    let mut given = Vec::new();
    let held = Reflect::get(window, &"__dnacalcDeployment".into()).unwrap_or(JsValue::UNDEFINED);
    if !held.is_undefined() {
        given.push(held.as_string().ok_or("The program's deployment is not text")?);
    }
    let blocks = window
        .document()
        .and_then(|document| document.query_selector_all(&format!("script#{}", workspace::PAGE_ELEMENT)).ok());
    if let Some(blocks) = blocks {
        given.extend((0..blocks.length()).filter_map(|index| blocks.item(index)?.text_content()));
    }
    Ok(given)
}

pub fn read(window: &web_sys::Window, command: Option<js_sys::Function>) -> Startup {
    let settings: Box<dyn SettingsStore> = match window.local_storage() {
        Ok(Some(storage)) => Box::new(BrowserSettings(storage)),
        _ => Box::new(NoSettings),
    };
    Startup {
        deployment: deployments(window).and_then(|given| workspace::started_with(&given)),
        settings: Some(settings),
        close: command.map(|command| -> Rc<dyn Fn()> {
            Rc::new(move || {
                let _ = command.call1(&JsValue::NULL, &"window.close".into());
            })
        }),
    }
}

/// Another window of this browser or program saved the settings.
pub fn follow(window: &web_sys::Window, session: Session) {
    let changed = Closure::<dyn FnMut(web_sys::StorageEvent)>::new(move |event: web_sys::StorageEvent| {
        // Without a key the whole store was emptied.
        if event.key().is_none_or(|key| key == WORKSPACE) {
            arrange::changed_elsewhere(session);
        }
    });
    let _ = window.add_event_listener_with_callback("storage", changed.as_ref().unchecked_ref());
    changed.forget();
}
