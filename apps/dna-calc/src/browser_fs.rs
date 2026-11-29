//! Browser File System Access API session mounts and handle writeback for `dna-calc` (dc-8mc10).
//!
//! Chromium exposes `window.showOpenFilePicker`, `window.showSaveFilePicker` and
//! `window.showDirectoryPicker`. Firefox has no File System Access API; it uses the worker's
//! OPFS private `C:` drive and refuses picker requests cleanly without faking them.

use crate::controller::Controller;
use crate::wire::{
    FileDialogKind, FileDialogRegistration, MountAccess, Reply, Request, SessionMountFile,
    SessionMountWrite,
};

#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, collections::BTreeMap};

/// Whether this browser exposes the File System Access API pickers.
pub fn has_file_system_access_api() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(window) = web_sys::window() else {
            return false;
        };
        ["showOpenFilePicker", "showSaveFilePicker", "showDirectoryPicker"]
            .into_iter()
            .all(|name| {
                js_sys::Reflect::get(&window, &name.into())
                    .ok()
                    .is_some_and(|value| value.is_function())
            })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// Truthful capability summary shown in the File menu.
pub fn capability_summary() -> &'static str {
    if has_file_system_access_api() {
        "Private C: drive (OPFS) and File System Access API session mounts are available."
    } else {
        "Private C: drive (OPFS) is available. File System Access API pickers are unavailable in this browser."
    }
}

const FSA_UNAVAILABLE: &str =
    "File System Access API is not available in this browser; private C: OPFS storage remains available";

#[cfg(target_arch = "wasm32")]
enum RetainedHandle {
    File(wasm_bindgen::JsValue),
    Directory(wasm_bindgen::JsValue),
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static NEXT_MOUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    static HANDLES: RefCell<BTreeMap<String, RetainedHandle>> = const { RefCell::new(BTreeMap::new()) };
}

#[cfg(target_arch = "wasm32")]
fn next_mount_id(prefix: &str) -> String {
    let id = NEXT_MOUNT.with(|n| {
        let current = n.get();
        n.set(current + 1);
        current
    });
    format!("{prefix}-{id}")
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
fn js_error_text(err: &wasm_bindgen::JsValue) -> String {
    js_sys::Reflect::get(err, &"message".into())
        .ok()
        .and_then(|v| v.as_string())
        .or_else(|| err.as_string())
        .unwrap_or_else(|| format!("{err:?}"))
}

#[cfg(target_arch = "wasm32")]
async fn read_file_handle(handle: &wasm_bindgen::JsValue) -> Result<(String, Vec<u8>), String> {
    let name = js_sys::Reflect::get(handle, &"name".into())
        .ok()
        .and_then(|v| v.as_string())
        .filter(|s| !s.is_empty())
        .ok_or("Picked file handle has no name")?;
    let file = call_async(handle, "getFile", &[])
        .await
        .map_err(|e| format!("Could not read picked file {name}: {}", js_error_text(&e)))?;
    let buf = call_async(&file, "arrayBuffer", &[])
        .await
        .map_err(|e| format!("Could not read bytes of {name}: {}", js_error_text(&e)))?;
    let bytes = js_sys::Uint8Array::new(&buf).to_vec();
    Ok((name, bytes))
}

#[cfg(target_arch = "wasm32")]
async fn write_file_handle(handle: &wasm_bindgen::JsValue, bytes: &[u8]) -> Result<(), String> {
    let stream = call_async(handle, "createWritable", &[])
        .await
        .map_err(|e| format!("createWritable failed: {}", js_error_text(&e)))?;
    let array = js_sys::Uint8Array::from(bytes);
    call_async(&stream, "write", &[array.into()])
        .await
        .map_err(|e| format!("write failed: {}", js_error_text(&e)))?;
    call_async(&stream, "close", &[])
        .await
        .map_err(|e| format!("close failed: {}", js_error_text(&e)))?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
async fn walk_directory_handle(
    dir: &wasm_bindgen::JsValue,
    prefix: &str,
    out: &mut Vec<SessionMountFile>,
    total_bytes: &mut usize,
) -> Result<(), String> {
    const MAX_FILES: usize = 512;
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    let iter = call_async(dir, "entries", &[])
        .await
        .map_err(|e| format!("Could not enumerate folder: {}", js_error_text(&e)))?;
    loop {
        let step = call_async(&iter, "next", &[])
            .await
            .map_err(|e| format!("Folder iteration failed: {}", js_error_text(&e)))?;
        if js_sys::Reflect::get(&step, &"done".into())
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
        {
            break;
        }
        let pair = js_sys::Reflect::get(&step, &"value".into())
            .map_err(|e| js_error_text(&e))?;
        let pair = js_sys::Array::from(&pair);
        let Some(name) = pair.get(0).as_string() else {
            continue;
        };
        let handle = pair.get(1);
        let kind = js_sys::Reflect::get(&handle, &"kind".into())
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if kind == "file" {
            if out.len() >= MAX_FILES {
                break;
            }
            let (_, bytes) = read_file_handle(&handle).await?;
            if *total_bytes + bytes.len() > MAX_BYTES {
                break;
            }
            *total_bytes += bytes.len();
            out.push(SessionMountFile {
                relative_path: rel,
                bytes,
            });
        } else if kind == "directory" {
            Box::pin(walk_directory_handle(&handle, &rel, out, total_bytes)).await?;
        }
    }
    Ok(())
}

/// Ask the user to pick a file via `window.showOpenFilePicker` and mount it read-only into the
/// worker's Windows path persona for `Application.GetOpenFilename`.
pub fn pick_open_file(
    controller: Controller,
    title: String,
    on_done: impl FnOnce(Result<String, String>) + 'static,
) {
    if !has_file_system_access_api() {
        on_done(Err(FSA_UNAVAILABLE.into()));
        return;
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            on_done(Err(FSA_UNAVAILABLE.into()));
            return;
        };
        let picked = match call_async(&window, "showOpenFilePicker", &[]).await {
            Ok(list) => list,
            Err(err) if js_error_name(&err) == "AbortError" => {
                controller.send_command(
                    Request::RegisterFileDialogCancel {
                        kind: FileDialogKind::Open,
                        title,
                    },
                    None,
                    move |_, _| on_done(Ok("File selection cancelled".into())),
                );
                return;
            }
            Err(err) => {
                on_done(Err(format!("File picker failed: {}", js_error_text(&err))));
                return;
            }
        };
        let handles = js_sys::Array::from(&picked);
        if handles.length() == 0 {
            on_done(Err("No file handle returned by picker".into()));
            return;
        }
        let handle = handles.get(0);
        let (name, bytes) = match read_file_handle(&handle).await {
            Ok(pair) => pair,
            Err(reason) => {
                on_done(Err(reason));
                return;
            }
        };
        let mount_id = next_mount_id("fsa-open");
        HANDLES.with(|map| {
            map.borrow_mut()
                .insert(mount_id.clone(), RetainedHandle::File(handle));
        });
        controller.send_command(
            Request::MountSessionFiles {
                mount_id,
                label: None,
                access: MountAccess::Read,
                files: vec![SessionMountFile {
                    relative_path: name.clone(),
                    bytes,
                }],
                workbook_file: None,
                dialog: Some(FileDialogRegistration {
                    kind: FileDialogKind::Open,
                    title,
                    picked_file: Some(name),
                }),
            },
            None,
            move |reply, _| match reply {
                Ok(Reply::SessionMounted {
                    picked_windows_path: Some(path),
                    ..
                }) => on_done(Ok(path)),
                Ok(Reply::SessionMounted { mount, .. }) => on_done(Ok(mount.windows_prefix)),
                Err(err) => on_done(Err(err)),
                _ => on_done(Err("Worker did not confirm the mounted file".into())),
            },
        );
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (controller, title, on_done);
    }
}

/// Ask the user to pick a save destination via `window.showSaveFilePicker` and mount it read-write
/// into the worker's Windows path persona for `Application.GetSaveAsFilename`.
pub fn pick_save_file(
    controller: Controller,
    title: String,
    suggested_name: Option<String>,
    on_done: impl FnOnce(Result<String, String>) + 'static,
) {
    if !has_file_system_access_api() {
        on_done(Err(FSA_UNAVAILABLE.into()));
        return;
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            on_done(Err(FSA_UNAVAILABLE.into()));
            return;
        };
        let opts = js_sys::Object::new();
        if let Some(suggested) = suggested_name.filter(|s| !s.is_empty()) {
            let _ = js_sys::Reflect::set(&opts, &"suggestedName".into(), &suggested.into());
        }
        let handle = match call_async(&window, "showSaveFilePicker", &[opts.into()]).await {
            Ok(h) => h,
            Err(err) if js_error_name(&err) == "AbortError" => {
                controller.send_command(
                    Request::RegisterFileDialogCancel {
                        kind: FileDialogKind::Save,
                        title,
                    },
                    None,
                    move |_, _| on_done(Ok("Save selection cancelled".into())),
                );
                return;
            }
            Err(err) => {
                on_done(Err(format!("Save picker failed: {}", js_error_text(&err))));
                return;
            }
        };
        let name = js_sys::Reflect::get(&handle, &"name".into())
            .ok()
            .and_then(|v| v.as_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "output.txt".into());
        let mount_id = next_mount_id("fsa-save");
        HANDLES.with(|map| {
            map.borrow_mut()
                .insert(mount_id.clone(), RetainedHandle::File(handle));
        });
        controller.send_command(
            Request::MountSessionFiles {
                mount_id,
                label: None,
                access: MountAccess::ReadWrite,
                files: vec![SessionMountFile {
                    relative_path: name.clone(),
                    bytes: Vec::new(),
                }],
                workbook_file: None,
                dialog: Some(FileDialogRegistration {
                    kind: FileDialogKind::Save,
                    title,
                    picked_file: Some(name),
                }),
            },
            None,
            move |reply, _| match reply {
                Ok(Reply::SessionMounted {
                    picked_windows_path: Some(path),
                    ..
                }) => on_done(Ok(path)),
                Ok(Reply::SessionMounted { mount, .. }) => on_done(Ok(mount.windows_prefix)),
                Err(err) => on_done(Err(err)),
                _ => on_done(Err("Worker did not confirm the save mount".into())),
            },
        );
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (controller, title, suggested_name, on_done);
    }
}

/// Ask the user to pick a folder via `window.showDirectoryPicker` and mount its tree into the
/// worker's Windows path persona.
pub fn pick_directory(
    controller: Controller,
    on_done: impl FnOnce(Result<String, String>) + 'static,
) {
    if !has_file_system_access_api() {
        on_done(Err(FSA_UNAVAILABLE.into()));
        return;
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            on_done(Err(FSA_UNAVAILABLE.into()));
            return;
        };
        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&opts, &"mode".into(), &"readwrite".into());
        let (handle, access) = match call_async(&window, "showDirectoryPicker", &[opts.into()]).await {
            Ok(h) => (h, MountAccess::ReadWrite),
            Err(err) if js_error_name(&err) == "AbortError" => {
                on_done(Ok("Folder selection cancelled".into()));
                return;
            }
            Err(_) => match call_async(&window, "showDirectoryPicker", &[]).await {
                Ok(h) => (h, MountAccess::Read),
                Err(err) if js_error_name(&err) == "AbortError" => {
                    on_done(Ok("Folder selection cancelled".into()));
                    return;
                }
                Err(err) => {
                    on_done(Err(format!("Folder picker failed: {}", js_error_text(&err))));
                    return;
                }
            },
        };
        let label = js_sys::Reflect::get(&handle, &"name".into())
            .ok()
            .and_then(|v| v.as_string())
            .filter(|s| !s.is_empty());
        let mut files = Vec::new();
        let mut total_bytes = 0usize;
        if let Err(reason) = walk_directory_handle(&handle, "", &mut files, &mut total_bytes).await {
            on_done(Err(reason));
            return;
        }
        let mount_id = next_mount_id("fsa-dir");
        HANDLES.with(|map| {
            map.borrow_mut()
                .insert(mount_id.clone(), RetainedHandle::Directory(handle));
        });
        controller.send_command(
            Request::MountSessionFiles {
                mount_id,
                label,
                access,
                files,
                workbook_file: None,
                dialog: None,
            },
            None,
            move |reply, _| match reply {
                Ok(Reply::SessionMounted { mount, .. }) => on_done(Ok(mount.windows_prefix)),
                Err(err) => on_done(Err(err)),
                _ => on_done(Err("Worker did not confirm the mounted folder".into())),
            },
        );
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (controller, on_done);
    }
}

/// Flush pending writes from writable File System Access API session mounts back to their
/// browser `FileSystemFileHandle` / `FileSystemDirectoryHandle` objects.
pub fn flush_mount_writes(
    writes: Vec<SessionMountWrite>,
    on_done: impl FnOnce(Result<usize, String>) + 'static,
) {
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let mut flushed = 0usize;
        for write in writes {
            let entry = HANDLES.with(|map| {
                map.borrow().get(&write.mount_id).map(|h| match h {
                    RetainedHandle::File(v) => (false, v.clone()),
                    RetainedHandle::Directory(v) => (true, v.clone()),
                })
            });
            let Some((is_dir, handle)) = entry else {
                continue;
            };
            if !is_dir {
                if let Some(bytes) = write.bytes.as_deref() {
                    if let Err(err) = write_file_handle(&handle, bytes).await {
                        on_done(Err(err));
                        return;
                    }
                    flushed += 1;
                }
            } else {
                let parts: Vec<&str> = write
                    .relative_path
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .collect();
                let Some((leaf, parents)) = parts.split_last() else {
                    continue;
                };
                let mut dir = handle;
                let opts = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&opts, &"create".into(), &wasm_bindgen::JsValue::TRUE);
                for segment in parents {
                    match call_async(&dir, "getDirectoryHandle", &[(*segment).into(), opts.clone().into()]).await {
                        Ok(next) => dir = next,
                        Err(err) => {
                            on_done(Err(format!("getDirectoryHandle({segment}): {}", js_error_text(&err))));
                            return;
                        }
                    }
                }
                match write.bytes {
                    Some(bytes) => {
                        let fh = match call_async(&dir, "getFileHandle", &[(*leaf).into(), opts.into()]).await {
                            Ok(fh) => fh,
                            Err(err) => {
                                on_done(Err(format!("getFileHandle({leaf}): {}", js_error_text(&err))));
                                return;
                            }
                        };
                        if let Err(err) = write_file_handle(&fh, &bytes).await {
                            on_done(Err(err));
                            return;
                        }
                        flushed += 1;
                    }
                    None => {
                        let _ = call_async(&dir, "removeEntry", &[(*leaf).into()]).await;
                        flushed += 1;
                    }
                }
            }
        }
        on_done(Ok(flushed));
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (writes, on_done);
    }
}
