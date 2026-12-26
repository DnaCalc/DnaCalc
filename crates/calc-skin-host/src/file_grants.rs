//! The files a person grants a macro (dc-2qcff). A page's macro has a file system of its own that holds nothing else:
//! what the person opened can be read there, and what they named to save can be written there and goes back to
//! their page.

use crate::{Connection, State};
use calc_host_vba::files::{FileSession, VirtualFileSystem, WindowsMountAccess};
use calc_host_vba::{DialogReply, Placement};
use calc_skin::{Envelope, GrantedFile, Message, Packet};
use std::collections::BTreeMap;

/// A file chosen in an open prompt, or one of a chosen folder. `content` is `None` for a name to save under.
pub(crate) struct Grant {
    pub connection: u64,
    pub file: GrantedFile,
    pub content: Option<Vec<u8>>,
}

pub(crate) struct Written {
    connection: u64,
    file: GrantedFile,
    bytes: Vec<u8>,
}

/// The file system of one workbook's macros on a page.
pub(crate) struct GrantedFiles {
    files: VirtualFileSystem,
    saves: BTreeMap<String, (u64, GrantedFile)>,
}

impl Default for GrantedFiles {
    fn default() -> Self {
        Self { files: VirtualFileSystem::for_grants(), saves: BTreeMap::new() }
    }
}

impl GrantedFiles {
    /// Put what the person chose in one prompt where the macro finds it: the paths it gets.
    fn take(&mut self, grants: Vec<Grant>) -> Result<Vec<String>, String> {
        let Some(first) = grants.first() else { return Err("Nothing was granted".into()) };
        let mount = first.file.handle.clone();
        if first.content.is_none() {
            let path = self.files.mount_for_saving(mount.clone(), &first.file.name)?;
            self.saves.insert(mount, (first.connection, first.file.clone()));
            return Ok(vec![path]);
        }
        let folder = first.file.name.split_once('/').map(|(folder, _)| folder.to_owned());
        let names: Vec<_> = grants.iter().map(|grant| grant.file.name.clone()).collect();
        let files = grants.into_iter().map(|grant| (grant.file.name, grant.content.unwrap_or_default())).collect();
        let info = self.files.mount_session(mount, None, WindowsMountAccess::Read, files)?;
        if let Some(folder) = folder {
            return Ok(vec![format!("{}\\{folder}", info.windows_prefix)]);
        }
        Ok(names.into_iter().map(|name| format!("{}\\{name}", info.windows_prefix)).collect())
    }

    fn written(&mut self) -> Vec<Written> {
        let writes = self.files.take_mount_writes().into_iter();
        writes.filter_map(|write| {
            let (connection, file) = self.saves.get(&write.mount_id)?.clone();
            Some(Written { connection, file, bytes: write.bytes? })
        }).collect()
    }
}

impl State {
    /// Where this workbook's VBA loads: in this runtime, on a page with the files granted there.
    pub(crate) fn placement(&self) -> Placement {
        let placement = Placement::in_runtime(&self.runtime, self.workbook);
        match &self.macros.files {
            Some(granted) => placement.with_files(FileSession::from_host(granted.files.host_services())),
            None => match &self.macros.own_files {
                Some(Ok(files)) => placement.with_files(files.clone()),
                _ => placement,
            },
        }
    }

    /// The reply to a macro's file dialog that was answered with files.
    pub(crate) fn grant_files(&mut self) -> DialogReply {
        let chosen = std::mem::take(&mut self.surfaces.chosen);
        match self.macros.files.as_mut().map(|files| files.take(chosen)) {
            Some(Ok(paths)) => DialogReply::Files(paths),
            _ => DialogReply::Unavailable,
        }
    }

    pub(crate) fn has_written_file(&self, connection: u64) -> bool {
        self.written_files.iter().any(|file| file.connection == connection)
    }

    /// What the macro wrote so far goes to the pages that granted the names.
    pub(crate) fn collect_written_files(&mut self) {
        if let Some(files) = &mut self.macros.files {
            self.written_files.extend(files.written());
        }
    }
}

impl Connection {
    pub(crate) fn written_files(&self, state: &mut State) -> Vec<Packet> {
        state.collect_written_files();
        let (mine, rest) = std::mem::take(&mut state.written_files).into_iter().partition(|file: &Written| file.connection == self.id);
        state.written_files = rest;
        mine.into_iter()
            .map(|Written { file, bytes, .. }| Packet { envelope: Envelope::new(0, Message::FileWritten(file)), bytes: Some(bytes) })
            .collect()
    }
}
