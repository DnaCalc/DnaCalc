//! Office Add-ins of the desktop program: the files a person chose, and the engine their functions run on. The rest is
//! `calc_skin_host::OfficeAddins`, which the browser's worker uses too.

use calc_js_host::{ExecLimits, QuickJs, StreamsBeside};
use calc_skin::AddinKind;
use calc_skin_host::{OfficeAddins, SkinHost, addin_kind};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

/// What an add-in's folder may hold. A folder with more is not an add-in's.
const MOST_FILES: usize = 1_000;
const MOST_BYTES: u64 = 64 << 20;

pub(crate) fn addins() -> OfficeAddins {
    OfficeAddins::on(|| Box::new(QuickJs::new(ExecLimits::default()).waiting_for_promises()))
}

/// The connector of a workbook that reads both the streaming functions of `addins` and `native`'s live data.
pub(crate) fn beside(addins: &OfficeAddins, native: Rc<dyn calc_host::RtdConnector>) -> Rc<dyn calc_host::RtdConnector> {
    Rc::new(StreamsBeside { streams: addins.streams.clone(), others: native })
}

/// The kind of add-in at `place`. Here a manifest can be chosen where it lies, beside the files it names.
pub(crate) fn kind(place: &str) -> Option<AddinKind> {
    let json = place.rsplit(['/', '\\']).next().is_some_and(|name| name.eq_ignore_ascii_case("manifest.json"));
    if json { Some(AddinKind::Office) } else { addin_kind(place) }
}

/// The add-in's files by their paths in its archive, or in the folder of its manifest.
pub(crate) fn files(place: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let failed = |why: std::io::Error| format!("{}: {why}", place.display());
    if std::fs::metadata(place).map_err(failed)?.len() > MOST_BYTES {
        return Err(format!("{} is larger than an add-in's file: {} MB at most.", place.display(), MOST_BYTES >> 20));
    }
    let content = std::fs::read(place).map_err(failed)?;
    let kind = place.extension().map(|kind| kind.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if kind == "zip" {
        return OfficeAddins::archive(&content);
    }
    let folder = place.parent().ok_or("An add-in needs a folder.")?;
    let (mut files, mut bytes) = (BTreeMap::new(), 0);
    gather(folder, "", &mut files, &mut bytes)?;
    // A folder can hold a manifest for each place the add-in is used from: the chosen one counts.
    files.retain(|name, _| !matches!(name.to_ascii_lowercase().as_str(), "manifest.xml" | "manifest.json"));
    files.insert(format!("manifest.{kind}"), content);
    Ok(files)
}

/// The files below `folder`, without what a build leaves beside an add-in: packages and hidden folders. Links are not followed.
fn gather(folder: &Path, within: &str, files: &mut BTreeMap<String, Vec<u8>>, bytes: &mut u64) -> Result<(), String> {
    let failed = |why: std::io::Error| format!("{}: {why}", folder.display());
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let what = entry.metadata().map_err(failed)?;
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let path = format!("{within}{name}");
        if what.is_dir() {
            gather(&entry.path(), &format!("{path}/"), files, bytes)?;
        } else if what.is_file() {
            *bytes += what.len();
            if files.len() >= MOST_FILES || *bytes > MOST_BYTES {
                return Err(format!(
                    "The folder of the manifest holds more than {MOST_FILES} files or {} MB. Put the manifest and the add-in's \
                     own files in a folder of their own.",
                    MOST_BYTES >> 20
                ));
            }
            files.insert(path, std::fs::read(entry.path()).map_err(failed)?);
        }
    }
    Ok(())
}

/// Once per tick: what asynchronous functions have answered goes to the workbook of `page`. Whether the page may have
/// news.
pub(crate) fn tend(addins: &OfficeAddins, page: &SkinHost) -> bool {
    if addins.is_empty() {
        return false;
    }
    let delivered = addins.deliver(page, Vec::new());
    addins.release_streams(page);
    delivered
}
