//! Asks the site for a newer release and prepares it: every new file is made in a folder of its own, by a patch where one
//! fits the installed file, and checked against the signed list. The installed program is only read.
use crate::{
    patch,
    place::{LIST, PREPARING, Place, SIGNATURE, lock_file},
    release::{MOST_LIST, NewFile, Release, Sent, read_signed},
    sha256, sha256_of,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};

/// One download: the address and the most bytes it may have. The answer is the whole body of a plain success, no redirect
/// followed; `None` when the site says that there is no such file; anything else is an error to show in a log.
pub type Get<'a> = dyn Fn(&str, u64) -> Result<Option<Vec<u8>>, String> + 'a;

/// What asking came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// The program is the newest, or another DNA Calc is preparing the update now.
    Nothing,
    /// Prepared: [`crate::finish`] can install it.
    Ready(Release),
    /// There is a newer one, and the program's folder belongs to somebody else: a package of the system, a company's setup.
    Elsewhere(Release),
}

impl Place {
    /// Looks for a release above this program's build, or for files of this build that are not here, and prepares it.
    pub fn check(&self, get: &Get<'_>) -> Result<Found, String> {
        let site = &self.program.site;
        // Before the first release's list is out there is none.
        let Some(list) = get(&format!("{site}{LIST}"), MOST_LIST)? else { return Ok(Found::Nothing) };
        let signature = get(&format!("{site}{SIGNATURE}"), MOST_LIST)?.ok_or("the list of the update has no signature")?;
        let keys: Vec<_> = self.program.keys.iter().map(String::as_str).collect();
        let release = read_signed(&list, &signature, &keys, &self.program.product)?;
        if !self.wants(&release) {
            return Ok(Found::Nothing);
        }
        if !release.files.iter().any(|file| file.name == self.exe) {
            return Err(format!("the update does not have {}", self.exe));
        }
        if !self.can_write() {
            return Ok(Found::Elsewhere(release));
        }
        let failed = |why: std::io::Error| format!("the update cannot be prepared: {why}");
        let preparing = lock_file(&self.state.join(PREPARING)).map_err(failed)?;
        if preparing.try_lock().is_err() {
            return Ok(Found::Nothing);
        }
        if self.ready().is_some_and(|ready| ready.build >= release.build) {
            return Ok(self.ready().map_or(Found::Nothing, Found::Ready));
        }
        let coming = self.state.join("coming");
        clear(&coming).map_err(failed)?;
        fs::create_dir_all(&coming).map_err(failed)?;
        for file in &release.files {
            let installed = sha256_of(&self.install.join(&file.name)).unwrap_or_default();
            // The program itself is always there: it is what finishes the update.
            if installed != file.sha256 {
                self.prepare(file, &installed, &coming, get)?;
            } else if file.name == self.exe {
                let new = coming.join(&file.name);
                fs::create_dir_all(new.parent().unwrap_or(&coming)).and_then(|()| fs::copy(self.install.join(&file.name), &new)).map_err(failed)?;
            }
        }
        fs::write(coming.join(SIGNATURE), &signature).map_err(failed)?;
        fs::write(coming.join(LIST), &list).map_err(failed)?;
        // With its last step the folder has its name: a prepared release is whole, or there is none.
        clear(&self.ready_folder()).map_err(failed)?;
        fs::rename(&coming, self.ready_folder()).map_err(failed)?;
        Ok(Found::Ready(release))
    }

    /// Makes one new file in `coming`: by the patch for the installed file, else whole.
    fn prepare(&self, file: &NewFile, installed: &str, coming: &Path, get: &Get<'_>) -> Result<(), String> {
        let old = self.install.join(&file.name);
        let new = coming.join(&file.name);
        fs::create_dir_all(new.parent().unwrap_or(coming)).map_err(|why| why.to_string())?;
        if let Some((_, sent)) = file.patches.iter().find(|(from, _)| from == installed) {
            let made = self.fetch(sent, get).and_then(|patch| {
                write_checked(&new, file, |out| patch::apply(&mut File::open(&old)?, &patch, file.size, out))
            });
            match made {
                Ok(()) => return keep_mode(&old, &new),
                Err(why) => eprintln!("DNA Calc's update: the patch of {} does not serve: {why}", file.name),
            }
        }
        let packed = self.fetch(&file.whole, get)?;
        write_checked(&new, file, |out| patch::unpack(&packed, file.size, out))?;
        keep_mode(&old, &new)
    }

    fn fetch(&self, sent: &Sent, get: &Get<'_>) -> Result<Vec<u8>, String> {
        let bytes = get(&format!("{}{}", self.program.site, sent.file), sent.size)?.ok_or_else(|| format!("{} is not on the site", sent.file))?;
        if bytes.len() as u64 != sent.size || sha256(&bytes) != sent.sha256 {
            return Err(format!("{} is not the file that the release has", sent.file));
        }
        Ok(bytes)
    }
}

/// Writes a new file and keeps it only if it is the one of the list.
fn write_checked(path: &Path, file: &NewFile, write: impl FnOnce(&mut BufWriter<File>) -> std::io::Result<()>) -> Result<(), String> {
    let written = File::create(path).and_then(|new| {
        let mut out = BufWriter::with_capacity(1 << 18, new);
        write(&mut out)?;
        out.flush()?;
        out.get_ref().sync_all()?;
        sha256_of(path)
    });
    let why = match written {
        Ok(sum) if sum == file.sha256 => return Ok(()),
        Ok(_) => "it comes out different".to_owned(),
        Err(why) => why.to_string(),
    };
    let _ = fs::remove_file(path);
    Err(format!("{}: {why}", file.name))
}

/// Who may run the file: as the installed one, and where that is new, whoever may read it.
#[cfg(unix)]
fn keep_mode(old: &Path, new: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(old).map_or(0o755, |old| old.permissions().mode());
    fs::set_permissions(new, fs::Permissions::from_mode(mode)).map_err(|why| why.to_string())
}

#[cfg(not(unix))]
fn keep_mode(_: &Path, _: &Path) -> Result<(), String> {
    Ok(())
}

pub(crate) fn clear(folder: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}
