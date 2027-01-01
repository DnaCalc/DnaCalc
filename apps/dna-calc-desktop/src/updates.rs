//! What this build says of itself to its updates (`calc-update`): the product, its build number, the site and the keys.
//!
//! Only a build that was packaged for people updates itself: the packaging gives the number (`DNACALC_BUILD`), and the
//! page is inside. A trial of the whole way, on a computer of the project, is built with a key and a site of its own
//! (`DNACALC_TRIAL_UPDATE_KEY`, `DNACALC_TRIAL_UPDATE_SITE`); `cargo xtask package update` refuses to publish such a build.
use calc_update::{Program, finish};
use calc_identity::places;
use std::path::{Path, PathBuf};

const PRODUCT: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("dnacalc-windows-x64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("dna-calc-linux-x64")
} else {
    None
};

/// The product of the folder that DNA Calc was installed in before, `Programs\DNA Calc`. Its last update brings this program
/// there, and that one says that there is a new installer (docs/plan/ONE_FOLDER.md).
const FORMERLY: Option<&str> = if cfg!(windows) { Some("dna-calc-windows-x64") } else { None };

fn is_in(exe: &Path, folder: &str) -> bool {
    let mut above = exe.ancestors().skip(1).filter_map(Path::file_name);
    [folder, "Programs"].into_iter().all(|name| above.next().is_some_and(|is| is.eq_ignore_ascii_case(name)))
}

/// Whether this program is in the folder of before, where no more updates come.
pub fn in_old_folder(exe: &Path) -> bool {
    cfg!(windows) && is_in(exe, places::BEFORE)
}

/// Where the program was before the installer moved it to this one's folder.
fn moved_from(exe: &Path) -> Option<PathBuf> {
    let old = exe.parent()?.with_file_name(places::BEFORE).join(exe.file_name()?);
    (is_in(exe, places::MAIN) && !old.exists()).then_some(old)
}

/// The installer moved DNA Calc to this folder: what named the old one follows, and what was kept for it goes.
#[cfg(windows)]
pub fn follow_move() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(old) = moved_from(&exe) else { return };
    if let Err(why) = calc_update::forget(&exe, &old, &calc_platform_desktop::folders::updates()) {
        eprintln!("dna-calc-desktop: what was kept for the folder of before: {why}");
    }
    if let Err(why) = crate::com_cli::follow_move(&old, &exe) {
        eprintln!("dna-calc-desktop: CreateObject still names the folder of before: {why}");
    }
}

/// Read by `cargo xtask package update` from the finished file: the version and the build that it carries, and whether it
/// is a trial's.
#[used]
static IDENTITY: &str = concat!(
    "\ndna-update-identity version=", env!("CARGO_PKG_VERSION"), " build=", env!("DNACALC_BUILD_NUMBER"),
    " trial=", env!("DNACALC_TRIAL"), "\n"
);

/// This program for its updates, or `None` where it does not update itself.
pub fn program() -> Option<Program> {
    std::hint::black_box(IDENTITY);
    let build = env!("DNACALC_BUILD_NUMBER").parse().ok().filter(|build| *build > 0)?;
    let trial = option_env!("DNACALC_TRIAL_UPDATE_KEY").zip(option_env!("DNACALC_TRIAL_UPDATE_SITE"));
    let (keys, site) = match trial {
        Some((key, site)) => (key.lines().map(str::trim).filter(|key| !key.is_empty()).map(str::to_owned).collect(), site),
        None => calc_identity::THIS.updates.map(|updates| (updates.keys(), updates.site))?,
    };
    let product = PRODUCT.filter(|_| !keys.is_empty())?;
    Some(Program {
        product: product.to_owned(), formerly: FORMERLY.map(str::to_owned), helpers: vec![places::CALCVBA.to_owned()], build, keys,
        site: format!("{site}{product}/"),
    })
}

/// `--finish-update`: this program was prepared as an update and takes the installed one's place. `None` for any other start.
pub fn finishes(args: &[String]) -> Option<Result<(), String>> {
    let (first, rest) = args.split_first().filter(|(first, _)| *first == finish::ARGUMENT)?;
    let done = program().ok_or_else(|| format!("{first}: this build does not update itself")).and_then(|program| finish::run(program, rest));
    Some(done.map(drop))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: a build that nobody packaged leaves the installation alone.
    #[test]
    fn an_everyday_build_does_not_update_itself() {
        assert!(program().is_none());
        assert!(finishes(&["Book.xlsx".to_owned()]).is_none());
        assert!(finishes(&[finish::ARGUMENT.to_owned()]).unwrap().is_err());
    }

    /// Native-only: folders of programs.
    #[test]
    fn a_program_knows_the_folder_that_it_moved_from() {
        let root = std::env::temp_dir().join(format!("dna-moved-{}", std::process::id()));
        let program = |folder: &str| root.join("Programs").join(folder).join("dna-calc-desktop.exe");
        let (new, old) = (program(places::MAIN), program(places::BEFORE));
        assert_eq!(moved_from(&new), Some(old.clone()));
        assert_eq!(moved_from(&old), None);
        assert_eq!(moved_from(&root.join("target").join(places::MAIN).join("dna-calc-desktop.exe")), None, "a folder of somebody's own");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "").unwrap();
        assert_eq!(moved_from(&new), None, "it is still there");
        assert_eq!((in_old_folder(&old), in_old_folder(&new)), (cfg!(windows), false));
        std::fs::remove_dir_all(root).unwrap();
    }
}
