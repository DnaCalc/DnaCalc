//! Browser web-wasm OPFS synchronous access handle backing store for the private `C:` drive
//! (dc-8mc10, docs/design/PORTABLE_EXECUTION.md sections 2.1, 4.3, 4.6).

use calc_host_vba::files::{MemoryBackingStore, VirtualFileSystem};

#[cfg(target_arch = "wasm32")]
use calc_host_vba::files::SyncBackingStore;

/// Build a portable in-memory [`VirtualFileSystem`] (used by native/headless servers and as a
/// fallback when a browser blocks OPFS).
pub fn memory_browser_fs() -> VirtualFileSystem {
    VirtualFileSystem::new(Box::new(MemoryBackingStore::new()))
}

#[cfg(target_arch = "wasm32")]
struct OpfsSyncStore {
    handle: std::cell::RefCell<Option<wasm_bindgen::JsValue>>,
}

#[cfg(target_arch = "wasm32")]
impl OpfsSyncStore {
    fn js_err(op: &str, err: wasm_bindgen::JsValue) -> String {
        let detail = js_sys::Reflect::get(&err, &"message".into())
            .ok()
            .and_then(|v| v.as_string())
            .or_else(|| err.as_string())
            .unwrap_or_else(|| format!("{err:?}"));
        format!("OPFS {op}: {detail}")
    }

    fn call_sync(
        target: &wasm_bindgen::JsValue,
        method: &str,
        args: &[wasm_bindgen::JsValue],
    ) -> Result<wasm_bindgen::JsValue, String> {
        use wasm_bindgen::JsCast;
        let func: js_sys::Function = js_sys::Reflect::get(target, &method.into())
            .map_err(|e| Self::js_err(method, e))?
            .dyn_into()
            .map_err(|_| format!("OPFS {method} is not a function"))?;
        let array = js_sys::Array::new();
        for arg in args {
            array.push(arg);
        }
        func.apply(target, &array)
            .map_err(|e| Self::js_err(method, e))
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for OpfsSyncStore {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(target_arch = "wasm32")]
impl SyncBackingStore for OpfsSyncStore {
    fn read_all(&self) -> Result<Vec<u8>, String> {
        let borrow = self.handle.borrow();
        let Some(handle) = borrow.as_ref() else {
            return Err("OPFS sync access handle is closed".into());
        };
        let size = Self::call_sync(handle, "getSize", &[])?
            .as_f64()
            .unwrap_or(0.0)
            .max(0.0) as usize;
        if size == 0 {
            return Ok(Vec::new());
        }
        let array = js_sys::Uint8Array::new_with_length(size as u32);
        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&opts, &"at".into(), &wasm_bindgen::JsValue::from_f64(0.0));
        let mut offset = 0usize;
        while offset < size {
            let view = array.subarray(offset as u32, size as u32);
            let _ = js_sys::Reflect::set(
                &opts,
                &"at".into(),
                &wasm_bindgen::JsValue::from_f64(offset as f64),
            );
            let read = Self::call_sync(handle, "read", &[view.into(), opts.clone().into()])?
                .as_f64()
                .unwrap_or(0.0) as usize;
            if read == 0 {
                break;
            }
            offset += read;
        }
        Ok(array.to_vec())
    }

    fn write_all(&self, bytes: &[u8]) -> Result<(), String> {
        let borrow = self.handle.borrow();
        let Some(handle) = borrow.as_ref() else {
            return Err("OPFS sync access handle is closed".into());
        };
        let _ = Self::call_sync(handle, "truncate", &[wasm_bindgen::JsValue::from_f64(0.0)])?;
        if !bytes.is_empty() {
            let array = js_sys::Uint8Array::from(bytes);
            let opts = js_sys::Object::new();
            let _ =
                js_sys::Reflect::set(&opts, &"at".into(), &wasm_bindgen::JsValue::from_f64(0.0));
            let written = Self::call_sync(handle, "write", &[array.into(), opts.into()])?
                .as_f64()
                .unwrap_or(0.0) as usize;
            if written < bytes.len() {
                return Err(format!("short OPFS write ({written} of {} bytes)", bytes.len()));
            }
        }
        let _ = Self::call_sync(handle, "flush", &[])?;
        Ok(())
    }

    fn kind(&self) -> &'static str {
        "opfs-sync"
    }

    fn is_opfs(&self) -> bool {
        self.handle.borrow().is_some()
    }

    fn close(&self) {
        if let Some(handle) = self.handle.borrow_mut().take() {
            let _ = Self::call_sync(&handle, "flush", &[]);
            let _ = Self::call_sync(&handle, "close", &[]);
        }
    }
}

#[cfg(target_arch = "wasm32")]
async fn call_async(
    target: &wasm_bindgen::JsValue,
    method: &str,
    args: &[wasm_bindgen::JsValue],
) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    let func: js_sys::Function = js_sys::Reflect::get(target, &method.into())?.dyn_into()?;
    let array = js_sys::Array::new();
    for arg in args {
        array.push(arg);
    }
    let result = func.apply(target, &array)?;
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&result)).await
}

#[cfg(target_arch = "wasm32")]
fn js_error_name(err: &wasm_bindgen::JsValue) -> String {
    js_sys::Reflect::get(err, &"name".into())
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
async fn sleep_ms(ms: i32) {
    use wasm_bindgen::JsCast;
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Ok(scope) = js_sys::global().dyn_into::<web_sys::DedicatedWorkerGlobalScope>() {
            let _ = scope.set_timeout_with_callback_and_timeout_and_arguments_0(
                resolve.unchecked_ref(),
                ms,
            );
        } else {
            let _ = resolve.call0(&wasm_bindgen::JsValue::UNDEFINED);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[cfg(target_arch = "wasm32")]
fn worker_opfs_store_param() -> Option<String> {
    let location = js_sys::Reflect::get(&js_sys::global(), &"location".into()).ok()?;
    let href = js_sys::Reflect::get(&location, &"href".into())
        .ok()?
        .as_string()?;
    let url = web_sys::Url::new(&href).ok()?;
    let raw = url.search_params().get("opfs")?;
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    (!clean.is_empty()).then(|| format!("{clean}.store"))
}

#[cfg(target_arch = "wasm32")]
async fn open_opfs_handle(store_name: &str) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue> {
    let global = js_sys::global();
    let navigator = js_sys::Reflect::get(&global, &"navigator".into())?;
    let storage = js_sys::Reflect::get(&navigator, &"storage".into())?;
    let root = call_async(&storage, "getDirectory", &[]).await?;
    let opts = js_sys::Object::new();
    js_sys::Reflect::set(&opts, &"create".into(), &wasm_bindgen::JsValue::TRUE)?;
    let dir = call_async(
        &root,
        "getDirectoryHandle",
        &["dnacalc".into(), opts.clone().into()],
    )
    .await?;
    let file = call_async(&dir, "getFileHandle", &[store_name.into(), opts.into()]).await?;
    call_async(&file, "createSyncAccessHandle", &[]).await
}

/// Open the browser worker's OPFS synchronous access handle as the private `C:` drive.
/// Falls back to a per-worker OPFS file if another tab holds the default `drive_c.store` lock,
/// or to an in-memory store if the browser refuses OPFS altogether.
#[cfg(target_arch = "wasm32")]
pub async fn open_browser_fs_from_worker_url() -> VirtualFileSystem {
    let explicit = worker_opfs_store_param();
    let primary = explicit
        .clone()
        .unwrap_or_else(|| "drive_c.store".to_owned());

    // When an explicit store is requested (e.g. immediately after terminating a prior worker),
    // wait briefly for the browser to release the exclusive OPFS lock.
    let attempts = if explicit.is_some() { 15 } else { 1 };
    let mut last_err = None;
    for attempt in 0..attempts {
        match open_opfs_handle(&primary).await {
            Ok(handle) => {
                return VirtualFileSystem::with_clock(
                    Box::new(OpfsSyncStore {
                        handle: std::cell::RefCell::new(Some(handle)),
                    }),
                    Box::new(|| js_sys::Date::now()),
                );
            }
            Err(err) => {
                let locked = js_error_name(&err) == "NoModificationAllowedError";
                last_err = Some(err);
                if locked && attempt + 1 < attempts {
                    sleep_ms(40).await;
                    continue;
                }
                if locked && explicit.is_none() {
                    let secondary = format!("drive_c-{}.store", crate::services::session_nonce());
                    if let Ok(handle) = open_opfs_handle(&secondary).await {
                        return VirtualFileSystem::with_clock(
                            Box::new(OpfsSyncStore {
                                handle: std::cell::RefCell::new(Some(handle)),
                            }),
                            Box::new(|| js_sys::Date::now()),
                        );
                    }
                }
                break;
            }
        }
    }
    let _ = last_err;
    VirtualFileSystem::with_clock(
        Box::new(MemoryBackingStore::new()),
        Box::new(|| js_sys::Date::now()),
    )
}
