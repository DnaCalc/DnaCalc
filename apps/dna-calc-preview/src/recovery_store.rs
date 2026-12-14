//! The browser's journal store: local storage for the journal text, which must be durable the
//! moment a step is accepted, and the origin private file system for the bytes of an opened
//! workbook, which can be large.

use dna_skin_runtime::journal::{JournalStore, Slot};
use js_sys::{Function, Object, Promise, Reflect, Uint8Array};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

const OWNER: &str = "dna.journal.desktop-session";
const RESTART: &str = "dna.journal.restart";

struct BrowserStore {
    storage: web_sys::Storage,
    session: Option<String>,
}

fn key(slot: Slot) -> &'static str {
    match slot {
        Slot::Current => "dna.journal.current",
        Slot::Recovered => "dna.journal.recovered",
    }
}

fn file(key: &str) -> String {
    format!("dna-journal-base-{key}")
}

fn full(_: JsValue) -> String {
    "This browser's storage is full or unavailable, so recovery is off for this session.".into()
}

async fn call(target: &JsValue, method: &str, arguments: &[JsValue]) -> Result<JsValue, JsValue> {
    let function: Function = Reflect::get(target, &method.into())?.dyn_into()?;
    let result = function.apply(target, &arguments.iter().collect::<js_sys::Array>())?;
    JsFuture::from(Promise::resolve(&result)).await
}

async fn directory() -> Result<JsValue, JsValue> {
    let window = web_sys::window().ok_or(JsValue::NULL)?;
    let navigator = Reflect::get(&window, &"navigator".into())?;
    let storage = Reflect::get(&navigator, &"storage".into())?;
    call(&storage, "getDirectory", &[]).await
}

async fn handle(name: &str, create: bool) -> Result<JsValue, JsValue> {
    let options = Object::new();
    Reflect::set(&options, &"create".into(), &create.into())?;
    call(&directory().await?, "getFileHandle", &[name.into(), options.into()]).await
}

async fn write(name: String, bytes: Vec<u8>) -> Result<(), JsValue> {
    let stream = call(&handle(&name, true).await?, "createWritable", &[]).await?;
    call(&stream, "write", &[Uint8Array::from(bytes.as_slice()).into()]).await?;
    call(&stream, "close", &[]).await?;
    Ok(())
}

async fn read(name: String) -> Result<Vec<u8>, JsValue> {
    let file = call(&handle(&name, false).await?, "getFile", &[]).await?;
    let buffer = call(&file, "arrayBuffer", &[]).await?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

impl JournalStore for BrowserStore {
    fn text(&self, slot: Slot) -> Option<String> {
        self.storage.get_item(key(slot)).ok().flatten()
    }

    fn set_text(&self, slot: Slot, text: Option<&str>) -> Result<(), String> {
        if matches!(slot, Slot::Current) && text.is_some() {
            match &self.session {
                Some(id) => self.storage.set_item(OWNER, id).map_err(full)?,
                None => self.storage.remove_item(OWNER).map_err(full)?,
            }
        }
        match text {
            Some(text) => self.storage.set_item(key(slot), text).map_err(full),
            None => self.storage.remove_item(key(slot)).map_err(full),
        }
    }

    fn append(&self, line: &str) -> Result<(), String> {
        let mut text = self.text(Slot::Current).unwrap_or_default();
        text.push_str(line);
        self.storage.set_item(key(Slot::Current), &text).map_err(full)
    }

    fn keep_base(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        let (name, bytes) = (file(key), bytes.to_vec());
        wasm_bindgen_futures::spawn_local(async move {
            // A write that fails leaves no file: a later recovery then says the workbook
            // was not kept, and restores nothing.
            let _ = write(name, bytes).await;
        });
        Ok(())
    }

    fn base(&self, key: &str, then: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        let name = file(key);
        wasm_bindgen_futures::spawn_local(async move { then(read(name).await.ok()) });
    }

    fn drop_base(&self, key: &str) {
        let name = file(key);
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(root) = directory().await {
                let _ = call(&root, "removeEntry", &[name.into()]).await;
            }
        });
    }

    fn restart(&self) -> bool {
        let Some(window) = web_sys::window() else { return false };
        if self.storage.set_item(RESTART, "1").is_err() {
            return false;
        }
        window.location().reload().is_ok()
    }

    fn take_restart(&self) -> bool {
        let asked = self.storage.get_item(RESTART).ok().flatten().is_some();
        let _ = self.storage.remove_item(RESTART);
        asked
    }
}

/// The page's journal store, or `None` where the browser gives the page no local storage.
pub fn browser_store() -> Option<Rc<dyn JournalStore>> {
    let window = web_sys::window()?;
    let storage = window.local_storage().ok()??;
    let field = |key: &str| Reflect::get(window.as_ref(), &key.into()).ok()?.as_string();
    let session = field("__dnaDesktopSession");
    let store = Rc::new(BrowserStore { storage, session });
    if store.session.is_some() {
        let owner = store.storage.get_item(OWNER).ok().flatten();
        let closed = field("__dnaDesktopClosed");
        dna_skin_runtime::journal::clean_close(store.as_ref(), owner.as_deref(), closed.as_deref()).ok()?;
    }
    Some(store)
}
