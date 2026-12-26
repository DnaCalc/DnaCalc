//! Portable Windows-persona virtual file system for web-wasm and other non-OS hosts (dc-8mc10).
//!
//! Backs the private `C:` drive with a synchronous byte store (OPFS `FileSystemSyncAccessHandle`
//! in a browser dedicated worker, or an in-memory buffer in portable tests) and layers per-session
//! mounts (such as File System Access API picked files/folders) with longest-prefix forward and
//! reverse path resolution.

use calcvba_hal::{
    adapters::wasm::WasmHostServices,
    error::{HalError, HalResult},
    model::{CapabilityId, HalDescriptor, HalProfileId, HostPolicy, WindowsMountAccess},
    traits::{
        ComHal, ConsoleHal, DiagnosticsHal, DynamicLinkHal, EventPumpHal, FileSystemHal,
        HostServices, ProcessEnvHal, TimeLocaleHal, UiInteractionHal,
    },
};
use calcvba_runtime::{
    VarType, Variant,
    ansi::{ansi_decode, ansi_encode},
    bstr::BStr,
    safe_array::SafeArray,
    write_display_text,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::Path,
    rc::Rc,
    sync::Arc,
};

const STORE_MAGIC: &[u8; 8] = b"DNACFS01";

const MODE_INPUT: i32 = 0;
const MODE_OUTPUT: i32 = 1;
const MODE_APPEND: i32 = 2;
const MODE_BINARY: i32 = 3;
const MODE_RANDOM: i32 = 4;

/// The array bit of a value's type.
const VT_ARRAY: u16 = 0x2000;

const VB_READONLY: i32 = 0x0001;
const VB_HIDDEN: i32 = 0x0002;
const VB_SYSTEM: i32 = 0x0004;
const VB_DIRECTORY: i32 = 0x0010;
const VB_ARCHIVE: i32 = 0x0020;
const VB_SETTABLE_ATTRS: i32 = VB_READONLY | VB_HIDDEN | VB_SYSTEM | VB_ARCHIVE;

/// Synchronous persistence for the private `C:` drive.
pub trait SyncBackingStore {
    /// Read the complete serialized store (empty on first open).
    fn read_all(&self) -> Result<Vec<u8>, String>;
    /// Atomically replace the serialized store contents and flush.
    fn write_all(&self, bytes: &[u8]) -> Result<(), String>;
    /// Short identifier for diagnostics (`"opfs-sync"` or `"memory"`).
    fn kind(&self) -> &'static str;
    /// Whether this store is backed by a real browser OPFS synchronous access handle.
    fn is_opfs(&self) -> bool {
        false
    }
    /// Release the underlying handle, if any.
    fn close(&self) {}
}

/// Portable in-memory backing store for tests and non-OPFS fallback.
#[derive(Clone, Default)]
pub struct MemoryBackingStore {
    bytes: Rc<RefCell<Vec<u8>>>,
}

impl MemoryBackingStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Share the same backing buffer across restarts in tests.
    pub fn shared(bytes: Rc<RefCell<Vec<u8>>>) -> Self {
        Self { bytes }
    }
}

impl SyncBackingStore for MemoryBackingStore {
    fn read_all(&self) -> Result<Vec<u8>, String> {
        Ok(self.bytes.borrow().clone())
    }

    fn write_all(&self, bytes: &[u8]) -> Result<(), String> {
        let mut slot = self.bytes.borrow_mut();
        slot.clear();
        slot.extend_from_slice(bytes);
        Ok(())
    }

    fn kind(&self) -> &'static str {
        "memory"
    }
}

/// Summary of one active mount in the Windows path persona.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualMountInfo {
    pub mount_id: String,
    pub windows_prefix: String,
    pub host_prefix: String,
    pub access: WindowsMountAccess,
}

/// One pending write or deletion against a writable session mount.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualMountWrite {
    pub mount_id: String,
    /// Relative POSIX path inside the mount (e.g. `"report.txt"` or `"sub/a.csv"`).
    pub relative_path: String,
    /// `Some(bytes)` for a created or modified file; `None` for a deleted file.
    pub bytes: Option<Vec<u8>>,
}

/// Snapshot of the virtual path persona state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualFsStatus {
    pub backing: String,
    pub opfs_active: bool,
    pub default_file_path: String,
    pub current_directory: String,
    pub mounts: Vec<VirtualMountInfo>,
}

#[derive(Clone, Debug)]
struct Node {
    name: String,
    kind: NodeKind,
    attrs: i32,
    mtime_ms: f64,
}

#[derive(Clone, Debug)]
enum NodeKind {
    Dir(BTreeMap<String, Node>),
    File(Vec<u8>),
}

impl Node {
    fn dir(name: impl Into<String>, mtime_ms: f64) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Dir(BTreeMap::new()),
            attrs: VB_DIRECTORY,
            mtime_ms,
        }
    }

    fn file(name: impl Into<String>, bytes: Vec<u8>, attrs: i32, mtime_ms: f64) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::File(bytes),
            attrs,
            mtime_ms,
        }
    }

    fn is_dir(&self) -> bool {
        matches!(self.kind, NodeKind::Dir(_))
    }

    fn children(&self) -> Option<&BTreeMap<String, Node>> {
        match &self.kind {
            NodeKind::Dir(map) => Some(map),
            NodeKind::File(_) => None,
        }
    }

    fn children_mut(&mut self) -> Option<&mut BTreeMap<String, Node>> {
        match &mut self.kind {
            NodeKind::Dir(map) => Some(map),
            NodeKind::File(_) => None,
        }
    }

    fn ensure_dir_path(&mut self, segments: &[String], mtime_ms: f64) -> Result<(), i32> {
        let mut cursor = self;
        for segment in segments {
            let key = segment.to_lowercase();
            let children = cursor.children_mut().ok_or(76)?;
            if let Some(existing) = children.get(&key)
                && !existing.is_dir()
            {
                return Err(75);
            }
            cursor = children
                .entry(key)
                .or_insert_with(|| Node::dir(segment.clone(), mtime_ms));
        }
        Ok(())
    }

    fn get(&self, segments: &[String]) -> Option<&Node> {
        let mut cursor = self;
        for segment in segments {
            let key = segment.to_lowercase();
            cursor = cursor.children()?.get(&key)?;
        }
        Some(cursor)
    }

    fn get_mut(&mut self, segments: &[String]) -> Option<&mut Node> {
        let mut cursor = self;
        for segment in segments {
            let key = segment.to_lowercase();
            cursor = cursor.children_mut()?.get_mut(&key)?;
        }
        Some(cursor)
    }
}

struct Mount {
    mount_id: String,
    drive: char,
    windows_prefix: Vec<String>,
    host_prefix: String,
    access: WindowsMountAccess,
    persistent: bool,
    /// The one file that can be written, where the person granted a name to save under.
    only: Option<String>,
    root: Node,
    pending_writes: BTreeMap<String, Option<Vec<u8>>>,
}

impl Mount {
    fn windows_prefix_string(&self) -> String {
        if self.windows_prefix.is_empty() {
            format!("{}:\\", self.drive)
        } else {
            format!("{}:\\{}", self.drive, self.windows_prefix.join("\\"))
        }
    }

    fn info(&self) -> VirtualMountInfo {
        VirtualMountInfo {
            mount_id: self.mount_id.clone(),
            windows_prefix: self.windows_prefix_string(),
            host_prefix: self.host_prefix.clone(),
            access: self.access,
        }
    }
}

#[derive(Clone, Debug)]
struct OpenHandle {
    mode: i32,
    position: i32,
    len: i32,
    mount_index: usize,
    rel_segments: Vec<String>,
    is_null: bool,
    /// Opened `Access Read`.
    read_only: bool,
    data: Vec<u8>,
    modified: bool,
    width: i32,
    print_column: i32,
    record_len: i32,
    input_text_eof: bool,
    get_hit_eof: bool,
}

#[derive(Default)]
struct DirCursor {
    active: bool,
    remaining: Vec<String>,
}

struct FsInner {
    backing: Box<dyn SyncBackingStore>,
    backing_note: Option<String>,
    user_name: String,
    default_directory: String,
    current_drive: char,
    drive_dirs: BTreeMap<char, (char, Vec<String>)>,
    mounts: Vec<Mount>,
    next_picked: u64,
    handles: BTreeMap<i32, OpenHandle>,
    dir_state: DirCursor,
    clock_ms: Box<dyn Fn() -> f64>,
}

/// Shared handle to one portable Windows-persona virtual file system (OPFS private `C:` plus
/// File System Access API session mounts).
#[derive(Clone)]
pub struct VirtualFileSystem {
    inner: Rc<RefCell<FsInner>>,
}

impl VirtualFileSystem {
    /// Create a virtual Windows-persona file system backed by `backing` (OPFS sync handle or
    /// memory buffer). Existing persistent `C:` contents are loaded synchronously on construction.
    pub fn new(backing: Box<dyn SyncBackingStore>) -> Self {
        Self::with_clock(backing, Box::new(|| 0.0))
    }

    /// Like [`Self::new`], supplying a wall clock in milliseconds since the Unix epoch.
    pub fn with_clock(backing: Box<dyn SyncBackingStore>, clock_ms: Box<dyn Fn() -> f64>) -> Self {
        let user_name = "Browser".to_owned();
        let default_directory = format!(r"C:\Users\{user_name}\Documents");
        let now = (clock_ms)();
        let mut root = Node::dir("", now);
        let mut backing_note = None;
        let mut needs_seed_flush = false;
        match backing.read_all() {
            Ok(bytes) if !bytes.is_empty() => {
                if let Err(err) = decode_tree(&bytes, &mut root) {
                    backing_note = Some(format!("reset unreadable store: {err}"));
                    root = Node::dir("", now);
                    needs_seed_flush = true;
                }
            }
            Ok(_) => {
                needs_seed_flush = true;
            }
            Err(err) => {
                backing_note = Some(err);
                needs_seed_flush = true;
            }
        }
        let _ = root.ensure_dir_path(
            &["Users".into(), user_name.clone(), "Documents".into()],
            now,
        );
        let _ = root.ensure_dir_path(&["Temp".into()], now);
        if needs_seed_flush {
            let encoded = encode_tree(&root);
            if let Err(err) = backing.write_all(&encoded) {
                backing_note = Some(err);
            }
        }
        let mut drive_dirs = BTreeMap::new();
        drive_dirs.insert(
            'C',
            (
                'C',
                vec!["Users".into(), user_name.clone(), "Documents".into()],
            ),
        );
        let mounts = vec![Mount {
            mount_id: "opfs-c".to_owned(),
            drive: 'C',
            windows_prefix: Vec::new(),
            host_prefix: "/opfs".to_owned(),
            access: WindowsMountAccess::ReadWrite,
            persistent: true,
            only: None,
            root,
            pending_writes: BTreeMap::new(),
        }];
        Self {
            inner: Rc::new(RefCell::new(FsInner {
                backing,
                backing_note,
                user_name,
                default_directory,
                current_drive: 'C',
                drive_dirs,
                mounts,
                next_picked: 1,
                handles: BTreeMap::new(),
                dir_state: DirCursor::default(),
                clock_ms,
            })),
        }
    }

    /// A file system that holds only what the person grants: its `C:` drive is empty and cannot be written.
    pub fn for_grants() -> Self {
        let files = Self::new(Box::new(MemoryBackingStore::new()));
        files.inner.borrow_mut().mounts[0].access = WindowsMountAccess::Read;
        files
    }

    /// Mount a folder in which `name` alone can be written, and return the path to write.
    pub fn mount_for_saving(&self, mount_id: String, name: &str) -> Result<String, String> {
        let info = self.mount_session(mount_id.clone(), None, WindowsMountAccess::ReadWrite, Vec::new())?;
        let mut inner = self.inner.borrow_mut();
        let mount = inner.mounts.iter_mut().find(|mount| mount.mount_id == mount_id).expect("just mounted");
        mount.only = Some(name.to_owned());
        Ok(format!("{}\\{name}", info.windows_prefix))
    }

    /// Build a [`HostServices`] facade over this virtual file system.
    #[expect(
        clippy::arc_with_non_send_sync,
        reason = "DNA Calc consumes Arc-owned hosts; execution stays on the owning VBA thread."
    )]
    pub fn host_services(&self) -> Arc<dyn HostServices> {
        let policy = HostPolicy {
            allow_process_spawn: false,
            allow_dynamic_link: false,
            allow_com_activation: false,
            allow_interaction: false,
            allow_filesystem_mutation: true,
            windows_faithful: true,
            ..HostPolicy::default()
        };
        Arc::new(VirtualHostServices {
            fs: self.clone(),
            fallback: WasmHostServices::new(policy.clone()),
            policy,
            #[cfg(not(target_arch = "wasm32"))]
            native: crate::files::native_local_host(),
        })
    }

    /// Build a [`crate::files::FileSession`] for a project's [`crate::LoadContext`]. Its current directory starts at the default one.
    pub fn file_session(&self) -> crate::files::FileSession {
        let mut session = crate::files::FileSession::from_host(self.host_services());
        let default_dir = self.inner.borrow().default_directory.clone();
        let _ = session.set_default_directory(default_dir);
        session
    }

    /// Create or replace a per-session mount (from the browser File System Access API picker)
    /// under `C:\Users\Browser\Picked\<n>` (or the existing slot if `mount_id` is already mounted).
    pub fn mount_session(
        &self,
        mount_id: String,
        label: Option<&str>,
        access: WindowsMountAccess,
        files: Vec<(String, Vec<u8>)>,
    ) -> Result<VirtualMountInfo, String> {
        if mount_id.trim().is_empty() {
            return Err("session mount requires a non-empty mount_id".into());
        }
        let mut inner = self.inner.borrow_mut();
        let now = (inner.clock_ms)();
        let mut root = Node::dir("", now);
        let file_attrs = match access {
            WindowsMountAccess::Read => VB_ARCHIVE | VB_READONLY,
            WindowsMountAccess::ReadWrite => VB_ARCHIVE,
        };
        for (rel, bytes) in files {
            let parts = parse_relative_posix(&rel)?;
            let Some((file_name, parent)) = parts.split_last() else {
                continue;
            };
            root.ensure_dir_path(parent, now)
                .map_err(|code| format!("invalid mount path {rel:?} (error {code})"))?;
            let dir = root
                .get_mut(parent)
                .and_then(Node::children_mut)
                .ok_or_else(|| format!("mount parent missing for {rel:?}"))?;
            dir.insert(
                file_name.to_lowercase(),
                Node::file(file_name.clone(), bytes, file_attrs, now),
            );
        }

        if let Some(existing) = inner.mounts.iter_mut().find(|m| m.mount_id == mount_id) {
            existing.access = access;
            existing.only = None;
            existing.root = root;
            existing.pending_writes.clear();
            return Ok(existing.info());
        }

        let index = inner.next_picked;
        inner.next_picked += 1;
        let segment = match label.map(sanitize_component).filter(|s| !s.is_empty()) {
            Some(clean) => format!("{index}-{clean}"),
            None => index.to_string(),
        };
        let user = inner.user_name.clone();
        let windows_prefix = vec!["Users".into(), user, "Picked".into(), segment.clone()];
        let host_prefix = format!("/picked/{segment}");
        let mount = Mount {
            mount_id,
            drive: 'C',
            windows_prefix,
            host_prefix,
            access,
            persistent: false,
            only: None,
            root,
            pending_writes: BTreeMap::new(),
        };
        let info = mount.info();
        inner.mounts.push(mount);
        Ok(info)
    }

    /// Reverse-map a host path (e.g. `"/picked/1/data.csv"` or `"/opfs/Users/Browser/Documents/a.txt"`)
    /// through the active mount table into Windows persona form.
    pub fn windows_path_for_host(&self, path: &Path) -> Option<String> {
        let inner = self.inner.borrow();
        inner.windows_path_for_host(path)
    }

    /// Drain pending writes/deletions made to writable session mounts so the page can flush them
    /// back to their File System Access API handles.
    pub fn take_mount_writes(&self) -> Vec<VirtualMountWrite> {
        let mut inner = self.inner.borrow_mut();
        let mut out = Vec::new();
        for mount in &mut inner.mounts {
            if mount.persistent || mount.pending_writes.is_empty() {
                continue;
            }
            let drained = std::mem::take(&mut mount.pending_writes);
            for (relative_path, bytes) in drained {
                out.push(VirtualMountWrite {
                    mount_id: mount.mount_id.clone(),
                    relative_path,
                    bytes,
                });
            }
        }
        out
    }

    /// Number of pending writable session-mount mutations waiting for flush.
    pub fn pending_mount_write_count(&self) -> usize {
        self.inner
            .borrow()
            .mounts
            .iter()
            .filter(|m| !m.persistent)
            .map(|m| m.pending_writes.len())
            .sum()
    }

    /// Current path persona status (backing store kind, default directory, active mounts).
    pub fn status(&self) -> VirtualFsStatus {
        let inner = self.inner.borrow();
        let current_directory = inner
            .cur_dir(None)
            .unwrap_or_else(|_| inner.default_directory.clone());
        VirtualFsStatus {
            backing: match &inner.backing_note {
                Some(note) if !inner.backing.is_opfs() => {
                    format!("{} ({note})", inner.backing.kind())
                }
                _ => inner.backing.kind().to_owned(),
            },
            opfs_active: inner.backing.is_opfs(),
            default_file_path: inner.default_directory.clone(),
            current_directory,
            mounts: inner.mounts.iter().map(Mount::info).collect(),
        }
    }

    /// Flush persistent storage and release the underlying synchronous backing handle.
    pub fn close_backing(&self) {
        let mut inner = self.inner.borrow_mut();
        let _ = inner.persist_opfs();
        inner.backing.close();
    }
}

struct VirtualHostServices {
    fs: VirtualFileSystem,
    fallback: WasmHostServices,
    policy: HostPolicy,
    #[cfg(not(target_arch = "wasm32"))]
    native: Arc<dyn HostServices>,
}

impl VirtualHostServices {
    fn fault(&self, capability: CapabilityId, op: &'static str, code: i32, msg: impl Into<String>) -> HalError {
        HalError::adapter_fault(HalProfileId::Wasm, capability, op, msg).with_host_error_code(code)
    }

    fn i32_arg(&self, value: &Variant, capability: CapabilityId, op: &'static str) -> HalResult<i32> {
        value
            .as_i32()
            .or_else(|| value.as_i16().map(i32::from))
            .or_else(|| value.as_u8().map(i32::from))
            .or_else(|| value.as_bool().map(i32::from))
            .or_else(|| value.as_f64().map(|n| n as i32))
            .or_else(|| value.as_bstr().and_then(|s| s.as_str().trim().parse::<i32>().ok()))
            .ok_or_else(|| self.fault(capability, op, 13, "type mismatch"))
    }

    fn str_arg(&self, value: &Variant, capability: CapabilityId, op: &'static str) -> HalResult<String> {
        if let Some(text) = value.as_bstr() {
            return Ok(text.as_str().to_owned());
        }
        if matches!(value.vtype(), VarType::Empty) {
            return Ok(String::new());
        }
        Err(self.fault(capability, op, 13, "expected string argument"))
    }
}

impl HostServices for VirtualHostServices {
    fn profile(&self) -> HalProfileId {
        HalProfileId::Wasm
    }

    fn descriptor(&self) -> HalDescriptor {
        let mut descriptor = self.fallback.descriptor();
        for cap in &mut descriptor.capabilities {
            if matches!(cap.id, CapabilityId::FileSystemIo | CapabilityId::ProcessEnv) {
                cap.supported = true;
            }
        }
        descriptor
    }

    fn policy(&self) -> &HostPolicy {
        &self.policy
    }

    fn permits_com_activation(&self) -> bool {
        false
    }

    fn console(&self) -> &dyn ConsoleHal {
        self.fallback.console()
    }
    fn ui(&self) -> &dyn UiInteractionHal {
        self.fallback.ui()
    }
    fn events(&self) -> &dyn EventPumpHal {
        self.fallback.events()
    }
    fn fs(&self) -> &dyn FileSystemHal {
        self
    }
    fn process(&self) -> &dyn ProcessEnvHal {
        self
    }
    fn com(&self) -> &dyn ComHal {
        self.fallback.com()
    }
    fn time_locale(&self) -> &dyn TimeLocaleHal {
        #[cfg(not(target_arch = "wasm32"))]
        return self.native.time_locale();
        #[cfg(target_arch = "wasm32")]
        match crate::files::LocalClock::get() {
            Some(clock) => clock,
            None => self.fallback.time_locale(),
        }
    }
    fn dynlink(&self) -> &dyn DynamicLinkHal {
        self.fallback.dynlink()
    }
    fn diag(&self) -> &dyn DiagnosticsHal {
        self.fallback.diag()
    }
}

#[derive(Debug)]
struct ResolvedPath {
    drive: char,
    mount_index: usize,
    rel_segments: Vec<String>,
    full_segments: Vec<String>,
    is_null: bool,
}

impl FsInner {
    fn persist_opfs(&mut self) -> Result<(), i32> {
        let Some(opfs) = self.mounts.first() else {
            return Ok(());
        };
        if !opfs.persistent {
            return Ok(());
        }
        let encoded = encode_tree(&opfs.root);
        self.backing.write_all(&encoded).map_err(|err| {
            self.backing_note = Some(err);
            75
        })
    }

    fn record_mount_mutation(&mut self, mount_index: usize, rel_segments: &[String], bytes: Option<Vec<u8>>) -> Result<(), i32> {
        let persistent = self.mounts[mount_index].persistent;
        if persistent {
            return self.persist_opfs();
        }
        let rel = rel_segments.join("/");
        self.mounts[mount_index].pending_writes.insert(rel, bytes);
        Ok(())
    }

    fn has_drive(&self, drive: char) -> bool {
        let drive = drive.to_ascii_uppercase();
        self.mounts.iter().any(|m| m.drive == drive)
    }

    fn cur_dir(&self, drive: Option<char>) -> Result<String, i32> {
        let drive = drive.map_or(self.current_drive, |c| c.to_ascii_uppercase());
        if !self.has_drive(drive) {
            return Err(68);
        }
        let (spelling, segments) = self
            .drive_dirs
            .get(&drive)
            .map(|(s, segs)| (*s, segs.as_slice()))
            .unwrap_or((drive, &[]));
        if segments.is_empty() {
            Ok(format!("{spelling}:\\"))
        } else {
            Ok(format!("{spelling}:\\{}", segments.join("\\")))
        }
    }

    fn resolve(&self, raw: &str, write: bool, allow_wildcards: bool) -> Result<ResolvedPath, i32> {
        if raw.is_empty() {
            return Err(52);
        }
        if raw.starts_with(r"\\.\") || raw.starts_with(r"\\?\") {
            return Err(52);
        }
        let normalized = raw.replace('\\', "/");
        if normalized.starts_with("//") {
            // Unmapped UNC share.
            return Err(76);
        }
        let (drive, rest) = match normalized.as_bytes() {
            [letter, b':', ..] if letter.is_ascii_alphabetic() => {
                ((*letter as char).to_ascii_uppercase(), &normalized[2..])
            }
            _ => (self.current_drive, normalized.as_str()),
        };
        if rest.contains(':') {
            // Alternate data stream or malformed drive specifier.
            return Err(52);
        }
        if !allow_wildcards && rest.contains(['*', '?']) {
            return Err(52);
        }

        let mut segments: Vec<String> = if !rest.starts_with('/') {
            self.drive_dirs
                .get(&drive)
                .map(|(_, segs)| segs.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        for part in rest.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    segments.pop();
                }
                part => {
                    let cleaned = if part.contains(['*', '?']) {
                        part
                    } else {
                        part.trim_end_matches([' ', '.'])
                    };
                    if cleaned.is_empty() || cleaned.contains(['<', '>', ':', '"', '|', '\0']) {
                        return Err(52);
                    }
                    if is_reserved_non_null(cleaned) {
                        return Err(52);
                    }
                    segments.push(cleaned.to_owned());
                }
            }
        }
        if segments.len() > DEEPEST {
            return Err(76);
        }
        if segments.last().is_some_and(|name| is_null_device(name)) {
            return Ok(ResolvedPath {
                drive,
                mount_index: 0,
                rel_segments: Vec::new(),
                full_segments: segments,
                is_null: true,
            });
        }

        let matched = self
            .mounts
            .iter()
            .enumerate()
            .filter(|(_, m)| m.drive == drive && m.windows_prefix.len() <= segments.len())
            .filter(|(_, m)| {
                m.windows_prefix
                    .iter()
                    .zip(&segments)
                    .all(|(p, s)| p.eq_ignore_ascii_case(s))
            })
            .max_by_key(|(_, m)| m.windows_prefix.len());

        let Some((mount_index, mount)) = matched else {
            return Err(76);
        };
        if write && mount.access == WindowsMountAccess::Read {
            return Err(75);
        }
        let rel_segments = segments[mount.windows_prefix.len()..].to_vec();
        if write
            && let Some(only) = &mount.only
            && !matches!(&rel_segments[..], [name] if name.eq_ignore_ascii_case(only))
        {
            return Err(75);
        }
        Ok(ResolvedPath {
            drive,
            mount_index,
            rel_segments,
            full_segments: segments,
            is_null: false,
        })
    }

    fn windows_path_for_host(&self, path: &Path) -> Option<String> {
        let raw = path.to_str()?.replace('\\', "/");
        let norm = normalize_posix(&raw);
        let best = self
            .mounts
            .iter()
            .filter_map(|mount| {
                let prefix = normalize_posix(&mount.host_prefix);
                if norm == prefix {
                    Some((prefix.len(), mount, ""))
                } else if let Some(rest) = norm.strip_prefix(&prefix)
                    && let Some(rel) = rest.strip_prefix('/')
                {
                    Some((prefix.len(), mount, rel))
                } else {
                    None
                }
            })
            .max_by_key(|(len, _, _)| *len)?;

        let (_, mount, rel) = best;
        let mut parts: Vec<&str> = mount.windows_prefix.iter().map(String::as_str).collect();
        if !rel.is_empty() {
            parts.extend(rel.split('/').filter(|s| !s.is_empty()));
        }
        if parts.is_empty() {
            Some(format!("{}:\\", mount.drive))
        } else {
            Some(format!("{}:\\{}", mount.drive, parts.join("\\")))
        }
    }

    fn first_free_handle(&self, start: i32, end: i32) -> Option<i32> {
        (start..=end).find(|id| !self.handles.contains_key(id))
    }

    fn flush_handle(&mut self, entry: &OpenHandle) -> Result<(), i32> {
        if !entry.modified || entry.is_null {
            return Ok(());
        }
        let now = (self.clock_ms)();
        let Some((file_name, parent)) = entry.rel_segments.split_last() else {
            return Err(75);
        };
        let mount = &mut self.mounts[entry.mount_index];
        if mount.access == WindowsMountAccess::Read {
            return Err(75);
        }
        let parent_dir = mount
            .root
            .get_mut(parent)
            .and_then(Node::children_mut)
            .ok_or(76)?;
        let key = file_name.to_lowercase();
        let canonical_name = parent_dir
            .get(&key)
            .map(|n| n.name.clone())
            .unwrap_or_else(|| file_name.clone());
        let attrs = parent_dir
            .get(&key)
            .map(|n| n.attrs | VB_ARCHIVE)
            .unwrap_or(VB_ARCHIVE);
        parent_dir.insert(
            key,
            Node::file(canonical_name.clone(), entry.data.clone(), attrs, now),
        );
        let mut canonical_rel = parent.to_vec();
        canonical_rel.push(canonical_name);
        self.record_mount_mutation(entry.mount_index, &canonical_rel, Some(entry.data.clone()))
    }
}

impl FileSystemHal for VirtualHostServices {
    fn windows_path_for_host(&self, path: &Path) -> Option<String> {
        self.fs.windows_path_for_host(path)
    }

    fn open_variant(&self, path: Variant, mode: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let mode_raw = self.i32_arg(&mode, cap, "open")?;
        let requested_handle = mode_raw >> 16;
        // The mode, then the Access and Lock clauses. Nothing else opens these files, so a lock changes nothing.
        let mode = mode_raw & 0xF;
        let read_only = matches!(mode, MODE_BINARY | MODE_RANDOM) && (mode_raw >> 4) & 3 == 1;
        let path_text = self.str_arg(&path, cap, "open")?;
        let mut inner = self.fs.inner.borrow_mut();

        let handle = if (1..=511).contains(&requested_handle) {
            if inner.handles.contains_key(&requested_handle) {
                return Err(self.fault(cap, "open", 55, format!("file #{requested_handle} already open")));
            }
            requested_handle
        } else {
            inner
                .first_free_handle(1, 511)
                .ok_or_else(|| self.fault(cap, "open", 67, "too many open files"))?
        };

        let write = mode != MODE_INPUT && !read_only;
        let resolved = inner
            .resolve(&path_text, write, false)
            .map_err(|code| self.fault(cap, "open", code, format!("cannot resolve {path_text:?}")))?;

        if resolved.is_null {
            inner.handles.insert(
                handle,
                OpenHandle {
                    mode,
                    position: 0,
                    len: 0,
                    mount_index: 0,
                    rel_segments: Vec::new(),
                    is_null: true,
                    read_only,
                    data: Vec::new(),
                    modified: false,
                    width: 0,
                    print_column: 0,
                    record_len: 0,
                    input_text_eof: false,
                    get_hit_eof: false,
                },
            );
            return Ok(Variant::from_i32(handle));
        }

        let Some((file_name, parent)) = resolved.rel_segments.split_last() else {
            return Err(self.fault(cap, "open", 75, "cannot open a directory"));
        };
        let now = (inner.clock_ms)();
        let (initial_data, canonical_name, modified) = {
            let mount = &mut inner.mounts[resolved.mount_index];
            let Some(parent_node) = mount.root.get_mut(parent) else {
                return Err(self.fault(cap, "open", 76, "path not found"));
            };
            let Some(children) = parent_node.children_mut() else {
                return Err(self.fault(cap, "open", 76, "path not found"));
            };
            let key = file_name.to_lowercase();
            match mode {
                _ if mode == MODE_INPUT || read_only => {
                    let Some(node) = children.get(&key) else {
                        return Err(self.fault(cap, "open", 53, "file not found"));
                    };
                    match &node.kind {
                        NodeKind::File(bytes) => (bytes.clone(), node.name.clone(), false),
                        NodeKind::Dir(_) => return Err(self.fault(cap, "open", 75, "is a directory")),
                    }
                }
                MODE_OUTPUT => {
                    if let Some(node) = children.get(&key) {
                        if node.is_dir() || (node.attrs & VB_READONLY) != 0 {
                            return Err(self.fault(cap, "open", 75, "path/file access error"));
                        }
                    }
                    let name = children
                        .get(&key)
                        .map(|n| n.name.clone())
                        .unwrap_or_else(|| file_name.clone());
                    children.insert(key, Node::file(name.clone(), Vec::new(), VB_ARCHIVE, now));
                    (Vec::new(), name, true)
                }
                MODE_APPEND | MODE_BINARY | MODE_RANDOM => {
                    if let Some(node) = children.get(&key) {
                        if node.is_dir() || (node.attrs & VB_READONLY) != 0 {
                            return Err(self.fault(cap, "open", 75, "path/file access error"));
                        }
                        let NodeKind::File(bytes) = &node.kind else {
                            unreachable!();
                        };
                        (bytes.clone(), node.name.clone(), false)
                    } else {
                        let name = file_name.clone();
                        children.insert(key, Node::file(name.clone(), Vec::new(), VB_ARCHIVE, now));
                        (Vec::new(), name, true)
                    }
                }
                _ => return Err(self.fault(cap, "open", 54, "bad file mode")),
            }
        };

        let mut canonical_rel = parent.to_vec();
        canonical_rel.push(canonical_name);
        if modified {
            inner
                .record_mount_mutation(resolved.mount_index, &canonical_rel, Some(initial_data.clone()))
                .map_err(|code| self.fault(cap, "open", code, "failed to persist file"))?;
        }
        let len = initial_data.len().min(i32::MAX as usize) as i32;
        inner.handles.insert(
            handle,
            OpenHandle {
                mode,
                position: 0,
                len,
                mount_index: resolved.mount_index,
                rel_segments: canonical_rel,
                is_null: false,
                read_only,
                data: initial_data,
                modified,
                width: 0,
                print_column: 0,
                record_len: 0,
                input_text_eof: false,
                get_hit_eof: false,
            },
        );
        Ok(Variant::from_i32(handle))
    }

    fn open_with_record_len(
        &self,
        path: Variant,
        mode: Variant,
        record_len: Variant,
    ) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let mode_raw = self.i32_arg(&mode, cap, "open")?;
        if !(1..=511).contains(&(mode_raw >> 16)) {
            return Err(self.fault(cap, "open", 52, "bad file number"));
        }
        let len = self.i32_arg(&record_len, cap, "open").unwrap_or(0);
        if len > 32767 {
            return Err(self.fault(cap, "open", 6, "overflow"));
        }
        let handle = self.open_variant(path, mode)?;
        let effective = match (mode_raw & 0xFFFF, len) {
            (MODE_RANDOM, l) if l <= 0 => 128,
            (_, l) => l,
        };
        if effective > 0
            && let Some(id) = handle.as_i32()
            && let Some(entry) = self.fs.inner.borrow_mut().handles.get_mut(&id)
        {
            entry.record_len = effective;
        }
        Ok(handle)
    }

    fn close_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "close")?;
        let mut inner = self.fs.inner.borrow_mut();
        if handle_id == 0 {
            let drained: Vec<OpenHandle> = inner.handles.values().cloned().collect();
            let count = drained.len() as i32;
            inner.handles.clear();
            for entry in drained {
                inner
                    .flush_handle(&entry)
                    .map_err(|code| self.fault(cap, "close", code, "flush failed"))?;
            }
            Ok(Variant::from_i32(count))
        } else if let Some(entry) = inner.handles.remove(&handle_id) {
            inner
                .flush_handle(&entry)
                .map_err(|code| self.fault(cap, "close", code, "flush failed"))?;
            Ok(Variant::from_i32(1))
        } else {
            Err(self.fault(cap, "close", 52, format!("bad file number #{handle_id}")))
        }
    }

    fn free_file_variant(&self, range_selector: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let selector = self.i32_arg(&range_selector, cap, "free_file").unwrap_or(0);
        let (start, end) = if selector != 0 { (256, 511) } else { (1, 255) };
        let inner = self.fs.inner.borrow();
        let next = inner
            .first_free_handle(start, end)
            .ok_or_else(|| self.fault(cap, "free_file", 67, "too many open files"))?;
        Ok(Variant::from_i32(next))
    }

    fn print_line_variant(&self, handle: Variant, data: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "print_line")?;
        let text = data.as_bstr().map(|t| t.as_str().to_owned()).unwrap_or_default();
        let bytes = ansi_encode(&text);
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "print_line", 52, "bad file number"))?;
        if entry.mode == MODE_INPUT {
            return Err(self.fault(cap, "print_line", 54, "bad file mode"));
        }
        let pos = if entry.mode == MODE_APPEND {
            entry.data.len()
        } else {
            entry.position.max(0) as usize
        };
        let end = pos.saturating_add(bytes.len());
        if end > MOST_FILE_BYTES {
            return Err(self.fault(cap, "print_line", 61, "the file would be larger than files here can be"));
        }
        if end > entry.data.len() {
            entry.data.resize(end, 0);
        }
        entry.data[pos..end].copy_from_slice(&bytes);
        entry.modified |= !bytes.is_empty();
        entry.position = if entry.mode == MODE_APPEND {
            entry.position.saturating_add(bytes.len() as i32)
        } else {
            end as i32
        };
        entry.len = entry.data.len() as i32;
        entry.print_column = next_print_column(entry.print_column, &text);
        Ok(Variant::from_i32(0))
    }

    fn print_column_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "print_column")?;
        let inner = self.fs.inner.borrow();
        let entry = inner
            .handles
            .get(&handle_id)
            .ok_or_else(|| self.fault(cap, "print_column", 52, "bad file number"))?;
        Ok(Variant::from_i32(entry.print_column))
    }

    fn print_width_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "print_width")?;
        let inner = self.fs.inner.borrow();
        let entry = inner
            .handles
            .get(&handle_id)
            .ok_or_else(|| self.fault(cap, "print_width", 52, "bad file number"))?;
        Ok(Variant::from_i32(entry.width))
    }

    fn width_variant(&self, handle: Variant, width: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "width")?;
        let width = self.i32_arg(&width, cap, "width")?;
        if !(0..=255).contains(&width) {
            return Err(self.fault(cap, "width", 5, "invalid width"));
        }
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "width", 52, "bad file number"))?;
        entry.width = width;
        Ok(Variant::empty())
    }

    fn write_bytes_variant(&self, handle: Variant, data: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "write_bytes")?;
        let text = format!("{}\r\n", write_display_text(&data));
        let bytes = ansi_encode(&text);
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "write_bytes", 52, "bad file number"))?;
        if entry.mode == MODE_INPUT {
            return Err(self.fault(cap, "write_bytes", 54, "bad file mode"));
        }
        let pos = if entry.mode == MODE_APPEND {
            entry.data.len()
        } else {
            entry.position.max(0) as usize
        };
        let end = pos.saturating_add(bytes.len());
        if end > MOST_FILE_BYTES {
            return Err(self.fault(cap, "write_bytes", 61, "the file would be larger than files here can be"));
        }
        if end > entry.data.len() {
            entry.data.resize(end, 0);
        }
        entry.data[pos..end].copy_from_slice(&bytes);
        entry.modified = true;
        entry.position = if entry.mode == MODE_APPEND {
            entry.position.saturating_add(bytes.len() as i32)
        } else {
            end as i32
        };
        entry.len = entry.data.len() as i32;
        entry.print_column = next_print_column(entry.print_column, &text);
        Ok(Variant::from_i32(bytes.len() as i32))
    }

    fn line_input_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "line_input")?;
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "line_input", 52, "bad file number"))?;
        let pos = entry.position.max(0) as usize;
        if pos >= entry.data.len() {
            return Ok(Variant::from_string(BStr::empty()));
        }
        let remaining = &entry.data[pos..];
        let dos_eof = (entry.mode == MODE_INPUT)
            .then(|| remaining.iter().position(|&b| b == 26))
            .flatten();
        let slice = &remaining[..dos_eof.unwrap_or(remaining.len())];
        let (line_len, advance) = slice
            .iter()
            .position(|&b| b == b'\n')
            .map(|i| {
                if i > 0 && slice[i - 1] == b'\r' {
                    (i - 1, i + 1)
                } else {
                    (i, i + 1)
                }
            })
            .unwrap_or((slice.len(), slice.len()));
        let line = ansi_decode(&slice[..line_len]);
        entry.position += advance as i32;
        if dos_eof == Some(advance) {
            entry.input_text_eof = true;
        }
        Ok(Variant::from_string(line))
    }

    fn input_chars_variant(&self, handle: Variant, count: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "input_chars")?;
        let count = self.i32_arg(&count, cap, "input_chars")?;
        if count < 0 {
            return Err(self.fault(cap, "input_chars", 5, "invalid count"));
        }
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "input_chars", 52, "bad file number"))?;
        if matches!(entry.mode, MODE_OUTPUT | MODE_APPEND) {
            return Err(self.fault(cap, "input_chars", 54, "bad file mode"));
        }
        let pos = entry.position.max(0) as usize;
        let available = entry.data.len().saturating_sub(pos);
        if entry.mode == MODE_INPUT && available < count as usize {
            return Err(self.fault(cap, "input_chars", 62, "input past end of file"));
        }
        let take = (count as usize).min(available);
        let text = ansi_decode(&entry.data[pos..pos + take]);
        entry.position += take as i32;
        Ok(Variant::from_string(text))
    }

    fn read_bytes_variant(&self, handle: Variant, count: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "read_bytes")?;
        let count = self.i32_arg(&count, cap, "read_bytes")?.max(0) as usize;
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "read_bytes", 52, "bad file number"))?;
        let pos = entry.position.max(0) as usize;
        let available = entry.data.len().saturating_sub(pos);
        let actual = count.min(available);
        let text = ansi_decode(&entry.data[pos..pos + actual]);
        entry.position += actual as i32;
        Ok(Variant::from_string(text))
    }

    fn input_fields_variant(&self, handle: Variant, count: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "input_fields")?;
        let count = self.i32_arg(&count, cap, "input_fields")?.max(1) as usize;
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "input_fields", 52, "bad file number"))?;
        let mut cursor = entry.position.max(0) as usize;
        let mut fields = Vec::new();
        while fields.len() < count && cursor < entry.data.len() {
            while cursor < entry.data.len() && matches!(entry.data[cursor], b' ' | b'\t') {
                cursor += 1;
            }
            if cursor >= entry.data.len() {
                break;
            }
            if entry.data[cursor] == b'"' {
                cursor += 1;
                let start = cursor;
                while cursor < entry.data.len() && entry.data[cursor] != b'"' {
                    cursor += 1;
                }
                fields.push(ansi_decode(&entry.data[start..cursor]));
                if cursor < entry.data.len() {
                    cursor += 1;
                }
            } else {
                let start = cursor;
                while cursor < entry.data.len() && !matches!(entry.data[cursor], b',' | b'\r' | b'\n') {
                    cursor += 1;
                }
                fields.push(ansi_decode(&entry.data[start..cursor]).trim().to_owned());
            }
            while cursor < entry.data.len() && matches!(entry.data[cursor], b' ' | b'\t') {
                cursor += 1;
            }
            if cursor < entry.data.len() {
                if entry.data[cursor] == b',' {
                    cursor += 1;
                } else if entry.data[cursor] == b'\r' {
                    cursor += 1;
                    if cursor < entry.data.len() && entry.data[cursor] == b'\n' {
                        cursor += 1;
                    }
                } else if entry.data[cursor] == b'\n' {
                    cursor += 1;
                }
            }
        }
        entry.position = cursor as i32;
        if count == 1 {
            Ok(Variant::from_string(fields.into_iter().next().unwrap_or_default()))
        } else {
            Ok(Variant::from_string(fields.join(",")))
        }
    }

    fn eof_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "eof")?;
        let inner = self.fs.inner.borrow();
        let entry = inner
            .handles
            .get(&handle_id)
            .ok_or_else(|| self.fault(cap, "eof", 52, "bad file number"))?;
        if matches!(entry.mode, MODE_BINARY | MODE_RANDOM) {
            return Ok(Variant::from_i32(i32::from(entry.get_hit_eof)));
        }
        let text_end = entry.mode == MODE_INPUT
            && (entry.input_text_eof || entry.data.get(entry.position as usize) == Some(&26));
        Ok(Variant::from_i32(i32::from(entry.position >= entry.len || text_end)))
    }

    fn lof_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "lof")?;
        let inner = self.fs.inner.borrow();
        let entry = inner
            .handles
            .get(&handle_id)
            .ok_or_else(|| self.fault(cap, "lof", 52, "bad file number"))?;
        Ok(Variant::from_i32(entry.len))
    }

    fn loc_variant(&self, handle: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "loc")?;
        let inner = self.fs.inner.borrow();
        let entry = inner
            .handles
            .get(&handle_id)
            .ok_or_else(|| self.fault(cap, "loc", 52, "bad file number"))?;
        let value = match entry.mode {
            MODE_BINARY => entry.position,
            MODE_RANDOM if entry.record_len > 0 => entry.position / entry.record_len,
            _ => entry.position / 128,
        };
        Ok(Variant::from_i32(value))
    }

    fn seek_variant(&self, handle: Variant, position: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "seek")?;
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "seek", 52, "bad file number"))?;
        if matches!(position.vtype(), VarType::Empty | VarType::Null) {
            let reported = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
                entry.position / entry.record_len + 1
            } else {
                entry.position + 1
            };
            return Ok(Variant::from_i32(reported));
        }
        let pos = self.i32_arg(&position, cap, "seek")?;
        if pos < 1 {
            return Err(self.fault(cap, "seek", 63, "bad record number"));
        }
        entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
            (pos - 1).saturating_mul(entry.record_len)
        } else {
            pos - 1
        };
        entry.input_text_eof = false;
        entry.get_hit_eof = false;
        Ok(Variant::empty())
    }

    fn file_attr_variant(&self, handle: Variant, kind: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "fileattr")?;
        let kind = self.i32_arg(&kind, cap, "fileattr")?;
        if kind != 1 {
            return Err(self.fault(cap, "fileattr", 5, "only FileAttr(n, 1) is supported"));
        }
        let inner = self.fs.inner.borrow();
        let entry = inner
            .handles
            .get(&handle_id)
            .ok_or_else(|| self.fault(cap, "fileattr", 52, "bad file number"))?;
        Ok(Variant::from_i32(match entry.mode {
            MODE_INPUT => 1,
            MODE_OUTPUT => 2,
            MODE_APPEND => 8,
            MODE_BINARY => 32,
            _ => 4,
        }))
    }

    fn put_record_variant(
        &self,
        handle: Variant,
        position: Variant,
        value: Variant,
        fixed: Variant,
    ) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "put")?;
        let fixed_str = self.i32_arg(&fixed, cap, "put").unwrap_or(0) != 0;
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "put", 52, "bad file number"))?;
        if !matches!(entry.mode, MODE_BINARY | MODE_RANDOM) {
            return Err(self.fault(cap, "put", 54, "bad file mode"));
        }
        if !matches!(position.vtype(), VarType::Empty | VarType::Null) {
            let pos = self.i32_arg(&position, cap, "put")?;
            if pos < 1 {
                return Err(self.fault(cap, "put", 63, "bad record number"));
            }
            entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
                (pos - 1).saturating_mul(entry.record_len)
            } else {
                pos - 1
            };
        }
        if entry.read_only {
            return Err(self.fault(cap, "put", 75, "the file is open for reading"));
        }
        // An array is its elements' data alone. Before a dynamic array in a Random file comes a descriptor whose
        // layout the documentation does not give.
        let bytes = match value.as_safearray() {
            Some(array) if entry.mode == MODE_BINARY || array.is_fixed_size() => {
                let mut bytes = Vec::with_capacity(array.len());
                for index in 0..array.len() {
                    let item = array.variant_element(index).map_err(|message| self.fault(cap, "put", 13, message))?;
                    bytes.extend(encode_record(&item, entry.mode, false).ok_or_else(|| self.fault(cap, "put", 13, "unsupported record type"))?);
                }
                bytes
            }
            Some(_) => return Err(self.fault(cap, "put", 13, "a dynamic array in a Random file")),
            None => encode_record(&value, entry.mode, fixed_str)
                .ok_or_else(|| self.fault(cap, "put", 13, "unsupported record type"))?,
        };
        let start = entry.position.max(0) as usize;
        let end = start.saturating_add(bytes.len());
        if end > MOST_FILE_BYTES {
            return Err(self.fault(cap, "put", 61, "the file would be larger than files here can be"));
        }
        if end > entry.data.len() {
            entry.data.resize(end, 0);
        }
        entry.data[start..end].copy_from_slice(&bytes);
        entry.modified = true;
        entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
            entry.position.saturating_add(entry.record_len)
        } else {
            end as i32
        };
        entry.len = entry.data.len() as i32;
        Ok(Variant::empty())
    }

    fn get_record_variant(
        &self,
        handle: Variant,
        position: Variant,
        vtype: Variant,
        str_len: Variant,
    ) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "get")?;
        let code = self.i32_arg(&vtype, cap, "get")? as u16;
        let vt = VarType::from_u16(code & !VT_ARRAY)
            .ok_or_else(|| self.fault(cap, "get", 13, "unknown VarType"))?;
        // For an array the last argument is the array to fill.
        let shape = (code & VT_ARRAY != 0).then(|| str_len.as_safearray()).flatten();
        if code & VT_ARRAY != 0 && shape.is_none() {
            return Err(self.fault(cap, "get", 13, "the target is not an array"));
        }
        let str_len = self.i32_arg(&str_len, cap, "get").unwrap_or(0);
        let mut inner = self.fs.inner.borrow_mut();
        let entry = inner
            .handles
            .get_mut(&handle_id)
            .ok_or_else(|| self.fault(cap, "get", 52, "bad file number"))?;
        if !matches!(entry.mode, MODE_BINARY | MODE_RANDOM) {
            return Err(self.fault(cap, "get", 54, "bad file mode"));
        }
        if !matches!(position.vtype(), VarType::Empty | VarType::Null) {
            let pos = self.i32_arg(&position, cap, "get")?;
            if pos < 1 {
                return Err(self.fault(cap, "get", 63, "bad record number"));
            }
            entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
                (pos - 1).saturating_mul(entry.record_len)
            } else {
                pos - 1
            };
        }
        let start = entry.position.max(0) as usize;
        if let Some(shape) = shape {
            let size = fixed_record_size(vt).ok_or_else(|| self.fault(cap, "get", 13, "unsupported record type"))?;
            let total = size.saturating_mul(shape.len());
            let held = &entry.data[start.min(entry.data.len())..start.saturating_add(total).min(entry.data.len())];
            entry.get_hit_eof = held.len() < total;
            let items = (0..shape.len())
                .map(|index| {
                    let first = (index * size).min(held.len());
                    decode_record(vt, &held[first..(first + size).min(held.len())])
                })
                .collect();
            entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
                entry.position.saturating_add(entry.record_len)
            } else {
                position_at(start.saturating_add(total))
            };
            let element = vt as u16;
            return match shape.bounds() {
                Some(bounds) => SafeArray::from_typed_variants_nd(bounds, element, items),
                None => SafeArray::from_typed_variants(element, items),
            }
            .map(Variant::from_safearray)
            .map_err(|message| self.fault(cap, "get", 5, message));
        }
        if vt == VarType::String {
            let (slice, consumed) = if entry.mode == MODE_RANDOM && str_len <= 0 {
                if start.saturating_add(2) > entry.data.len() {
                    entry.get_hit_eof = true;
                    return Ok(Variant::from_string(BStr::empty()));
                }
                let len = u16::from_le_bytes([entry.data[start], entry.data[start + 1]]) as usize;
                let end = (start + 2 + len).min(entry.data.len());
                (&entry.data[start + 2..end], 2 + len)
            } else {
                let want = str_len.unsigned_abs() as usize;
                let end = start.saturating_add(want);
                entry.get_hit_eof |= end > entry.data.len();
                // `Seek` can go past the end, where there is nothing to read.
                (&entry.data[start.min(entry.data.len())..end.min(entry.data.len())], want)
            };
            let text = ansi_decode(slice);
            entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
                entry.position.saturating_add(entry.record_len)
            } else {
                position_at(start.saturating_add(consumed))
            };
            return Ok(Variant::from_string(text));
        }
        let size = fixed_record_size(vt)
            .ok_or_else(|| self.fault(cap, "get", 13, "unsupported record type"))?;
        let mut buf = vec![0u8; size];
        let held = entry.data.get(start..).unwrap_or_default();
        let avail = held.len().min(size);
        buf[..avail].copy_from_slice(&held[..avail]);
        entry.get_hit_eof |= avail < size;
        entry.position = if entry.mode == MODE_RANDOM && entry.record_len > 0 {
            entry.position.saturating_add(entry.record_len)
        } else {
            position_at(start.saturating_add(size))
        };
        Ok(decode_record(vt, &buf))
    }

    fn kill_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let pattern = self.str_arg(&path, cap, "kill")?;
        let mut inner = self.fs.inner.borrow_mut();
        let resolved = inner
            .resolve(&pattern, true, true)
            .map_err(|code| self.fault(cap, "kill", code, "path error"))?;
        let Some((leaf, parent)) = resolved.rel_segments.split_last() else {
            return Err(self.fault(cap, "kill", 75, "cannot kill mount root"));
        };
        let removed_names: Vec<String> = {
            let mount = &mut inner.mounts[resolved.mount_index];
            let Some(children) = mount.root.get_mut(parent).and_then(Node::children_mut) else {
                return Err(self.fault(cap, "kill", 76, "path not found"));
            };
            let keys: Vec<(String, String)> = children
                .iter()
                .filter(|(_, node)| !node.is_dir() && wildcard_matches(leaf, &node.name))
                .map(|(k, node)| (k.clone(), node.name.clone()))
                .collect();
            if keys.is_empty() {
                return Err(self.fault(cap, "kill", 53, "file not found"));
            }
            let mut names = Vec::with_capacity(keys.len());
            for (k, name) in keys {
                children.remove(&k);
                names.push(name);
            }
            names
        };
        for name in removed_names {
            let mut rel = parent.to_vec();
            rel.push(name);
            inner
                .record_mount_mutation(resolved.mount_index, &rel, None)
                .map_err(|code| self.fault(cap, "kill", code, "persist failed"))?;
        }
        Ok(Variant::from_i32(0))
    }

    fn mkdir_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "mkdir")?;
        let mut inner = self.fs.inner.borrow_mut();
        let resolved = inner
            .resolve(&text, true, false)
            .map_err(|code| self.fault(cap, "mkdir", code, "path error"))?;
        let Some((name, parent)) = resolved.rel_segments.split_last() else {
            return Err(self.fault(cap, "mkdir", 75, "directory already exists"));
        };
        let now = (inner.clock_ms)();
        {
            let mount = &mut inner.mounts[resolved.mount_index];
            let Some(children) = mount.root.get_mut(parent).and_then(Node::children_mut) else {
                return Err(self.fault(cap, "mkdir", 76, "path not found"));
            };
            let key = name.to_lowercase();
            if children.contains_key(&key) {
                return Err(self.fault(cap, "mkdir", 75, "directory already exists"));
            }
            children.insert(key, Node::dir(name.clone(), now));
        }
        if inner.mounts[resolved.mount_index].persistent {
            inner
                .persist_opfs()
                .map_err(|code| self.fault(cap, "mkdir", code, "persist failed"))?;
        }
        Ok(Variant::from_i32(0))
    }

    fn rmdir_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "rmdir")?;
        let mut inner = self.fs.inner.borrow_mut();
        let resolved = inner
            .resolve(&text, true, false)
            .map_err(|code| self.fault(cap, "rmdir", code, "path error"))?;
        let Some((name, parent)) = resolved.rel_segments.split_last() else {
            return Err(self.fault(cap, "rmdir", 75, "cannot remove mount root"));
        };
        {
            let mount = &mut inner.mounts[resolved.mount_index];
            let Some(children) = mount.root.get_mut(parent).and_then(Node::children_mut) else {
                return Err(self.fault(cap, "rmdir", 76, "path not found"));
            };
            let key = name.to_lowercase();
            match children.get(&key) {
                None => return Err(self.fault(cap, "rmdir", 76, "path not found")),
                Some(node) if !node.is_dir() => return Err(self.fault(cap, "rmdir", 76, "not a directory")),
                Some(node) if node.children().is_some_and(|c| !c.is_empty()) => {
                    return Err(self.fault(cap, "rmdir", 75, "directory not empty"));
                }
                Some(_) => {
                    children.remove(&key);
                }
            }
        }
        if inner.mounts[resolved.mount_index].persistent {
            inner
                .persist_opfs()
                .map_err(|code| self.fault(cap, "rmdir", code, "persist failed"))?;
        }
        Ok(Variant::from_i32(0))
    }

    fn cur_dir_variant(&self, drive: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let raw = self.str_arg(&drive, cap, "curdir")?;
        let letter = raw.chars().next();
        if let Some(ch) = letter
            && !ch.is_ascii_alphabetic()
        {
            return Err(self.fault(cap, "curdir", 68, "device unavailable"));
        }
        let inner = self.fs.inner.borrow();
        let path = inner
            .cur_dir(letter)
            .map_err(|code| self.fault(cap, "curdir", code, "device unavailable"))?;
        Ok(Variant::from_string(path))
    }

    fn ch_dir_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "chdir")?;
        if text.is_empty() {
            return Err(self.fault(cap, "chdir", 52, "empty path"));
        }
        let mut inner = self.fs.inner.borrow_mut();
        let resolved = inner
            .resolve(&text, false, false)
            .map_err(|code| self.fault(cap, "chdir", code, "path not found"))?;
        let mount = &inner.mounts[resolved.mount_index];
        let Some(node) = mount.root.get(&resolved.rel_segments) else {
            return Err(self.fault(cap, "chdir", 76, "path not found"));
        };
        if !node.is_dir() {
            return Err(self.fault(cap, "chdir", 76, "not a directory"));
        }
        let spelling = match text.as_bytes() {
            [letter, b':', ..] if letter.is_ascii_alphabetic() => *letter as char,
            _ => inner
                .drive_dirs
                .get(&resolved.drive)
                .map_or(resolved.drive, |(s, _)| *s),
        };
        inner
            .drive_dirs
            .insert(resolved.drive, (spelling, resolved.full_segments));
        Ok(Variant::empty())
    }

    fn ch_drive_variant(&self, drive: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&drive, cap, "chdrive")?;
        if text.is_empty() {
            return Ok(Variant::empty());
        }
        let Some(letter) = text.chars().next().filter(|c| c.is_ascii_alphabetic()) else {
            return Err(self.fault(cap, "chdrive", 5, "invalid drive"));
        };
        let upper = letter.to_ascii_uppercase();
        let mut inner = self.fs.inner.borrow_mut();
        if !inner.has_drive(upper) {
            return Err(self.fault(cap, "chdrive", 68, format!("drive {upper}: unavailable")));
        }
        inner.current_drive = upper;
        Ok(Variant::empty())
    }

    fn file_len_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "filelen")?;
        let inner = self.fs.inner.borrow();
        let resolved = inner
            .resolve(&text, false, false)
            .map_err(|code| self.fault(cap, "filelen", code, "path not found"))?;
        let mount = &inner.mounts[resolved.mount_index];
        let Some(node) = mount.root.get(&resolved.rel_segments) else {
            let parent_ok = resolved
                .rel_segments
                .split_last()
                .and_then(|(_, parent)| mount.root.get(parent))
                .is_some_and(Node::is_dir);
            let code = if parent_ok { 53 } else { 76 };
            return Err(self.fault(cap, "filelen", code, "file not found"));
        };
        match &node.kind {
            NodeKind::File(bytes) => Ok(Variant::from_i32(bytes.len().min(i32::MAX as usize) as i32)),
            NodeKind::Dir(_) => Ok(Variant::from_i32(0)),
        }
    }

    fn file_copy_variant(&self, source: Variant, dest: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let src_text = self.str_arg(&source, cap, "filecopy")?;
        let dst_text = self.str_arg(&dest, cap, "filecopy")?;
        let mut inner = self.fs.inner.borrow_mut();
        let src = inner
            .resolve(&src_text, false, false)
            .map_err(|code| self.fault(cap, "filecopy", code, "source path error"))?;
        let bytes = {
            let mount = &inner.mounts[src.mount_index];
            let Some(node) = mount.root.get(&src.rel_segments) else {
                return Err(self.fault(cap, "filecopy", 53, "source file not found"));
            };
            match &node.kind {
                NodeKind::File(b) => b.clone(),
                NodeKind::Dir(_) => return Err(self.fault(cap, "filecopy", 75, "source is directory")),
            }
        };
        let dst = inner
            .resolve(&dst_text, true, false)
            .map_err(|code| self.fault(cap, "filecopy", code, "destination path error"))?;
        let Some((name, parent)) = dst.rel_segments.split_last() else {
            return Err(self.fault(cap, "filecopy", 75, "invalid destination"));
        };
        let now = (inner.clock_ms)();
        let canonical = {
            let mount = &mut inner.mounts[dst.mount_index];
            let Some(children) = mount.root.get_mut(parent).and_then(Node::children_mut) else {
                return Err(self.fault(cap, "filecopy", 76, "destination path not found"));
            };
            let key = name.to_lowercase();
            if children.get(&key).is_some_and(Node::is_dir) {
                return Err(self.fault(cap, "filecopy", 75, "destination is directory"));
            }
            children.insert(key, Node::file(name.clone(), bytes.clone(), VB_ARCHIVE, now));
            name.clone()
        };
        let mut rel = parent.to_vec();
        rel.push(canonical);
        inner
            .record_mount_mutation(dst.mount_index, &rel, Some(bytes))
            .map_err(|code| self.fault(cap, "filecopy", code, "persist failed"))?;
        Ok(Variant::empty())
    }

    fn get_attr_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "getattr")?;
        let inner = self.fs.inner.borrow();
        let resolved = inner
            .resolve(&text, false, false)
            .map_err(|code| self.fault(cap, "getattr", code, "path not found"))?;
        let mount = &inner.mounts[resolved.mount_index];
        let Some(node) = mount.root.get(&resolved.rel_segments) else {
            let parent_ok = resolved
                .rel_segments
                .split_last()
                .and_then(|(_, parent)| mount.root.get(parent))
                .is_some_and(Node::is_dir);
            let code = if parent_ok { 53 } else { 76 };
            return Err(self.fault(cap, "getattr", code, "file not found"));
        };
        Ok(Variant::from_i32(node.attrs))
    }

    fn set_attr_variant(&self, path: Variant, attributes: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "setattr")?;
        let attrs = self.i32_arg(&attributes, cap, "setattr")?;
        if (attrs & !VB_SETTABLE_ATTRS) != 0 {
            return Err(self.fault(cap, "setattr", 5, "invalid attribute mask"));
        }
        let mut inner = self.fs.inner.borrow_mut();
        let resolved = inner
            .resolve(&text, true, false)
            .map_err(|code| self.fault(cap, "setattr", code, "path not found"))?;
        {
            let mount = &mut inner.mounts[resolved.mount_index];
            let Some(node) = mount.root.get_mut(&resolved.rel_segments) else {
                return Err(self.fault(cap, "setattr", 53, "file not found"));
            };
            let intrinsic = node.attrs & VB_DIRECTORY;
            node.attrs = intrinsic | attrs;
        }
        if inner.mounts[resolved.mount_index].persistent {
            inner
                .persist_opfs()
                .map_err(|code| self.fault(cap, "setattr", code, "persist failed"))?;
        }
        Ok(Variant::empty())
    }

    fn file_date_time_variant(&self, path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let text = self.str_arg(&path, cap, "filedatetime")?;
        let inner = self.fs.inner.borrow();
        let resolved = inner
            .resolve(&text, false, false)
            .map_err(|code| self.fault(cap, "filedatetime", code, "path not found"))?;
        let mount = &inner.mounts[resolved.mount_index];
        let Some(node) = mount.root.get(&resolved.rel_segments) else {
            return Err(self.fault(cap, "filedatetime", 53, "file not found"));
        };
        // 1970-01-01 is Excel/VBA date serial 25569.0.
        let serial = 25_569.0 + node.mtime_ms / 86_400_000.0;
        Ok(Variant::from_date_f64(serial))
    }

    fn name_variant(&self, old_path: Variant, new_path: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let old_text = self.str_arg(&old_path, cap, "name")?;
        let new_text = self.str_arg(&new_path, cap, "name")?;
        let mut inner = self.fs.inner.borrow_mut();
        let old_res = inner
            .resolve(&old_text, true, false)
            .map_err(|code| self.fault(cap, "name", code, "old path error"))?;
        let new_res = inner
            .resolve(&new_text, true, false)
            .map_err(|code| self.fault(cap, "name", code, "new path error"))?;
        let Some((old_name, old_parent)) = old_res.rel_segments.split_last() else {
            return Err(self.fault(cap, "name", 75, "cannot rename mount root"));
        };
        let Some((new_name, new_parent)) = new_res.rel_segments.split_last() else {
            return Err(self.fault(cap, "name", 75, "invalid destination"));
        };
        if inner.mounts[new_res.mount_index]
            .root
            .get(&new_res.rel_segments)
            .is_some()
        {
            return Err(self.fault(cap, "name", 58, "file already exists"));
        }
        // Before the old one goes, it must be sure that the new one can stay.
        if inner.mounts[new_res.mount_index].root.get(new_parent).is_none_or(|parent| !matches!(parent.kind, NodeKind::Dir(_))) {
            return Err(self.fault(cap, "name", 76, "destination path not found"));
        }
        let within = new_res.mount_index == old_res.mount_index
            && new_parent.len() >= old_res.rel_segments.len()
            && old_res.rel_segments.iter().zip(new_parent).all(|(old, new)| old.to_lowercase() == new.to_lowercase());
        if within {
            return Err(self.fault(cap, "name", 75, "a folder can't move into itself"));
        }
        let mut node = {
            let mount = &mut inner.mounts[old_res.mount_index];
            let Some(children) = mount.root.get_mut(old_parent).and_then(Node::children_mut) else {
                return Err(self.fault(cap, "name", 76, "path not found"));
            };
            children
                .remove(&old_name.to_lowercase())
                .ok_or_else(|| self.fault(cap, "name", 53, "file not found"))?
        };
        let old_canonical = node.name.clone();
        node.name = new_name.clone();
        let new_bytes = match &node.kind {
            NodeKind::File(b) => Some(b.clone()),
            NodeKind::Dir(_) => None,
        };
        {
            let mount = &mut inner.mounts[new_res.mount_index];
            let Some(children) = mount.root.get_mut(new_parent).and_then(Node::children_mut) else {
                return Err(self.fault(cap, "name", 76, "destination path not found"));
            };
            children.insert(new_name.to_lowercase(), node);
        }
        let mut old_rel = old_parent.to_vec();
        old_rel.push(old_canonical);
        inner
            .record_mount_mutation(old_res.mount_index, &old_rel, None)
            .map_err(|code| self.fault(cap, "name", code, "persist failed"))?;
        if let Some(bytes) = new_bytes {
            let mut new_rel = new_parent.to_vec();
            new_rel.push(new_name.clone());
            inner
                .record_mount_mutation(new_res.mount_index, &new_rel, Some(bytes))
                .map_err(|code| self.fault(cap, "name", code, "persist failed"))?;
        }
        Ok(Variant::empty())
    }

    fn lock_variant(&self, handle: Variant, _start: Variant, _end: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "lock")?;
        if !self.fs.inner.borrow().handles.contains_key(&handle_id) {
            return Err(self.fault(cap, "lock", 52, "bad file number"));
        }
        Ok(Variant::empty())
    }

    fn unlock_variant(&self, handle: Variant, _start: Variant, _end: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::FileSystemIo;
        let handle_id = self.i32_arg(&handle, cap, "unlock")?;
        if !self.fs.inner.borrow().handles.contains_key(&handle_id) {
            return Err(self.fault(cap, "unlock", 52, "bad file number"));
        }
        Ok(Variant::empty())
    }
}

impl ProcessEnvHal for VirtualHostServices {
    fn command_variant(&self) -> HalResult<Variant> {
        self.fallback.process().command_variant()
    }
    fn get_setting_variant(
        &self,
        a: Variant,
        s: Variant,
        k: Variant,
        d: Variant,
    ) -> HalResult<Variant> {
        self.fallback.process().get_setting_variant(a, s, k, d)
    }
    fn get_all_settings_variant(&self, a: Variant, s: Variant) -> HalResult<Variant> {
        self.fallback.process().get_all_settings_variant(a, s)
    }
    fn save_setting_variant(
        &self,
        a: Variant,
        s: Variant,
        k: Variant,
        v: Variant,
    ) -> HalResult<Variant> {
        self.fallback.process().save_setting_variant(a, s, k, v)
    }
    fn delete_setting_variant(&self, a: Variant, s: Variant, k: Variant) -> HalResult<Variant> {
        self.fallback.process().delete_setting_variant(a, s, k)
    }
    fn shell_variant(&self, c: Variant, w: Variant) -> HalResult<Variant> {
        self.fallback.process().shell_variant(c, w)
    }

    fn environ_variant(&self, key: Variant) -> HalResult<Variant> {
        let user = self.fs.inner.borrow().user_name.clone();
        let vars: [(&str, String); 10] = [
            ("HOMEDRIVE", "C:".into()),
            ("HOMEPATH", format!(r"\Users\{user}")),
            ("LOCALAPPDATA", format!(r"C:\Users\{user}\AppData\Local")),
            ("OS", "Windows_NT".into()),
            ("PROCESSOR_ARCHITECTURE", "AMD64".into()),
            ("TEMP", r"C:\Temp".into()),
            ("TMP", r"C:\Temp".into()),
            ("USERNAME", user.clone()),
            ("USERPROFILE", format!(r"C:\Users\{user}")),
            ("WINDIR", r"C:\Windows".into()),
        ];
        if let Some(name) = key.as_bstr() {
            let wanted = name.as_str();
            let value = vars
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(&wanted))
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            return Ok(Variant::from_string(value));
        }
        let index = self
            .i32_arg(&key, CapabilityId::ProcessEnv, "environ")
            .unwrap_or(0);
        if index <= 0 {
            return Err(self.fault(CapabilityId::ProcessEnv, "environ", 5, "invalid Environ index"));
        }
        let entry = vars
            .get((index - 1) as usize)
            .map(|(k, v)| format!("{k}={v}"))
            .unwrap_or_default();
        Ok(Variant::from_string(entry))
    }

    fn dir_variant(&self, path: Variant, attrs: Variant) -> HalResult<Variant> {
        let cap = CapabilityId::ProcessEnv;
        let is_continuation = match path.vtype() {
            VarType::Empty | VarType::Null => true,
            VarType::String => false,
            _ => self.i32_arg(&path, cap, "dir").unwrap_or(1) == 0,
        };
        let mut inner = self.fs.inner.borrow_mut();
        if is_continuation {
            if !inner.dir_state.active {
                return Err(self.fault(cap, "dir", 5, "Dir() has no active search"));
            }
            let next = if inner.dir_state.remaining.is_empty() {
                inner.dir_state.active = false;
                String::new()
            } else {
                inner.dir_state.remaining.remove(0)
            };
            return Ok(Variant::from_string(next));
        }

        let raw = self.str_arg(&path, cap, "dir")?;
        let attr_mask = self.i32_arg(&attrs, cap, "dir").unwrap_or(0);
        let pattern_text = if raw.is_empty() { "*".to_owned() } else { raw.clone() };
        let resolved = inner
            .resolve(&pattern_text, false, true)
            .map_err(|code| self.fault(cap, "dir", code, "path not found"))?;
        let include_dirs = (attr_mask & VB_DIRECTORY) != 0;
        let include_hidden = (attr_mask & VB_HIDDEN) != 0;
        let include_system = (attr_mask & VB_SYSTEM) != 0;

        let mut names = Vec::new();
        let mount = &inner.mounts[resolved.mount_index];
        let (parent_segments, pattern) = if raw.ends_with(['\\', '/'])
            || resolved.rel_segments.is_empty()
        {
            (resolved.rel_segments.as_slice(), "*")
        } else {
            let (leaf, parent) = resolved.rel_segments.split_last().expect("non-empty");
            (parent, leaf.as_str())
        };
        if let Some(dir_node) = mount.root.get(parent_segments)
            && let Some(children) = dir_node.children()
        {
            for child in children.values() {
                if child.is_dir() && !include_dirs {
                    continue;
                }
                if (child.attrs & VB_HIDDEN) != 0 && !include_hidden {
                    continue;
                }
                if (child.attrs & VB_SYSTEM) != 0 && !include_system {
                    continue;
                }
                if wildcard_matches(pattern, &child.name) {
                    names.push(child.name.clone());
                }
            }
        }
        // NTFS order: sorted by upper-cased name (PORTABLE_EXECUTION.md 4.4).
        names.sort_by(|a, b| a.to_uppercase().cmp(&b.to_uppercase()));
        let first = names.first().cloned().unwrap_or_default();
        inner.dir_state.active = !names.is_empty();
        inner.dir_state.remaining = if names.len() > 1 {
            names.drain(1..).collect()
        } else {
            Vec::new()
        };
        Ok(Variant::from_string(first))
    }
}

fn is_null_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    stem.eq_ignore_ascii_case("NUL")
}

fn is_reserved_non_null(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn sanitize_component(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('.')
        .to_owned()
}

fn normalize_posix(path: &str) -> String {
    let parts: Vec<&str> = path
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() {
        "/".into()
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// The most bytes one file here holds: all of them are in memory.
const MOST_FILE_BYTES: usize = 256 * 1024 * 1024;
/// The deepest folder. A longer path than Windows' own 260 characters could not name one much deeper.
const DEEPEST: usize = 128;

/// A place in a file as VBA counts it.
fn position_at(offset: usize) -> i32 {
    i32::try_from(offset).unwrap_or(i32::MAX)
}

fn parse_relative_posix(rel: &str) -> Result<Vec<String>, String> {
    let normalized = rel.replace('\\', "/");
    let mut out = Vec::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(format!("mount path {rel:?} cannot contain '..'")),
            other => {
                if other.contains(['<', '>', ':', '"', '|', '?', '*', '\0']) {
                    return Err(format!("invalid path component {other:?}"));
                }
                out.push(other.to_owned());
            }
        }
    }
    if out.len() > DEEPEST {
        return Err(format!("a path of more than {DEEPEST} folders"));
    }
    Ok(out)
}

/// Windows wildcard matching (`*.*` matches names without a dot, case-insensitive).
fn wildcard_matches(pattern: &str, candidate: &str) -> bool {
    let pat = pattern.to_uppercase();
    let cand = candidate.to_uppercase();
    if pat == "*" || pat == "*.*" {
        return true;
    }
    glob_match(pat.as_bytes(), cand.as_bytes())
}

fn glob_match(pat: &[u8], text: &[u8]) -> bool {
    let (mut pi, mut ti) = (0, 0);
    let (mut star_p, mut star_t) = (None, 0);
    while ti < text.len() {
        if pi < pat.len() && (pat[pi] == b'?' || pat[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pat.len() && pat[pi] == b'*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == b'*' {
        pi += 1;
    }
    pi == pat.len()
}

fn next_print_column(mut col: i32, text: &str) -> i32 {
    for ch in text.chars() {
        if ch == '\n' || ch == '\r' {
            col = 0;
        } else {
            col = col.saturating_add(1);
        }
    }
    col
}

fn fixed_record_size(vt: VarType) -> Option<usize> {
    Some(match vt {
        VarType::Byte => 1,
        VarType::Integer | VarType::Boolean => 2,
        VarType::Long | VarType::Single => 4,
        VarType::Double | VarType::Currency | VarType::Date | VarType::LongLong => 8,
        _ => return None,
    })
}

/// `None` for a value that has no form in a file here.
fn encode_record(value: &Variant, mode: i32, fixed_str: bool) -> Option<Vec<u8>> {
    Some(match value.vtype() {
        VarType::Byte => vec![value.as_u8().unwrap_or(0)],
        VarType::Integer => value.as_i16().unwrap_or(0).to_le_bytes().to_vec(),
        VarType::Boolean => (if value.as_bool().unwrap_or(false) { -1i16 } else { 0 })
            .to_le_bytes()
            .to_vec(),
        VarType::Long => value.as_i32().unwrap_or(0).to_le_bytes().to_vec(),
        VarType::Single => value.as_f32().unwrap_or(0.0).to_le_bytes().to_vec(),
        VarType::Double | VarType::Date => value.as_f64().unwrap_or(0.0).to_le_bytes().to_vec(),
        VarType::LongLong => value.as_i64().unwrap_or(0).to_le_bytes().to_vec(),
        VarType::String => {
            let ansi = value
                .as_bstr()
                .map(|s| ansi_encode(&s.as_str()))
                .unwrap_or_default();
            if mode == MODE_RANDOM && !fixed_str {
                let len = ansi.len().min(u16::MAX as usize);
                let mut out = (len as u16).to_le_bytes().to_vec();
                out.extend_from_slice(&ansi[..len]);
                out
            } else {
                ansi
            }
        }
        VarType::Currency => value.as_currency_scaled_i64()?.to_le_bytes().to_vec(),
        VarType::Empty => Vec::new(),
        _ => return None,
    })
}

fn decode_record(vt: VarType, bytes: &[u8]) -> Variant {
    fn arr<const N: usize>(b: &[u8]) -> [u8; N] {
        let mut out = [0u8; N];
        let n = b.len().min(N);
        out[..n].copy_from_slice(&b[..n]);
        out
    }
    match vt {
        VarType::Byte => Variant::from_u8(bytes.first().copied().unwrap_or(0)),
        VarType::Integer => Variant::from_i16(i16::from_le_bytes(arr(bytes))),
        VarType::Boolean => Variant::from_bool(i16::from_le_bytes(arr(bytes)) != 0),
        VarType::Long => Variant::from_i32(i32::from_le_bytes(arr(bytes))),
        VarType::Single => Variant::from_f32(f32::from_le_bytes(arr(bytes))),
        VarType::Double => Variant::from_f64(f64::from_le_bytes(arr(bytes))),
        VarType::Currency => Variant::from_currency_scaled_i64(i64::from_le_bytes(arr(bytes))),
        VarType::Date => Variant::from_date_f64(f64::from_le_bytes(arr(bytes))),
        VarType::LongLong => Variant::from_i64(i64::from_le_bytes(arr(bytes))),
        _ => Variant::empty(),
    }
}

fn encode_tree(root: &Node) -> Vec<u8> {
    let mut entries: Vec<(u8, i32, f64, String, &[u8])> = Vec::new();
    fn walk<'a>(node: &'a Node, prefix: &str, out: &mut Vec<(u8, i32, f64, String, &'a [u8])>) {
        if let NodeKind::Dir(children) = &node.kind {
            for child in children.values() {
                let path = if prefix.is_empty() {
                    child.name.clone()
                } else {
                    format!("{prefix}/{}", child.name)
                };
                match &child.kind {
                    NodeKind::Dir(_) => {
                        out.push((0, child.attrs, child.mtime_ms, path.clone(), &[]));
                        walk(child, &path, out);
                    }
                    NodeKind::File(bytes) => {
                        out.push((1, child.attrs, child.mtime_ms, path, bytes.as_slice()));
                    }
                }
            }
        }
    }
    walk(root, "", &mut entries);
    let mut buf = Vec::with_capacity(12 + entries.len() * 32);
    buf.extend_from_slice(STORE_MAGIC);
    buf.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (kind, attrs, mtime, path, data) in entries {
        buf.push(kind);
        buf.extend_from_slice(&attrs.to_le_bytes());
        buf.extend_from_slice(&mtime.to_le_bytes());
        let path_bytes = path.as_bytes();
        buf.extend_from_slice(&(path_bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(path_bytes);
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(data);
    }
    buf
}

fn decode_tree(bytes: &[u8], root: &mut Node) -> Result<(), String> {
    if bytes.len() < 12 || &bytes[..8] != STORE_MAGIC {
        return Err("invalid virtual FS header".into());
    }
    let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let mut cursor = 12usize;
    let take = |cursor: &mut usize, n: usize| -> Result<&[u8], String> {
        let end = cursor.checked_add(n).ok_or("store offset overflow")?;
        if end > bytes.len() {
            return Err("truncated virtual FS store".into());
        }
        let slice = &bytes[*cursor..end];
        *cursor = end;
        Ok(slice)
    };
    for _ in 0..count {
        let kind = take(&mut cursor, 1)?[0];
        let attrs = i32::from_le_bytes(take(&mut cursor, 4)?.try_into().unwrap());
        let mtime = f64::from_le_bytes(take(&mut cursor, 8)?.try_into().unwrap());
        let path_len = u32::from_le_bytes(take(&mut cursor, 4)?.try_into().unwrap()) as usize;
        let path = std::str::from_utf8(take(&mut cursor, path_len)?)
            .map_err(|_| "invalid utf-8 path in virtual FS store")?;
        let data_len = u32::from_le_bytes(take(&mut cursor, 4)?.try_into().unwrap()) as usize;
        let data = take(&mut cursor, data_len)?.to_vec();
        let segments = parse_relative_posix(path)?;
        let Some((leaf, parent)) = segments.split_last() else {
            continue;
        };
        let _ = root.ensure_dir_path(parent, mtime);
        if let Some(children) = root.get_mut(parent).and_then(Node::children_mut) {
            let key = leaf.to_lowercase();
            match kind {
                0 => {
                    children.entry(key).or_insert_with(|| Node {
                        name: leaf.clone(),
                        kind: NodeKind::Dir(BTreeMap::new()),
                        attrs: attrs | VB_DIRECTORY,
                        mtime_ms: mtime,
                    });
                }
                1 => {
                    children.insert(key, Node::file(leaf.clone(), data, attrs, mtime));
                }
                _ => return Err(format!("unknown virtual FS entry kind {kind}")),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Seek` past the end reads nothing and grows no file past what files here hold, and a file that can't be renamed
    /// stays.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_far_position_and_a_failed_rename_lose_nothing() {
        let files = VirtualFileSystem::new(Box::new(MemoryBackingStore::new())).host_services();
        let files = files.fs();
        let name = |name: &str| Variant::from_string(format!(r"C:\Users\Browser\Documents\{name}").as_str());
        let n = Variant::from_i32;
        let far = files.open_variant(name("far.bin"), n((1 << 16) | MODE_BINARY)).unwrap();
        for (kind, length) in [(VarType::String, -5), (VarType::String, i32::MIN), (VarType::Long, 0)] {
            let kind = n(i32::from(kind as u16));
            assert!(files.get_record_variant(far.clone(), n(100), kind.clone(), n(length)).is_ok());
            assert!(files.get_record_variant(far.clone(), n(i32::MAX), kind, n(length)).is_ok());
        }
        let grown = files.put_record_variant(far.clone(), n(i32::MAX), Variant::from_u8(1), n(0));
        assert_eq!(grown.unwrap_err().host_error_code, Some(61));
        files.put_record_variant(far.clone(), n(3), Variant::from_u8(7), n(0)).unwrap();
        files.close_variant(far).unwrap();
        for (to, why) in [("missing\\far.bin", 76), ("far.bin\\far.bin", 76)] {
            assert_eq!(files.name_variant(name("far.bin"), name(to)).unwrap_err().host_error_code, Some(why), "{to}");
        }
        let into_itself = files.name_variant(Variant::from_string(r"C:\Users\Browser"), name("Browser"));
        assert_eq!(into_itself.unwrap_err().host_error_code, Some(75));
        assert_eq!(files.file_len_variant(name("far.bin")).unwrap().as_i32(), Some(3));
    }

    /// A whole file of bytes is written and read again, as `Put #1, , bytes` and `Open For Binary Access Read`
    /// with `Get #1, , bytes` do.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn arrays_are_written_and_read_and_access_read_writes_nothing() {
        let files = VirtualFileSystem::new(Box::new(MemoryBackingStore::new())).host_services();
        let files = files.fs();
        let path = || Variant::from_string(r"C:\Users\Browser\Documents\bytes.bin");
        let read_only = Variant::from_i32((1 << 16) | (1 << 4) | MODE_BINARY);
        assert_eq!(files.open_variant(path(), read_only.clone()).unwrap_err().host_error_code, Some(53));

        let bytes = |values: &[u8]| {
            let items = values.iter().copied().map(Variant::from_u8).collect();
            Variant::from_safearray(SafeArray::from_typed_variants(VarType::Byte as u16, items).unwrap())
        };
        let handle = files.open_variant(path(), Variant::from_i32((1 << 16) | MODE_BINARY)).unwrap();
        files.put_record_variant(handle.clone(), Variant::empty(), bytes(&[1, 2, 250, 0]), Variant::from_i32(0)).unwrap();
        files.close_variant(handle).unwrap();

        let handle = files.open_variant(path(), read_only).unwrap();
        assert_eq!(files.lof_variant(handle.clone()).unwrap().as_i32(), Some(4));
        let kind = Variant::from_i32(i32::from(VT_ARRAY | VarType::Byte as u16));
        let read = files.get_record_variant(handle.clone(), Variant::empty(), kind, bytes(&[0; 4])).unwrap();
        let read = read.as_safearray().unwrap();
        let read: Vec<_> = (0..read.len()).map(|index| read.variant_element(index).unwrap().as_u8().unwrap()).collect();
        assert_eq!(read, [1, 2, 250, 0]);
        let written = files.put_record_variant(handle.clone(), Variant::empty(), Variant::from_u8(1), Variant::from_i32(0));
        assert_eq!(written.unwrap_err().host_error_code, Some(75));
        files.close_variant(handle).unwrap();
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn private_c_drive_persists_across_restarts_and_session_mounts_reverse_map() {
        let shared = Rc::new(RefCell::new(Vec::new()));
        let fs1 = VirtualFileSystem::new(Box::new(MemoryBackingStore::shared(shared.clone())));
        let host1 = fs1.host_services();

        // Default directory and private C: write.
        assert_eq!(
            host1
                .fs()
                .cur_dir_variant(Variant::from_string(""))
                .unwrap()
                .as_bstr()
                .unwrap()
                .as_str(),
            r"C:\Users\Browser\Documents"
        );
        let h = host1
            .fs()
            .open_variant(
                Variant::from_string(r"C:\Users\Browser\Documents\note.txt"),
                Variant::from_i32((1 << 16) | MODE_OUTPUT),
            )
            .unwrap();
        host1
            .fs()
            .print_line_variant(h.clone(), Variant::from_string("persisted line\r\n"))
            .unwrap();
        host1.fs().close_variant(h).unwrap();

        // Reload a fresh VirtualFileSystem over the same backing store (simulating worker restart).
        let fs2 = VirtualFileSystem::new(Box::new(MemoryBackingStore::shared(shared)));
        let host2 = fs2.host_services();
        let h2 = host2
            .fs()
            .open_variant(
                Variant::from_string(r"c:\users\browser\documents\NOTE.TXT"),
                Variant::from_i32((1 << 16) | MODE_INPUT),
            )
            .unwrap();
        let line = host2.fs().line_input_variant(h2.clone()).unwrap();
        assert_eq!(line.as_bstr().unwrap().as_str(), "persisted line");
        host2.fs().close_variant(h2).unwrap();

        // Read-only session mount reverse-maps and refuses writes with VBA error 75.
        let ro = fs2
            .mount_session(
                "pick-open-1".into(),
                None,
                WindowsMountAccess::Read,
                vec![("sales.csv".into(), b"a,1\r\n".to_vec())],
            )
            .unwrap();
        assert_eq!(ro.windows_prefix, r"C:\Users\Browser\Picked\1");
        assert_eq!(
            host2
                .fs()
                .windows_path_for_host(Path::new("/picked/1/sales.csv")),
            Some(r"C:\Users\Browser\Picked\1\sales.csv".into())
        );
        let err = host2
            .fs()
            .open_variant(
                Variant::from_string(r"C:\Users\Browser\Picked\1\sales.csv"),
                Variant::from_i32((1 << 16) | MODE_OUTPUT),
            )
            .unwrap_err();
        assert_eq!(err.host_error_code, Some(75));

        // Read-write session mount records pending writes for flush back to the picker handle.
        let rw = fs2
            .mount_session(
                "pick-save-1".into(),
                None,
                WindowsMountAccess::ReadWrite,
                vec![("out.txt".into(), Vec::new())],
            )
            .unwrap();
        assert_eq!(rw.windows_prefix, r"C:\Users\Browser\Picked\2");
        let h3 = host2
            .fs()
            .open_variant(
                Variant::from_string(r"C:\Users\Browser\Picked\2\out.txt"),
                Variant::from_i32((1 << 16) | MODE_OUTPUT),
            )
            .unwrap();
        host2
            .fs()
            .print_line_variant(h3.clone(), Variant::from_string("saved\r\n"))
            .unwrap();
        host2.fs().close_variant(h3).unwrap();
        let writes = fs2.take_mount_writes();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].mount_id, "pick-save-1");
        assert_eq!(writes[0].relative_path, "out.txt");
        assert_eq!(writes[0].bytes.as_deref(), Some(&b"saved\r\n"[..]));

        // Unmapped drive raises 68 on ChDrive and 76 on Open.
        assert_eq!(
            host2
                .fs()
                .ch_drive_variant(Variant::from_string("Q"))
                .unwrap_err()
                .host_error_code,
            Some(68)
        );
        assert_eq!(
            host2
                .fs()
                .open_variant(
                    Variant::from_string(r"Q:\missing.txt"),
                    Variant::from_i32((1 << 16) | MODE_INPUT),
                )
                .unwrap_err()
                .host_error_code,
            Some(76)
        );
    }
}
