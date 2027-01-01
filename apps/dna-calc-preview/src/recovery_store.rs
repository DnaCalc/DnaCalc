//! The browser's journal store: local storage for the journal text, which must be durable the
//! moment a step is accepted, and the origin private file system for the bytes of an opened
//! workbook, which can be large. The browser's database takes the place of files that a page cannot have.

use dna_skin_runtime::journal::{JournalStore, Slot};
use js_sys::{Function, Object, Promise, Reflect, Uint8Array};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

const OWNER: &str = "dna.journal.desktop-session";
const RESTART: &str = "dna.journal.restart";
const CURRENT: &str = "dna.journal.current";
const RECOVERED: &str = "dna.journal.recovered";

struct BrowserStore {
    storage: web_sys::Storage,
    session: Option<String>,
    /// Which of the program's windows, or of the browser's tabs, this page is in, when it is not the first: each has a
    /// journal of its own.
    window: Option<String>,
}

impl BrowserStore {
    fn key(&self, name: &str) -> String {
        match &self.window {
            Some(window) => format!("{name}.window-{window}"),
            None => name.to_owned(),
        }
    }

    fn slot(&self, slot: Slot) -> String {
        self.key(match slot {
            Slot::Current => CURRENT,
            Slot::Recovered => RECOVERED,
        })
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

async fn write_file(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
    let stream = call(&handle(name, true).await?, "createWritable", &[]).await?;
    call(&stream, "write", &[Uint8Array::from(bytes).into()]).await?;
    call(&stream, "close", &[]).await?;
    Ok(())
}

async fn read_file(name: &str) -> Result<Vec<u8>, JsValue> {
    let file = call(&handle(name, false).await?, "getFile", &[]).await?;
    let buffer = call(&file, "arrayBuffer", &[]).await?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

/// Where a page has no private files (the web view of the Linux program gives its pages none), the opened workbooks are
/// kept in the browser's database.
mod database {
    use super::*;

    const NAME: &str = "dna-journal";
    const BASES: &str = "bases";

    fn invoke(target: &JsValue, method: &str, arguments: &[JsValue]) -> Result<JsValue, JsValue> {
        let function: Function = Reflect::get(target, &method.into())?.dyn_into()?;
        function.apply(target, &arguments.iter().collect::<js_sys::Array>())
    }

    async fn answer(request: JsValue) -> Result<JsValue, JsValue> {
        let answered = Promise::new(&mut |resolve, reject| {
            let _ = Reflect::set(&request, &"onsuccess".into(), &resolve);
            let _ = Reflect::set(&request, &"onerror".into(), &reject);
        });
        JsFuture::from(answered).await?;
        Reflect::get(&request, &"result".into())
    }

    /// The one table, for one request.
    async fn bases(mode: &str) -> Result<JsValue, JsValue> {
        let window = web_sys::window().ok_or(JsValue::NULL)?;
        let factory = Reflect::get(&window, &"indexedDB".into())?;
        let request = invoke(&factory, "open", &[NAME.into(), 1.into()])?;
        let opening = request.clone();
        let made = wasm_bindgen::closure::Closure::once_into_js(move || {
            if let Ok(database) = Reflect::get(&opening, &"result".into()) {
                let _ = invoke(&database, "createObjectStore", &[BASES.into()]);
            }
        });
        Reflect::set(&request, &"onupgradeneeded".into(), &made)?;
        let database = answer(request).await?;
        invoke(&invoke(&database, "transaction", &[BASES.into(), mode.into()])?, "objectStore", &[BASES.into()])
    }

    pub(super) async fn write(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
        let bases = bases("readwrite").await?;
        answer(invoke(&bases, "put", &[Uint8Array::from(bytes).into(), name.into()])?).await.map(drop)
    }

    pub(super) async fn read(name: &str) -> Result<Vec<u8>, JsValue> {
        let bases = bases("readonly").await?;
        let kept = answer(invoke(&bases, "get", &[name.into()])?).await?;
        if kept.is_undefined() {
            return Err(kept);
        }
        Ok(Uint8Array::new(&kept).to_vec())
    }

    pub(super) async fn remove(name: &str) -> Result<(), JsValue> {
        let bases = bases("readwrite").await?;
        answer(invoke(&bases, "delete", &[name.into()])?).await.map(drop)
    }
}

impl JournalStore for BrowserStore {
    fn text(&self, slot: Slot) -> Option<String> {
        self.storage.get_item(&self.slot(slot)).ok().flatten()
    }

    fn set_text(&self, slot: Slot, text: Option<&str>) -> Result<(), String> {
        if matches!(slot, Slot::Current) && text.is_some() {
            match &self.session {
                Some(id) => self.storage.set_item(&self.key(OWNER), id).map_err(full)?,
                None => self.storage.remove_item(&self.key(OWNER)).map_err(full)?,
            }
        }
        match text {
            Some(text) => self.storage.set_item(&self.slot(slot), text).map_err(full),
            None => self.storage.remove_item(&self.slot(slot)).map_err(full),
        }
    }

    fn append(&self, line: &str) -> Result<(), String> {
        let mut text = self.text(Slot::Current).unwrap_or_default();
        text.push_str(line);
        self.storage.set_item(&self.slot(Slot::Current), &text).map_err(full)
    }

    fn keep_base(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        let (name, bytes) = (self.key(&file(key)), bytes.to_vec());
        wasm_bindgen_futures::spawn_local(async move {
            // Where both fail nothing is kept: a later recovery then says so, and restores nothing.
            if write_file(&name, &bytes).await.is_err() {
                let _ = database::write(&name, &bytes).await;
            }
        });
        Ok(())
    }

    fn base(&self, key: &str, then: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        let name = self.key(&file(key));
        wasm_bindgen_futures::spawn_local(async move {
            let kept = match read_file(&name).await {
                Ok(bytes) => Ok(bytes),
                Err(_) => database::read(&name).await,
            };
            then(kept.ok());
        });
    }

    fn drop_base(&self, key: &str) {
        let name = self.key(&file(key));
        wasm_bindgen_futures::spawn_local(async move {
            let removed = match directory().await {
                Ok(root) => call(&root, "removeEntry", &[name.as_str().into()]).await,
                Err(why) => Err(why),
            };
            if removed.is_err() {
                let _ = database::remove(&name).await;
            }
        });
    }

    fn restart(&self) -> bool {
        let Some(window) = web_sys::window() else { return false };
        if self.storage.set_item(&self.key(RESTART), "1").is_err() {
            return false;
        }
        window.location().reload().is_ok()
    }

    fn settled(&self) {
        tell_program("recovery.settled");
    }

    fn restored(&self) {
        tell_program("recovery.restored");
    }

    fn take_restart(&self) -> bool {
        let asked = self.storage.get_item(&self.key(RESTART)).ok().flatten().is_some();
        let _ = self.storage.remove_item(&self.key(RESTART));
        asked
    }
}

/// Where the page runs in the program's window, the program keeps which windows have something to recover.
fn tell_program(what: &str) {
    let _ = web_sys::window().and_then(|window| {
        let desktop = Reflect::get(&window, &"__dnacalcDesktop".into()).ok()?;
        let command: Function = Reflect::get(&desktop, &"command".into()).ok()?.dyn_into().ok()?;
        command.call1(&JsValue::NULL, &what.into()).ok()
    });
}

/// Takes a place for the journal of this tab that no other open tab has, and holds it until the page goes. A tab that is
/// loaded again gets its own place again. A new one gets a place in which a closed tab left something, else the first
/// that is free. `None` is the first place, which is also for a browser that cannot tell.
pub async fn place() -> Option<String> {
    const TAB: &str = "dna.journal.tab";
    /// A tab beyond these shares the last place.
    const TABS: usize = 64;
    let window = web_sys::window()?;
    if Reflect::has(&window, &"__dnacalcDesktop".into()).unwrap_or(true) {
        return None;
    }
    let (own, all) = (window.session_storage().ok()??, window.local_storage().ok()??);
    let locks = Reflect::get(&window.navigator(), &"locks".into()).ok().filter(|locks| locks.is_object())?;
    let name = |place: usize| (place > 0).then(|| format!("tab-{place}"));
    let before = own.get_item(TAB).ok().flatten().and_then(|place| place.parse::<usize>().ok());
    if let Some(place) = before {
        // The page before this one in the same tab may take a moment to let go. A copy of a tab has the place of a tab
        // that stays open.
        for _ in 0..10 {
            if hold(&locks, place).await {
                return name(place);
            }
            pause(&window, 50).await;
        }
    }
    let left = |place: &usize| {
        let key = name(*place).map_or_else(|| CURRENT.to_owned(), |name| format!("{CURRENT}.window-{name}"));
        all.get_item(&key).ok().flatten().is_some_and(|text| !text.is_empty())
    };
    for place in (0..TABS).filter(left).chain(0..TABS) {
        if hold(&locks, place).await {
            let _ = own.set_item(TAB, &place.to_string());
            return name(place);
        }
    }
    name(TABS - 1)
}

async fn pause(window: &web_sys::Window, millis: i32) {
    let waited = Promise::new(&mut |resolve, _| {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, millis);
    });
    let _ = JsFuture::from(waited).await;
}

/// Whether this page has the place now. The browser gives it back when the page goes, also after a crash.
async fn hold(locks: &JsValue, place: usize) -> bool {
    let options = Object::new();
    let _ = Reflect::set(&options, &"ifAvailable".into(), &true.into());
    let answered = Promise::new(&mut |resolve, _| {
        let taken = wasm_bindgen::closure::Closure::once_into_js(move |lock: JsValue| -> JsValue {
            let held = !lock.is_null() && !lock.is_undefined();
            let _ = resolve.call1(&JsValue::NULL, &held.into());
            // A promise that is never kept holds the lock.
            if held { Promise::new(&mut |_, _| {}).into() } else { JsValue::UNDEFINED }
        });
        let request = Reflect::get(locks, &"request".into()).ok().and_then(|request| request.dyn_into::<Function>().ok());
        let _ = request.and_then(|request| request.call3(locks, &format!("dna-journal-{place}").into(), &options, &taken).ok());
    });
    JsFuture::from(answered).await.is_ok_and(|held| held.is_truthy())
}

/// The page's journal store, or `None` where the browser gives the page no local storage.
pub fn browser_store(place: Option<String>) -> Option<Rc<dyn JournalStore>> {
    let window = web_sys::window()?;
    let storage = window.local_storage().ok()??;
    let field = |key: &str| Reflect::get(window.as_ref(), &key.into()).ok()?.as_string();
    let session = field("__dnaDesktopSession");
    let store = Rc::new(BrowserStore { storage, session, window: field("__dnaDesktopWindow").or(place) });
    if store.session.is_some() {
        let owner = store.storage.get_item(&store.key(OWNER)).ok().flatten();
        let closed = field("__dnaDesktopClosed");
        dna_skin_runtime::journal::clean_close(store.as_ref(), owner.as_deref(), closed.as_deref()).ok()?;
    }
    Some(store)
}
